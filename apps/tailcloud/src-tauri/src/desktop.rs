//! TailCloud desktop app shell.
//!
//! The UI is React in the system webview; the Rust side hosts the
//! `tailcloud-core` services in-process: Tailscale status/readiness, the
//! Taildrive share for Shared Folders, the local SQLite store, tray and Quit.

use crate::updater::{self, UpdateRuntime, UpdateStatusDto};
use crate::{platform, smoke};

use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use tailcloud_core::clock::{Clock, SystemClock};
use tailcloud_core::discovery::{
    AnnounceTrigger, AnnouncerConfig, DiscoveredHost, Discovery, DiscoveryConfig, HostAnnouncer,
};
use tailcloud_core::funnel::{
    funnel_status as core_funnel_status, FunnelError, FunnelStateKind, FunnelStatus,
};
use tailcloud_core::hello::HelloPayload;
use tailcloud_core::host::{
    attach_folder as core_attach_folder, list_local_folder, remove_folder as core_remove_folder,
    shared_folder_availability, LocalEntry,
};
use tailcloud_core::link_client::{
    ClientLinkRequest, LinkRequestClient, LinkRequestClientConfig, LinkRequestClientError,
    LinkRequestResult, LinkRequestSubmission, DEFAULT_LINK_REQUEST_TIMEOUT,
};
use tailcloud_core::links::{
    clear_link_log, create_download_link, create_drop_link as core_create_drop_link, delete_link,
    edit_link, link_log, link_status, quit_warning, recipient_url, reconcile_funnel_at_startup,
    remembered_funnel_hostname, remembered_funnel_port, revoke_link, set_link_password,
    start_link_server, ActiveLinks, DownloadLinkRequest, EditLinkRequest, ExpiryUpdate, LinkError,
    LinkNotifier, LinkServerConfig, PasswordUpdate, RunningLinkServer, StoreActiveLinks,
    SystemDiskSpace,
};
use tailcloud_core::service::{
    start_host_service, HostServiceConfig, HostServiceStartError, RunningHostService,
    HOST_SERVICE_PORT,
};
use tailcloud_core::store::{
    prepare_private_data_dir, LinkEvent, LinkRequestPolicy, ShareLink, SharedFolder, Store,
    StoreError, KIND_DROP,
};
use tailcloud_core::taildrive::{
    validate_item_name, TaildriveClient, TaildriveConfig, TaildriveError, WebDavEntry,
};
use tailcloud_core::tailscale::{
    check_readiness as core_check_readiness, CliTailscale, Readiness, TailscaleAdapter,
    TailscaleAvailability, TailscaleError,
};

const ALLOWED_EXTERNAL_URLS: [&str; 2] = [
    "https://tailscale.com/download",
    "https://login.tailscale.com/admin/acls/file",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostServiceState {
    Running,
    Stopped,
    PortBusy,
    Unavailable,
}

impl HostServiceState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::PortBusy => "port_busy",
            Self::Unavailable => "unavailable",
        }
    }
}

struct HostServiceManager {
    state: HostServiceState,
    running: Option<RunningHostService>,
    announcer: Option<Arc<HostAnnouncer>>,
}

/// Native desktop notification implementation; core decides whether alerts
/// are enabled at notification time.
struct TauriNotifier {
    app: AppHandle,
}

impl LinkNotifier for TauriNotifier {
    fn notify(&self, title: &str, body: &str) {
        if let Err(err) = self
            .app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
        {
            eprintln!("TailCloud: could not show desktop notification: {err}");
        }
    }
}

/// Shared application state managed by Tauri.
pub struct AppState {
    store: Arc<Mutex<Store>>,
    tailscale: Arc<dyn TailscaleAdapter>,
    autostart: Arc<dyn platform::Autostart>,
    pub(crate) active_links: Arc<dyn ActiveLinks>,
    notifier: Arc<dyn LinkNotifier>,
    quitting: AtomicBool,
    clock: Arc<dyn Clock>,
    discovery: Arc<Discovery>,
    taildrive: TaildriveClient,
    host_service: Mutex<HostServiceManager>,
    link_server: RunningLinkServer,
    updates: Arc<UpdateRuntime>,
}

#[derive(Debug, Serialize)]
pub struct CommandError {
    pub code: String,
    pub message: String,
}

impl CommandError {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedFolderDto {
    shared_folder_id: String,
    name: String,
    path: String,
    available: bool,
}

impl SharedFolderDto {
    fn new(folder: SharedFolder, available: bool) -> Self {
        Self {
            shared_folder_id: folder.share_name,
            name: folder.name,
            path: folder.path,
            available,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryDto {
    name: String,
    is_dir: bool,
    size: Option<u64>,
    modified: Option<String>,
}

impl From<WebDavEntry> for FileEntryDto {
    fn from(entry: WebDavEntry) -> Self {
        Self {
            name: entry.name,
            is_dir: entry.is_dir,
            size: entry.size,
            modified: entry.modified,
        }
    }
}

impl From<LocalEntry> for FileEntryDto {
    fn from(entry: LocalEntry) -> Self {
        Self {
            name: entry.name,
            is_dir: entry.is_dir,
            size: entry.size,
            modified: entry.modified,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareLinkDto {
    id: String,
    kind: String,
    shared_folder_id: String,
    target: String,
    target_kind: String,
    label: Option<String>,
    expiry_days: Option<u32>,
    created_at: i64,
    expires_at: Option<i64>,
    revoked: bool,
    password_set: bool,
    status: String,
    url: String,
    requested_by: Option<String>,
    last_activity_at: Option<i64>,
}

impl ShareLinkDto {
    fn from_link(link: &ShareLink, now: i64, url: String, last_activity_at: Option<i64>) -> Self {
        Self {
            id: link.id.clone(),
            kind: link.kind.clone(),
            shared_folder_id: link.shared_folder_id.clone(),
            target: link.target.clone(),
            target_kind: link.target_kind.clone(),
            label: link.label.clone(),
            expiry_days: link.expiry_days,
            created_at: link.created_at,
            expires_at: link.expires_at,
            revoked: link.revoked,
            password_set: link.password_hash.is_some(),
            status: link_status(link, now).as_str().to_string(),
            url,
            requested_by: link.requested_by.clone(),
            last_activity_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkEventDto {
    id: i64,
    link_id: String,
    timestamp: i64,
    event: String,
    name: Option<String>,
    size_bytes: Option<u64>,
    completed: Option<bool>,
    recipient_ip: Option<String>,
    login_name: Option<String>,
}

impl From<LinkEvent> for LinkEventDto {
    fn from(event: LinkEvent) -> Self {
        Self {
            id: event.id,
            link_id: event.link_id,
            timestamp: event.timestamp,
            event: event.event,
            name: event.name,
            size_bytes: event.size_bytes,
            completed: event.completed,
            recipient_ip: event.recipient_ip,
            login_name: event.login_name,
        }
    }
}

fn share_link_dto(store: &Store, link: &ShareLink, now: i64) -> ShareLinkDto {
    let url = link_url(store, &link.token);
    let last_activity_at = store.last_link_activity_at(&link.id).ok().flatten();
    ShareLinkDto::from_link(link, now, url, last_activity_at)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunnelStatusDto {
    state: String,
    funnel_port: Option<u16>,
    link_port: u16,
    command: Option<String>,
    mounted: bool,
}

impl From<FunnelStatus> for FunnelStatusDto {
    fn from(status: FunnelStatus) -> Self {
        let state = match status.state {
            FunnelStateKind::Ready => "ready",
            FunnelStateKind::ApprovalRequired => "approval_required",
            FunnelStateKind::PortsTaken => "ports_taken",
        };
        Self {
            state: state.to_string(),
            funnel_port: status.funnel_port,
            link_port: status.link_port,
            command: status.command,
            mounted: status.mounted,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    launch_at_login: bool,
    alerts_enabled: bool,
    auto_update_enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDto {
    node_id: String,
    display_name: String,
    magic_dns_name: String,
    online: bool,
    last_seen: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_node_id: Option<String>,
}

impl From<DiscoveredHost> for HostDto {
    fn from(host: DiscoveredHost) -> Self {
        Self {
            node_id: host.node_id,
            display_name: host.display_name,
            magic_dns_name: host.magic_dns_name,
            online: host.online,
            last_seen: host.last_seen,
            pending_node_id: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostServiceBindingDto {
    addr: String,
    error: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostServiceStatusDto {
    state: String,
    bound_addrs: Vec<String>,
    skipped_addrs: Vec<HostServiceBindingDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapDto {
    platform: String,
    start_screen: String,
    folders: Vec<SharedFolderDto>,
    settings: SettingsDto,
    tailscale_available: bool,
    tailscale_state: String,
    host_service: String,
    hosts: Vec<HostDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscaleCheckDto {
    available: bool,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessDto {
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    availability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version_supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_attrs: Option<Vec<String>>,
}

impl From<Readiness> for ReadinessDto {
    fn from(readiness: Readiness) -> Self {
        match readiness {
            Readiness::Ready { version } => Self {
                state: "ready".into(),
                version: Some(version),
                availability: None,
                message: None,
                version_supported: None,
                missing_attrs: None,
            },
            Readiness::Unavailable { availability } => {
                let (availability, message) = match availability {
                    TailscaleAvailability::Missing => ("missing".to_string(), None),
                    TailscaleAvailability::NotRunning => ("not_running".to_string(), None),
                    TailscaleAvailability::Failed(message) => ("error".to_string(), Some(message)),
                };
                Self {
                    state: "unavailable".into(),
                    version: None,
                    availability: Some(availability),
                    message,
                    version_supported: None,
                    missing_attrs: None,
                }
            }
            Readiness::PolicyRequired(requirement) => Self {
                state: "policy_required".into(),
                version: Some(requirement.version),
                availability: None,
                message: None,
                version_supported: Some(requirement.version_supported),
                missing_attrs: Some(requirement.missing_attrs),
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitWarningDto {
    count: usize,
    title: String,
    body: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitResponse {
    warning: Option<QuitWarningDto>,
}

fn lock_error() -> CommandError {
    CommandError::new("store_busy", "The local store is unavailable right now.")
}

fn store_error(err: StoreError) -> CommandError {
    CommandError::new("store_error", err.to_string())
}

fn settings_from(store: &Store) -> Result<SettingsDto, CommandError> {
    Ok(SettingsDto {
        launch_at_login: store.launch_at_login().map_err(store_error)?,
        alerts_enabled: store.alerts_enabled().map_err(store_error)?,
        auto_update_enabled: store.auto_update_enabled().map_err(store_error)?,
    })
}

/// Quits the app, letting window close proceed instead of hiding to the tray.
pub fn quit_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.quitting.store(true, Ordering::SeqCst);
    }
    app.exit(0);
}

fn discovery_config_from_env() -> DiscoveryConfig {
    let mut config = DiscoveryConfig::default();
    // Smoke/test fixture hook: comma-separated `magic-name=ip:port` overrides.
    if let Ok(raw) = std::env::var("TAILCLOUD_DISCOVERY_ENDPOINTS") {
        for entry in raw.split(',') {
            let Some((name, addr)) = entry.split_once('=') else {
                continue;
            };
            let Ok(addr) = addr.trim().parse::<SocketAddr>() else {
                continue;
            };
            config
                .endpoint_overrides
                .insert(name.trim().trim_end_matches('.').to_ascii_lowercase(), addr);
        }
    }
    config
}

fn taildrive_config_from_env() -> TaildriveConfig {
    let mut config = TaildriveConfig::default();
    // Smoke/test fixture hook: loopback stub WebDAV server base URL.
    if let Ok(base) = std::env::var("TAILCLOUD_TAILDRIVE_BASE_URL") {
        if !base.trim().is_empty() {
            config.base_url = base.trim().to_string();
        }
    }
    if let Ok(ms) = std::env::var("TAILCLOUD_TAILDRIVE_TIMEOUT_MS") {
        if let Ok(ms) = ms.parse::<u64>() {
            config.timeout = Duration::from_millis(ms);
        }
    }
    config
}

fn map_link_request_error(err: LinkRequestClientError) -> CommandError {
    match err {
        LinkRequestClientError::Forbidden => CommandError::new(
            "forbidden",
            "Only members of this Tailnet can request links from this Host.",
        ),
        LinkRequestClientError::NotFound => CommandError::new(
            "not_found",
            "This Shared Folder is unavailable for Link Requests.",
        ),
        LinkRequestClientError::InvalidRequest(message) => {
            CommandError::new("invalid_request", message)
        }
        LinkRequestClientError::HostOffline(_) => CommandError::new(
            "host_offline",
            "The Host is offline. Link Requests need TailCloud and Tailscale running on the Host.",
        ),
        LinkRequestClientError::HostError(message) => CommandError::new(
            "host_error",
            format!("The Host couldn't complete the Link Request ({message})."),
        ),
        LinkRequestClientError::InvalidResponse(message) => CommandError::new(
            "invalid_response",
            format!("The Host sent an unexpected response ({message})."),
        ),
    }
}

fn map_taildrive_error(err: TaildriveError) -> CommandError {
    let code = match &err {
        TaildriveError::AccessDenied => "access_denied",
        TaildriveError::NotFound(_) => "not_found",
        TaildriveError::Unreachable(_) => "unreachable",
        TaildriveError::InvalidResponse(_) => "invalid_response",
        TaildriveError::InvalidName(_) => "invalid_name",
        TaildriveError::Conflict(_) => "conflict",
        TaildriveError::Io(_) => "io_error",
    };
    CommandError::new(code, err.to_string())
}

/// Client browsing context from the local Tailscale status: `<tailnet>` is
/// `CurrentTailnet.Name` (never LoginName/MagicDNS suffix), `<machine>` is
/// the Host's MagicDNS machine segment.
fn client_context(
    state: &AppState,
    host_magic_dns: &str,
) -> Result<(String, String), CommandError> {
    let status = state
        .tailscale
        .status()
        .map_err(|err| CommandError::new("tailscale_unavailable", err.to_string()))?;
    if status.tailnet_name.is_empty() {
        return Err(CommandError::new(
            "tailscale_unavailable",
            "Tailscale status has no CurrentTailnet.Name.",
        ));
    }
    let machine = host_magic_dns
        .trim_end_matches('.')
        .split('.')
        .next()
        .unwrap_or("")
        .trim();
    if machine.is_empty() {
        return Err(CommandError::new(
            "invalid_host",
            "Host MagicDNS name is empty.",
        ));
    }
    Ok((status.tailnet_name, machine.to_string()))
}

fn set_host_service_state(state: &AppState, next: HostServiceState) {
    if let Ok(mut manager) = state.host_service.lock() {
        let old_running = manager.running.take();
        manager.announcer = None;
        manager.state = next;
        drop(manager);
        if let Some(running) = old_running {
            running.shutdown();
        }
    }
}

/// Starts, keeps or stops the 47800 Host app service according to the Host
/// role (a Host is a desktop Device with at least one Shared Folder) and
/// Tailscale availability. Never switches ports.
fn ensure_host_service_state(state: &AppState) -> HostServiceState {
    let has_folders = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.shared_folders().ok())
        .is_some_and(|folders| !folders.is_empty());

    if !has_folders {
        set_host_service_state(state, HostServiceState::Stopped);
        return HostServiceState::Stopped;
    }

    if let Ok(manager) = state.host_service.lock() {
        if manager.state == HostServiceState::Running && manager.running.is_some() {
            return HostServiceState::Running;
        }
    }

    let status = match state.tailscale.status() {
        Ok(status) => status,
        Err(_) => {
            set_host_service_state(state, HostServiceState::Unavailable);
            return HostServiceState::Unavailable;
        }
    };
    let hello = match HelloPayload::from_status(&status) {
        Ok(hello) => hello,
        Err(_) => {
            set_host_service_state(state, HostServiceState::Unavailable);
            return HostServiceState::Unavailable;
        }
    };
    let bind_addrs: Vec<SocketAddr> = status
        .tailscale_ips
        .iter()
        .filter_map(|ip| ip.parse::<IpAddr>().ok())
        .map(|ip| SocketAddr::new(ip, HOST_SERVICE_PORT))
        .collect();
    if bind_addrs.is_empty() {
        set_host_service_state(state, HostServiceState::Unavailable);
        return HostServiceState::Unavailable;
    }

    match start_host_service(HostServiceConfig {
        bind_addrs,
        hello: hello.clone(),
        tailscale: state.tailscale.clone(),
        store: state.store.clone(),
        clock: state.clock.clone(),
        link_port: Some(state.link_server.local_addr().port()),
        notifier: state.notifier.clone(),
    }) {
        Ok(running) => {
            if !running.skipped_addrs().is_empty() {
                let bound: Vec<String> = running
                    .local_addrs()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                let skipped: Vec<String> = running
                    .skipped_addrs()
                    .iter()
                    .map(|skipped| format!("{} ({})", skipped.addr, skipped.error))
                    .collect();
                eprintln!(
                    "TailCloud: warning: 47800 Host service is partially bound on {}; skipped {}; the Host is still serving on the bound addresses.",
                    bound.join(", "),
                    skipped.join(", ")
                );
            }
            let announcer = Arc::new(HostAnnouncer::new(
                state.tailscale.clone(),
                hello,
                AnnouncerConfig::default(),
                state.clock.clone(),
            ));
            let startup_announcer = announcer.clone();
            std::thread::spawn(move || {
                let _ = startup_announcer.announce(AnnounceTrigger::Startup);
            });
            let old_running = if let Ok(mut manager) = state.host_service.lock() {
                manager.state = HostServiceState::Running;
                manager.announcer = Some(announcer);
                manager.running.replace(running)
            } else {
                None
            };
            if let Some(old_running) = old_running {
                old_running.shutdown();
            }
            HostServiceState::Running
        }
        Err(HostServiceStartError::PortInUse(_)) => {
            set_host_service_state(state, HostServiceState::PortBusy);
            HostServiceState::PortBusy
        }
        Err(err) => {
            eprintln!("TailCloud: could not start the 47800 Host service: {err}");
            set_host_service_state(state, HostServiceState::Unavailable);
            HostServiceState::Unavailable
        }
    }
}

fn spawn_announcer_timer(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let Some(state) = app.try_state::<AppState>() else {
            break;
        };
        let announcer = state.host_service.lock().ok().and_then(|manager| {
            if manager.state == HostServiceState::Running {
                manager.announcer.clone()
            } else {
                None
            }
        });
        if let Some(announcer) = announcer {
            let _ = announcer.announce(AnnounceTrigger::Cycle);
        }
    });
}

/// Periodically detects when links become active/expired so the Funnel mount
/// is removed when the last active link expires without a revoke action.
fn spawn_funnel_timer(app: AppHandle) {
    std::thread::spawn(move || {
        let mut previous_active: Option<usize> = None;
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let Some(state) = app.try_state::<AppState>() else {
                break;
            };
            let store = state.store.clone();
            let tailscale = state.tailscale.clone();
            let clock = state.clock.clone();
            let link_port = state.link_server.local_addr().port();
            let now = clock.now_epoch_secs();
            let active = store
                .lock()
                .ok()
                .and_then(|guard| guard.active_share_link_count(now).ok());
            let Some(active_count) = active else {
                continue;
            };
            let changed = previous_active.is_some_and(|previous| previous != active_count);
            previous_active = Some(active_count);
            if !changed {
                continue;
            }
            if let Ok(guard) = store.lock() {
                if let Err(err) = reconcile_funnel_at_startup(
                    tailscale.as_ref(),
                    &guard,
                    clock.as_ref(),
                    link_port,
                ) {
                    if !matches!(
                        err,
                        FunnelError::Tailscale(
                            TailscaleError::NotRunning | TailscaleError::NotFound
                        )
                    ) {
                        eprintln!("TailCloud: Funnel reconciliation failed: {err}");
                    }
                }
            };
        }
    });
}

fn link_url(store: &Store, token: &str) -> String {
    match (
        remembered_funnel_hostname(store),
        remembered_funnel_port(store),
    ) {
        (Some(host), Some(port)) => recipient_url(&host, port, token),
        _ => String::new(),
    }
}

fn map_tailscale_error(err: TailscaleError) -> CommandError {
    match err {
        TailscaleError::NotFound => {
            CommandError::new("tailscale_unavailable", "Tailscale is not installed.")
        }
        TailscaleError::NotRunning => {
            CommandError::new("tailscale_unavailable", "Tailscale is not running.")
        }
        TailscaleError::PreconditionFailed(message) => {
            CommandError::new("funnel_conflict", message)
        }
        TailscaleError::UnsupportedPlatform(_) => CommandError::new(
            "unsupported_platform",
            "Public Share Links aren't supported on this platform.",
        ),
        other => CommandError::new("funnel_error", other.to_string()),
    }
}

fn map_funnel_error(err: FunnelError) -> CommandError {
    match err {
        FunnelError::Tailscale(err) => map_tailscale_error(err),
        FunnelError::Store(err) => store_error(err),
        FunnelError::NoHostName => CommandError::new(
            "tailscale_unavailable",
            "Tailscale status has no MagicDNS name.",
        ),
        FunnelError::AllPortsTaken { .. } => CommandError::new(
            "funnel_ports_taken",
            "Ports 443, 8443 and 10000 are in use by other services.",
        ),
        FunnelError::ApprovalRequired { command, .. } => {
            CommandError::new("funnel_approval_required", command)
        }
    }
}

fn map_link_error(err: LinkError) -> CommandError {
    match err {
        LinkError::Store(err) => store_error(err),
        LinkError::Tailscale(err) => map_tailscale_error(err),
        LinkError::Funnel(err) => map_funnel_error(err),
        LinkError::FolderNotFound(id) => {
            CommandError::new("not_found", format!("Shared Folder not found: {id}"))
        }
        LinkError::TargetNotFound(_) => {
            CommandError::new("not_found", "That file or folder is no longer there.")
        }
        LinkError::InvalidTarget(_) => {
            CommandError::new("invalid_target", "That item can't be shared.")
        }
        LinkError::TargetNotFolder(_) => {
            CommandError::new("invalid_target", "Drop Links can only target a folder.")
        }
        LinkError::InvalidExpiry(_) => {
            CommandError::new("invalid_expiry", "Choose 1, 7, 30 days or Never.")
        }
        LinkError::LinkNotFound(_) => {
            CommandError::new("not_found", "That Share Link is no longer listed.")
        }
        LinkError::TokenGeneration(message) => CommandError::new("token_failed", message),
        LinkError::PasswordHash(message) => CommandError::new("password_failed", message),
        LinkError::InvalidPassword(message) => CommandError::new("invalid_password", message),
        LinkError::Io(err) => CommandError::new("io_error", err.to_string()),
    }
}

// ---- commands ---------------------------------------------------------------------------------

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapDto, CommandError> {
    let (folders, completed, settings) = {
        let store = state.store.lock().map_err(|_| lock_error())?;
        let folders = store.shared_folders().map_err(store_error)?;
        let completed = store.onboarding_completed().map_err(store_error)?;
        (folders, completed, settings_from(&store)?)
    };
    let start_screen = if completed || !folders.is_empty() {
        "home"
    } else {
        "welcome"
    };
    let host_service = ensure_host_service_state(&state);
    let tailscale_state = match state.tailscale.status() {
        Ok(_) => "connected",
        Err(TailscaleError::NotFound) => "missing",
        Err(TailscaleError::NotRunning) => "not_running",
        Err(_) => "error",
    };
    let tailscale_available = tailscale_state == "connected";
    let availability = shared_folder_availability(state.tailscale.as_ref(), &folders);
    let folder_dtos = folders
        .into_iter()
        .map(|folder| {
            let available = availability
                .get(&folder.share_name)
                .copied()
                .unwrap_or(true);
            SharedFolderDto::new(folder, available)
        })
        .collect();
    let hosts = state
        .discovery
        .snapshot()
        .into_iter()
        .map(HostDto::from)
        .collect();
    Ok(BootstrapDto {
        platform: "desktop".into(),
        start_screen: start_screen.into(),
        folders: folder_dtos,
        settings,
        tailscale_available,
        tailscale_state: tailscale_state.into(),
        host_service: host_service.as_str().into(),
        hosts,
    })
}

#[tauri::command]
async fn discover_hosts(state: State<'_, AppState>) -> Result<Vec<HostDto>, CommandError> {
    let discovery = state.discovery.clone();
    let announcer = state.host_service.lock().ok().and_then(|manager| {
        if manager.state == HostServiceState::Running {
            manager.announcer.clone()
        } else {
            None
        }
    });
    let hosts = tauri::async_runtime::spawn_blocking(move || discovery.on_peer_state_change())
        .await
        .map_err(|err| CommandError::new("discovery_failed", err.to_string()))?;
    if let Some(announcer) = announcer {
        std::thread::spawn(move || {
            let _ = announcer.check_peer_state_change();
        });
    }
    Ok(hosts.into_iter().map(HostDto::from).collect())
}

fn host_service_status_dto(state: &AppState) -> HostServiceStatusDto {
    let service_state = ensure_host_service_state(state);
    let (bound_addrs, skipped_addrs) = if service_state == HostServiceState::Running {
        state
            .host_service
            .lock()
            .ok()
            .and_then(|manager| {
                manager.running.as_ref().map(|running| {
                    let bound = running
                        .local_addrs()
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                    let skipped = running
                        .skipped_addrs()
                        .iter()
                        .map(|skipped| HostServiceBindingDto {
                            addr: skipped.addr.to_string(),
                            error: skipped.error.clone(),
                        })
                        .collect();
                    (bound, skipped)
                })
            })
            .unwrap_or_default()
    } else {
        (Vec::new(), Vec::new())
    };
    HostServiceStatusDto {
        state: service_state.as_str().into(),
        bound_addrs,
        skipped_addrs,
    }
}

#[tauri::command]
fn ensure_host_service(state: State<'_, AppState>) -> HostServiceStatusDto {
    host_service_status_dto(&state)
}

#[tauri::command]
fn check_tailscale(state: State<'_, AppState>) -> TailscaleCheckDto {
    match state.tailscale.status() {
        Ok(_) => TailscaleCheckDto {
            available: true,
            state: "connected".into(),
            message: None,
        },
        Err(TailscaleError::NotFound) => TailscaleCheckDto {
            available: false,
            state: "missing".into(),
            message: None,
        },
        Err(TailscaleError::NotRunning) => TailscaleCheckDto {
            available: false,
            state: "not_running".into(),
            message: None,
        },
        Err(err) => TailscaleCheckDto {
            available: false,
            state: "error".into(),
            message: Some(err.to_string()),
        },
    }
}

#[tauri::command]
fn check_readiness(state: State<'_, AppState>) -> ReadinessDto {
    core_check_readiness(state.tailscale.as_ref()).into()
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Result<Option<String>, CommandError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder on this computer")
        .pick_folder(move |folder| {
            let _ = sender.send(folder);
        });
    let picked = tauri::async_runtime::spawn_blocking(move || receiver.recv().ok().flatten())
        .await
        .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
fn attach_folder(
    path: String,
    state: State<'_, AppState>,
) -> Result<SharedFolderDto, CommandError> {
    let folder = {
        let store = state.store.lock().map_err(|_| lock_error())?;
        let folder = core_attach_folder(state.tailscale.as_ref(), &store, Path::new(&path))
            .map_err(|err| match err {
                tailcloud_core::host::AttachError::NotADirectory(path) => {
                    CommandError::new("not_a_directory", format!("Not a folder: {path}"))
                }
                tailcloud_core::host::AttachError::NotReady(readiness) => {
                    CommandError::new("not_ready", format!("{readiness:?}"))
                }
                tailcloud_core::host::AttachError::Tailscale(err) => {
                    CommandError::new("share_failed", err.to_string())
                }
                tailcloud_core::host::AttachError::Store(err) => store_error(err),
            })?;
        store.set_onboarding_completed(true).map_err(store_error)?;
        folder
    };
    // The Host role begins with the first Shared Folder: start 47800.
    let _ = ensure_host_service_state(&state);
    Ok(SharedFolderDto::new(folder, true))
}

#[tauri::command]
fn complete_onboarding(state: State<'_, AppState>) -> Result<(), CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    store.set_onboarding_completed(true).map_err(store_error)
}

#[tauri::command]
fn remove_folder(id: String, state: State<'_, AppState>) -> Result<(), CommandError> {
    let link_port = state.link_server.local_addr().port();
    {
        let store = state.store.lock().map_err(|_| lock_error())?;
        core_remove_folder(state.tailscale.as_ref(), &store, &id).map_err(|err| match err {
            tailcloud_core::host::RemoveError::NotFound(_) => {
                CommandError::new("not_found", "That Shared Folder is no longer listed.")
            }
            tailcloud_core::host::RemoveError::Tailscale(err) => {
                CommandError::new("unshare_failed", err.to_string())
            }
            tailcloud_core::host::RemoveError::Store(err) => store_error(err),
        })?;
        let now = state.clock.now_epoch_secs();
        let links = store.share_links_for(&id).map_err(store_error)?;
        let mut revoked_any = false;
        for link in links {
            if !link.revoked {
                store
                    .revoke_share_link(&link.id, now)
                    .map_err(store_error)?;
                let _ = store.insert_link_event(&LinkEvent {
                    id: 0,
                    link_id: link.id.clone(),
                    timestamp: now,
                    event: "revoked".to_string(),
                    name: None,
                    size_bytes: None,
                    completed: None,
                    recipient_ip: None,
                    login_name: None,
                });
                revoked_any = true;
            }
        }
        if revoked_any {
            let _ = reconcile_funnel_at_startup(
                state.tailscale.as_ref(),
                &store,
                state.clock.as_ref(),
                link_port,
            );
        }
    }
    // Removing the last Shared Folder ends the Host role and stops 47800.
    let _ = ensure_host_service_state(&state);
    Ok(())
}

#[tauri::command]
fn create_share_link(
    shared_folder_id: String,
    target: String,
    label: Option<String>,
    expiry_days: Option<u32>,
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<ShareLinkDto, CommandError> {
    let link_port = state.link_server.local_addr().port();
    let store = state.store.lock().map_err(|_| lock_error())?;
    let link = create_download_link(
        state.tailscale.as_ref(),
        &store,
        state.clock.as_ref(),
        link_port,
        DownloadLinkRequest {
            shared_folder_id: &shared_folder_id,
            target: &target,
            label: label.as_deref(),
            expiry_days,
            password: password.as_deref(),
        },
    )
    .map_err(map_link_error)?;
    let now = state.clock.now_epoch_secs();
    Ok(share_link_dto(&store, &link, now))
}

#[tauri::command]
fn create_drop_link(
    shared_folder_id: String,
    target: String,
    label: Option<String>,
    expiry_days: Option<u32>,
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<ShareLinkDto, CommandError> {
    let link_port = state.link_server.local_addr().port();
    let store = state.store.lock().map_err(|_| lock_error())?;
    let link = core_create_drop_link(
        state.tailscale.as_ref(),
        &store,
        state.clock.as_ref(),
        link_port,
        DownloadLinkRequest {
            shared_folder_id: &shared_folder_id,
            target: &target,
            label: label.as_deref(),
            expiry_days,
            password: password.as_deref(),
        },
    )
    .map_err(map_link_error)?;
    let now = state.clock.now_epoch_secs();
    Ok(share_link_dto(&store, &link, now))
}

fn ensure_shared_folder_exists(store: &Store, shared_folder_id: &str) -> Result<(), CommandError> {
    let folders = store.shared_folders().map_err(store_error)?;
    if folders
        .iter()
        .any(|folder| folder.share_name == shared_folder_id)
    {
        Ok(())
    } else {
        Err(CommandError::new(
            "not_found",
            "That Shared Folder is no longer listed.",
        ))
    }
}

#[tauri::command]
fn list_share_links(
    shared_folder_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<ShareLinkDto>, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    ensure_shared_folder_exists(&store, &shared_folder_id)?;
    let now = state.clock.now_epoch_secs();
    let links = store
        .share_links_for(&shared_folder_id)
        .map_err(store_error)?;
    Ok(links
        .iter()
        .map(|link| share_link_dto(&store, link, now))
        .collect())
}

#[tauri::command]
fn edit_share_link(
    id: String,
    label: Option<String>,
    expiry_days: Option<u32>,
    update_expiry: bool,
    password_action: String,
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<ShareLinkDto, CommandError> {
    let link_port = state.link_server.local_addr().port();
    let expiry = if update_expiry {
        match expiry_days {
            Some(days) => ExpiryUpdate::Days(days),
            None => ExpiryUpdate::Never,
        }
    } else {
        ExpiryUpdate::Keep
    };
    let password_update = match password_action.as_str() {
        "keep" => PasswordUpdate::Keep,
        "remove" => PasswordUpdate::Remove,
        "set" => PasswordUpdate::Set(password.as_deref().unwrap_or("")),
        _ => {
            return Err(CommandError::new(
                "invalid_request",
                "Choose keep, set or remove for the password.",
            ))
        }
    };
    let store = state.store.lock().map_err(|_| lock_error())?;
    let link = edit_link(
        state.tailscale.as_ref(),
        &store,
        state.clock.as_ref(),
        link_port,
        &id,
        EditLinkRequest {
            label: label.as_deref(),
            expiry,
            password: password_update,
        },
    )
    .map_err(map_link_error)?;
    let now = state.clock.now_epoch_secs();
    Ok(share_link_dto(&store, &link, now))
}

#[tauri::command]
fn revoke_share_link(id: String, state: State<'_, AppState>) -> Result<ShareLinkDto, CommandError> {
    let link_port = state.link_server.local_addr().port();
    let store = state.store.lock().map_err(|_| lock_error())?;
    let link = revoke_link(
        state.tailscale.as_ref(),
        &store,
        state.clock.as_ref(),
        link_port,
        &id,
    )
    .map_err(map_link_error)?;
    let now = state.clock.now_epoch_secs();
    Ok(share_link_dto(&store, &link, now))
}

#[tauri::command]
fn delete_share_link(id: String, state: State<'_, AppState>) -> Result<(), CommandError> {
    let link_port = state.link_server.local_addr().port();
    let store = state.store.lock().map_err(|_| lock_error())?;
    delete_link(
        state.tailscale.as_ref(),
        &store,
        state.clock.as_ref(),
        link_port,
        &id,
    )
    .map_err(map_link_error)?;
    Ok(())
}

#[tauri::command]
fn set_share_link_password(
    id: String,
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<ShareLinkDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    let link = set_link_password(&store, state.clock.as_ref(), &id, password.as_deref())
        .map_err(map_link_error)?;
    let now = state.clock.now_epoch_secs();
    Ok(share_link_dto(&store, &link, now))
}

#[tauri::command]
fn list_link_events(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<LinkEventDto>, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    let events = link_log(&store, &id).map_err(map_link_error)?;
    Ok(events.into_iter().map(LinkEventDto::from).collect())
}

#[tauri::command]
fn clear_link_events(id: String, state: State<'_, AppState>) -> Result<(), CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    clear_link_log(&store, &id).map_err(map_link_error)?;
    Ok(())
}

#[tauri::command]
fn get_link_request_policy(
    shared_folder_id: String,
    state: State<'_, AppState>,
) -> Result<LinkRequestPolicy, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    ensure_shared_folder_exists(&store, &shared_folder_id)?;
    store
        .link_request_policy(&shared_folder_id)
        .map_err(store_error)
}

#[tauri::command]
fn set_link_request_policy(
    shared_folder_id: String,
    requests_enabled: bool,
    allowed_kinds: Vec<String>,
    max_expiry_days: Option<u32>,
    password_required: bool,
    state: State<'_, AppState>,
) -> Result<LinkRequestPolicy, CommandError> {
    let mut kinds: Vec<String> = Vec::new();
    for kind in allowed_kinds {
        if kind != "download" && kind != KIND_DROP {
            return Err(CommandError::new(
                "invalid_policy",
                "Link Requests allow Download and Drop only.",
            ));
        }
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        return Err(CommandError::new(
            "invalid_policy",
            "Choose at least one allowed link kind.",
        ));
    }
    if max_expiry_days == Some(0) {
        return Err(CommandError::new(
            "invalid_policy",
            "Choose a maximum expiry or No maximum.",
        ));
    }
    let store = state.store.lock().map_err(|_| lock_error())?;
    ensure_shared_folder_exists(&store, &shared_folder_id)?;
    let policy = LinkRequestPolicy {
        shared_folder_id,
        requests_enabled,
        allowed_kinds: kinds,
        max_expiry_days,
        password_required,
    };
    store
        .set_link_request_policy(&policy)
        .map_err(store_error)?;
    Ok(policy)
}

#[tauri::command]
fn get_funnel_status(state: State<'_, AppState>) -> Result<FunnelStatusDto, CommandError> {
    let link_port = state.link_server.local_addr().port();
    let now = state.clock.now_epoch_secs();
    let store = state.store.lock().map_err(|_| lock_error())?;
    let status = core_funnel_status(state.tailscale.as_ref(), &store, link_port, now)
        .map_err(map_funnel_error)?;
    Ok(FunnelStatusDto::from(status))
}

#[tauri::command]
fn set_launch_at_login(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<SettingsDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    state
        .autostart
        .apply(enabled)
        .map_err(|message| CommandError::new("autostart_failed", message))?;
    store.set_launch_at_login(enabled).map_err(store_error)?;
    settings_from(&store)
}

#[tauri::command]
fn set_alerts_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<SettingsDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    store.set_alerts_enabled(enabled).map_err(store_error)?;
    settings_from(&store)
}

#[tauri::command]
fn set_auto_update_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<SettingsDto, CommandError> {
    let settings = {
        let store = state.store.lock().map_err(|_| lock_error())?;
        store
            .set_auto_update_enabled(enabled)
            .map_err(store_error)?;
        settings_from(&store)?
    };
    if !enabled {
        state.updates.clear();
    }
    Ok(settings)
}

#[tauri::command]
fn get_update_status(state: State<'_, AppState>) -> UpdateStatusDto {
    state.updates.status()
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateStatusDto, CommandError> {
    let store = state.store.clone();
    let updates = state.updates.clone();
    Ok(updater::check_for_update(app, store, updates, true).await)
}

#[tauri::command]
async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), CommandError> {
    let updates = state.updates.clone();
    updater::install_update(app, updates)
        .await
        .map_err(|message| CommandError::new("update_install_failed", message))
}

#[tauri::command]
fn open_external(url: String, app: AppHandle) -> Result<(), CommandError> {
    if !ALLOWED_EXTERNAL_URLS.contains(&url.as_str()) {
        return Err(CommandError::new("invalid_url", "That link isn't allowed."));
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|err| CommandError::new("open_failed", err.to_string()))
}

#[tauri::command]
fn copy_text(text: String, app: AppHandle) -> Result<(), CommandError> {
    app.clipboard()
        .write_text(text)
        .map_err(|err| CommandError::new("copy_failed", err.to_string()))
}

#[tauri::command]
fn client_list_shares(
    host: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    let shares = state
        .taildrive
        .discover_shares(&tailnet, &machine)
        .map_err(map_taildrive_error)?;
    Ok(shares.into_iter().map(|entry| entry.name).collect())
}

#[tauri::command]
fn client_list_folder(
    host: String,
    share: String,
    path: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<FileEntryDto>, CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    let entries = state
        .taildrive
        .list_directory(&tailnet, &machine, &share, &path)
        .map_err(map_taildrive_error)?;
    Ok(entries.into_iter().map(FileEntryDto::from).collect())
}

fn link_request_client(host: &str) -> Result<LinkRequestClient, CommandError> {
    let config = LinkRequestClientConfig::for_host(host, DEFAULT_LINK_REQUEST_TIMEOUT)
        .map_err(map_link_request_error)?;
    Ok(LinkRequestClient::new(config))
}

#[tauri::command]
fn client_get_link_request_policy(
    host: String,
    shared_folder_id: String,
) -> Result<LinkRequestPolicy, CommandError> {
    link_request_client(&host)?
        .get_policy(&shared_folder_id)
        .map_err(map_link_request_error)
}

#[tauri::command]
fn client_submit_link_request(
    host: String,
    shared_folder_id: String,
    target: String,
    kind: String,
    expiry_days: Option<u32>,
    password: Option<String>,
) -> Result<LinkRequestResult, CommandError> {
    link_request_client(&host)?
        .submit(&LinkRequestSubmission {
            shared_folder_id,
            target,
            kind,
            expiry_days,
            password,
        })
        .map_err(map_link_request_error)
}

#[tauri::command]
fn client_list_link_requests(host: String) -> Result<Vec<ClientLinkRequest>, CommandError> {
    link_request_client(&host)?
        .list_requests()
        .map_err(map_link_request_error)
}

#[tauri::command]
fn client_download_file(
    host: String,
    share: String,
    path: Vec<String>,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    validate_item_name(&name).map_err(map_taildrive_error)?;
    let (tailnet, machine) = client_context(&state, &host)?;
    let mut relative = path;
    relative.push(name.clone());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let downloads_dir = std::env::temp_dir()
        .join("app.tailcloud")
        .join("downloads")
        .join(format!("{}-{stamp}", std::process::id()));
    fs::create_dir_all(&downloads_dir)
        .map_err(|err| CommandError::new("io_error", err.to_string()))?;
    let destination = downloads_dir.join(&name);
    state
        .taildrive
        .download_file(&tailnet, &machine, &share, &relative, &destination)
        .map_err(map_taildrive_error)?;
    app.opener()
        .open_path(destination.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|err| CommandError::new("open_failed", err.to_string()))
}

#[tauri::command]
async fn pick_upload_files(app: AppHandle) -> Result<Vec<String>, CommandError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Select one or more files to upload to this folder.")
        .pick_files(move |paths| {
            let _ = sender.send(paths);
        });
    let picked = tauri::async_runtime::spawn_blocking(move || receiver.recv().ok().flatten())
        .await
        .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
    let Some(picked) = picked else {
        return Ok(Vec::new());
    };
    let mut paths = Vec::new();
    for file_path in picked {
        let path = file_path
            .into_path()
            .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
        paths.push(path.to_string_lossy().into_owned());
    }
    Ok(paths)
}

#[tauri::command]
fn client_upload_file(
    host: String,
    share: String,
    path: Vec<String>,
    local_path: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    let local = Path::new(&local_path);
    if !local.is_file() {
        return Err(CommandError::new(
            "not_a_file",
            format!("Not a file: {local_path}"),
        ));
    }
    state
        .taildrive
        .upload_file(&tailnet, &machine, &share, &path, local)
        .map_err(map_taildrive_error)?;
    Ok(())
}

#[tauri::command]
fn client_create_folder(
    host: String,
    share: String,
    path: Vec<String>,
    name: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    state
        .taildrive
        .create_folder(&tailnet, &machine, &share, &path, &name)
        .map_err(map_taildrive_error)
}

#[tauri::command]
fn client_rename_item(
    host: String,
    share: String,
    path: Vec<String>,
    old_name: String,
    new_name: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    state
        .taildrive
        .rename_item(&tailnet, &machine, &share, &path, &old_name, &new_name)
        .map_err(map_taildrive_error)
}

#[tauri::command]
fn client_delete_item(
    host: String,
    share: String,
    path: Vec<String>,
    name: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let (tailnet, machine) = client_context(&state, &host)?;
    state
        .taildrive
        .delete_item(&tailnet, &machine, &share, &path, &name)
        .map_err(map_taildrive_error)
}

#[tauri::command]
fn list_host_folder(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<FileEntryDto>, CommandError> {
    let folder = {
        let store = state.store.lock().map_err(|_| lock_error())?;
        let folders = store.shared_folders().map_err(store_error)?;
        folders
            .into_iter()
            .find(|folder| folder.share_name == id)
            .ok_or_else(|| {
                CommandError::new("not_found", "That Shared Folder is no longer listed.")
            })?
    };
    let entries = list_local_folder(Path::new(&folder.path))
        .map_err(|err| CommandError::new("read_failed", err.to_string()))?;
    Ok(entries.into_iter().map(FileEntryDto::from).collect())
}

#[tauri::command]
fn request_quit(app: AppHandle, state: State<'_, AppState>) -> QuitResponse {
    match quit_warning(state.active_links.as_ref()) {
        None => {
            quit_app(&app);
            QuitResponse { warning: None }
        }
        Some(warning) => QuitResponse {
            warning: Some(QuitWarningDto {
                count: warning.count,
                title: warning.title,
                body: warning.body,
            }),
        },
    }
}

#[tauri::command]
fn confirm_quit(app: AppHandle) {
    quit_app(&app);
}

// ---- app entry --------------------------------------------------------------------------------

fn build_state(app: &tauri::App) -> Result<AppState, Box<dyn std::error::Error>> {
    let data_dir = match std::env::var_os("TAILCLOUD_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    let db_path = data_dir.join("tailcloud.sqlite3");
    prepare_private_data_dir(&data_dir)?;
    let store = Arc::new(Mutex::new(Store::open(&db_path)?));
    let tailscale: Arc<dyn TailscaleAdapter> = Arc::new(CliTailscale::new());
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let discovery = Arc::new(Discovery::new(
        tailscale.clone(),
        discovery_config_from_env(),
        clock.clone(),
    ));
    let taildrive = TaildriveClient::new(taildrive_config_from_env());
    let notifier: Arc<dyn LinkNotifier> = Arc::new(TauriNotifier {
        app: app.handle().clone(),
    });
    let link_server = start_link_server(LinkServerConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: Arc::new(SystemDiskSpace),
        notifier: notifier.clone(),
    })?;
    let active_links: Arc<dyn ActiveLinks> =
        Arc::new(StoreActiveLinks::new(store.clone(), clock.clone()));
    let state = AppState {
        store,
        tailscale,
        autostart: platform::autostart_for(app.handle()),
        active_links,
        notifier,
        quitting: AtomicBool::new(false),
        clock,
        discovery,
        taildrive,
        host_service: Mutex::new(HostServiceManager {
            state: HostServiceState::Stopped,
            running: None,
            announcer: None,
        }),
        link_server,
        updates: Arc::new(UpdateRuntime::new(app.package_info().version.to_string())),
    };
    {
        let guard = state
            .store
            .lock()
            .map_err(|_| "local store lock poisoned")?;
        if let Err(err) = platform::sync_autostart(&guard, state.autostart.as_ref()) {
            eprintln!("TailCloud: could not apply launch-at-login setting: {err}");
        }
    }
    Ok(state)
}

/// Starts the TailCloud desktop application.
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_updater::Builder::new()
                .default_version_comparator(|current, release| {
                    updater::allows_update(&current.to_string(), &release.version.to_string())
                })
                .build(),
        );

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        None,
    ));

    builder
        .setup(|app| {
            let state = build_state(app)?;
            app.manage(smoke::SmokeState::default());
            app.manage(state);

            #[cfg(desktop)]
            if let Err(err) = platform::setup_tray(app.handle()) {
                eprintln!("TailCloud: tray unavailable: {err}");
            }

            {
                let state = app.state::<AppState>();
                let store = state.store.clone();
                let tailscale = state.tailscale.clone();
                let clock = state.clock.clone();
                let link_port = state.link_server.local_addr().port();
                std::thread::spawn(move || {
                    if let Ok(store) = store.lock() {
                        if let Err(err) = reconcile_funnel_at_startup(
                            tailscale.as_ref(),
                            &store,
                            clock.as_ref(),
                            link_port,
                        ) {
                            if !matches!(
                                err,
                                FunnelError::Tailscale(
                                    TailscaleError::NotRunning | TailscaleError::NotFound
                                )
                            ) {
                                eprintln!("TailCloud: Funnel startup reconciliation failed: {err}");
                            }
                        }
                    }
                });
            }

            spawn_announcer_timer(app.handle().clone());
            spawn_funnel_timer(app.handle().clone());
            {
                let state = app.state::<AppState>();
                updater::start_auto_checks(
                    app.handle().clone(),
                    state.store.clone(),
                    state.updates.clone(),
                );
            }
            smoke::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let quitting = window
                    .app_handle()
                    .state::<AppState>()
                    .quitting
                    .load(Ordering::SeqCst);
                if !quitting {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            discover_hosts,
            ensure_host_service,
            check_tailscale,
            check_readiness,
            choose_folder,
            attach_folder,
            complete_onboarding,
            remove_folder,
            create_share_link,
            create_drop_link,
            list_share_links,
            edit_share_link,
            revoke_share_link,
            delete_share_link,
            set_share_link_password,
            list_link_events,
            clear_link_events,
            get_link_request_policy,
            set_link_request_policy,
            get_funnel_status,
            client_list_shares,
            client_list_folder,
            client_get_link_request_policy,
            client_submit_link_request,
            client_list_link_requests,
            client_download_file,
            pick_upload_files,
            client_upload_file,
            client_create_folder,
            client_rename_item,
            client_delete_item,
            list_host_folder,
            set_launch_at_login,
            set_alerts_enabled,
            set_auto_update_enabled,
            get_update_status,
            check_for_updates,
            install_update,
            open_external,
            copy_text,
            request_quit,
            confirm_quit,
            smoke::smoke_report
        ])
        .run(tauri::generate_context!())
        .expect("error while running TailCloud");
}
