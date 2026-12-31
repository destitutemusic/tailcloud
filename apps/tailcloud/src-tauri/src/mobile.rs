//! Mobile Client-only app shell.
//!
//! Mobile builds compile the Host out: no local SQLite store, 47800 Host
//! service, link server, Funnel, tray/autostart or `tailscale` CLI calls.
//! Instead the app runs the 47800 hello listener while open, discovers the
//! Host's Taildrive context from the WebDAV root `/`, and uses the existing
//! Client Link Request transport over `whois`-gated 47800 routes.

use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager, RunEvent, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use tailcloud_core::clock::{Clock, SystemClock};
use tailcloud_core::file_open::taildrive_error_code;
#[cfg(target_os = "android")]
use tailcloud_core::file_open::{open_downloaded_file, AndroidFileOpener, AndroidOpenRequest};
use tailcloud_core::link_client::{
    ClientLinkRequest, LinkRequestClient, LinkRequestClientConfig, LinkRequestClientError,
    LinkRequestResult, LinkRequestSubmission, DEFAULT_LINK_REQUEST_TIMEOUT,
};
use tailcloud_core::service::{
    AnnouncedHost, FileHostPinStore, MobileListener, MobileListenerConfig,
    DEFAULT_MOBILE_OFFLINE_AFTER_SECS, HOST_SERVICE_PORT,
};
use tailcloud_core::store::{prepare_private_data_dir, LinkRequestPolicy};
use tailcloud_core::taildrive::{
    machine_segment_from_magic_dns_name, validate_item_name, TaildriveClient, TaildriveConfig,
    TaildriveError, TaildriveHostContext, WebDavEntry,
};

const ALLOWED_EXTERNAL_URLS: [&str; 2] = [
    "https://tailscale.com/download",
    "https://login.tailscale.com/admin/acls/file",
];

pub struct MobileRuntime {
    listener: Option<Arc<MobileListener>>,
    listener_error: Option<String>,
    contexts: Mutex<HashMap<String, TaildriveHostContext>>,
    shared_files_path: PathBuf,
    shared_uploads_dir: PathBuf,
}

#[cfg(target_os = "android")]
#[derive(Clone)]
struct AndroidFileOpenHandle(tauri::plugin::PluginHandle<tauri::Wry>);

#[cfg(target_os = "android")]
struct AndroidPluginFileOpener {
    handle: tauri::plugin::PluginHandle<tauri::Wry>,
}

#[cfg(target_os = "android")]
impl AndroidFileOpener for AndroidPluginFileOpener {
    fn open(&self, request: &AndroidOpenRequest) -> Result<(), String> {
        self.handle
            .run_mobile_plugin::<()>("open", request)
            .map_err(|err| err.to_string())
    }
}

#[cfg(target_os = "android")]
fn android_file_open_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry, ()>::new("tailcloud-file-open")
        .setup(|app, api| {
            let handle = api.register_android_plugin("app.tailcloud", "FileOpenPlugin")?;
            app.manage(AndroidFileOpenHandle(handle));
            Ok(())
        })
        .build()
}

pub struct AppState {
    taildrive: TaildriveClient,
    mobile: MobileRuntime,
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

impl From<AnnouncedHost> for HostDto {
    fn from(host: AnnouncedHost) -> Self {
        Self {
            node_id: host.pinned_node_id,
            display_name: host.display_name,
            magic_dns_name: host.magic_dns_name,
            online: host.online,
            last_seen: Some(host.last_seen),
            pending_node_id: host.pending_node_id,
        }
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    mobile_listener_error: Option<String>,
}

fn taildrive_config_from_env() -> TaildriveConfig {
    let mut config = TaildriveConfig::default();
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

fn map_taildrive_error(err: TaildriveError) -> CommandError {
    CommandError::new(taildrive_error_code(&err), err.to_string())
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

fn link_request_client(host: &str) -> Result<LinkRequestClient, CommandError> {
    let config = LinkRequestClientConfig::for_host(host, DEFAULT_LINK_REQUEST_TIMEOUT)
        .map_err(map_link_request_error)?;
    Ok(LinkRequestClient::new(config))
}

fn host_machine(host: &str) -> Result<String, CommandError> {
    let machine = machine_segment_from_magic_dns_name(host);
    if machine.is_empty() {
        Err(CommandError::new(
            "invalid_host",
            "The Host's MagicDNS name is missing.",
        ))
    } else {
        Ok(machine)
    }
}

fn host_key(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// Resolves `<tailnet>/<machine>` without LocalAPI: uses the cached WebDAV
/// root discovery context or walks root `/` again.
fn mobile_context(state: &AppState, host: &str) -> Result<(String, String), CommandError> {
    let machine = host_machine(host)?;
    let key = host_key(host);
    if let Ok(contexts) = state.mobile.contexts.lock() {
        if let Some(context) = contexts.get(&key) {
            return Ok((context.tailnet.clone(), context.machine.clone()));
        }
    }
    let discovered = state
        .taildrive
        .discover_host_context(&machine)
        .map_err(map_taildrive_error)?;
    let Some(context) = discovered else {
        return Err(CommandError::new(
            "not_found",
            "This Host's Shared Folders aren't visible over Taildrive yet.",
        ));
    };
    let result = (context.tailnet.clone(), context.machine.clone());
    if let Ok(mut contexts) = state.mobile.contexts.lock() {
        contexts.insert(key, context);
    }
    Ok(result)
}

fn hosts_from_state(state: &AppState) -> Vec<HostDto> {
    state
        .mobile
        .listener
        .as_ref()
        .map(|listener| {
            listener
                .announced_hosts()
                .into_iter()
                .map(HostDto::from)
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapDto, CommandError> {
    Ok(BootstrapDto {
        platform: "mobile".to_string(),
        start_screen: "devices".to_string(),
        folders: Vec::<SharedFolderDto>::new(),
        settings: SettingsDto {
            launch_at_login: false,
            alerts_enabled: false,
            auto_update_enabled: false,
        },
        tailscale_available: true,
        tailscale_state: "connected".to_string(),
        host_service: "stopped".to_string(),
        hosts: hosts_from_state(&state),
        mobile_listener_error: state.mobile.listener_error.clone(),
    })
}

#[tauri::command]
fn discover_hosts(state: State<'_, AppState>) -> Result<Vec<HostDto>, CommandError> {
    Ok(hosts_from_state(&state))
}

#[tauri::command]
fn confirm_host_node_change(
    host: String,
    state: State<'_, AppState>,
) -> Result<Vec<HostDto>, CommandError> {
    let listener = state.mobile.listener.as_ref().ok_or_else(|| {
        CommandError::new(
            "listener_unavailable",
            "Host discovery isn't running while the app is open.",
        )
    })?;
    listener.confirm_node_change(&host);
    Ok(hosts_from_state(&state))
}

#[tauri::command]
fn reject_host_node_change(
    host: String,
    state: State<'_, AppState>,
) -> Result<Vec<HostDto>, CommandError> {
    let listener = state.mobile.listener.as_ref().ok_or_else(|| {
        CommandError::new(
            "listener_unavailable",
            "Host discovery isn't running while the app is open.",
        )
    })?;
    listener.reject_node_change(&host);
    Ok(hosts_from_state(&state))
}

#[tauri::command]
fn mobile_take_shared_files(state: State<'_, AppState>) -> Result<Vec<String>, CommandError> {
    let path = &state.mobile.shared_files_path;
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(Vec::new()),
    };
    let _ = fs::remove_file(path);
    let paths: Vec<String> = serde_json::from_slice(&bytes).unwrap_or_default();
    Ok(paths)
}

#[tauri::command]
fn copy_text(text: String, app: AppHandle) -> Result<(), CommandError> {
    app.clipboard()
        .write_text(text)
        .map_err(|err| CommandError::new("copy_failed", err.to_string()))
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
fn client_list_shares(
    host: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, CommandError> {
    let machine = host_machine(&host)?;
    let key = host_key(&host);
    let context = state
        .taildrive
        .discover_host_context(&machine)
        .map_err(map_taildrive_error)?;
    match context {
        Some(context) => {
            let shares = context
                .shares
                .iter()
                .map(|entry| entry.name.clone())
                .collect();
            if let Ok(mut contexts) = state.mobile.contexts.lock() {
                contexts.insert(key, context);
            }
            Ok(shares)
        }
        None => {
            if let Ok(mut contexts) = state.mobile.contexts.lock() {
                contexts.remove(&key);
            }
            Ok(Vec::new())
        }
    }
}

#[tauri::command]
fn client_list_folder(
    host: String,
    share: String,
    path: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<FileEntryDto>, CommandError> {
    let (tailnet, machine) = mobile_context(&state, &host)?;
    let entries = state
        .taildrive
        .list_directory(&tailnet, &machine, &share, &path)
        .map_err(map_taildrive_error)?;
    Ok(entries.into_iter().map(FileEntryDto::from).collect())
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
    let (tailnet, machine) = mobile_context(&state, &host)?;
    let mut relative = path;
    relative.push(name.clone());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let base = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir());
    let downloads_dir = base
        .join("downloads")
        .join(format!("{}-{stamp}", std::process::id()));
    fs::create_dir_all(&downloads_dir)
        .map_err(|err| CommandError::new("io_error", err.to_string()))?;
    let destination = downloads_dir.join(&name);
    let download = state
        .taildrive
        .download_file(&tailnet, &machine, &share, &relative, &destination)
        .map(|()| destination.clone());
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<AndroidFileOpenHandle>()
            .map(|state| state.inner().0.clone())
            .ok_or_else(|| {
                CommandError::new("open_failed", "The Android file opener is unavailable.")
            })?;
        let opener = AndroidPluginFileOpener { handle };
        return open_downloaded_file(download, &name, &opener)
            .map_err(|err| CommandError::new(err.code(), err.message().to_string()));
    }
    #[cfg(not(target_os = "android"))]
    {
        download.map_err(map_taildrive_error)?;
        app.opener()
            .open_path(destination.to_string_lossy().into_owned(), None::<&str>)
            .map_err(|err| CommandError::new("open_failed", err.to_string()))
    }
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
    let (tailnet, machine) = mobile_context(&state, &host)?;
    let local = std::path::Path::new(&local_path);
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
    let (tailnet, machine) = mobile_context(&state, &host)?;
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
    let (tailnet, machine) = mobile_context(&state, &host)?;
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
    let (tailnet, machine) = mobile_context(&state, &host)?;
    state
        .taildrive
        .delete_item(&tailnet, &machine, &share, &path, &name)
        .map_err(map_taildrive_error)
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

fn build_state(app: &tauri::App) -> Result<AppState, Box<dyn std::error::Error>> {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let taildrive = TaildriveClient::new(taildrive_config_from_env());
    let data_dir = match std::env::var_os("TAILCLOUD_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    prepare_private_data_dir(&data_dir)?;
    let pin_store = Arc::new(FileHostPinStore::new(
        data_dir.join("tailcloud-mobile-host-pins.json"),
    ));
    let bind_addr: SocketAddr = std::env::var("TAILCLOUD_MOBILE_LISTENER_ADDR")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], HOST_SERVICE_PORT)));
    let (listener, listener_error) = match MobileListener::start(MobileListenerConfig {
        bind_addr,
        clock,
        pin_store,
        offline_after_secs: DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
    }) {
        Ok(listener) => (Some(Arc::new(listener)), None),
        Err(err) => {
            eprintln!("TailCloud: mobile Host listener could not start on {bind_addr}: {err}");
            (None, Some(err.to_string()))
        }
    };
    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir());
    let shared_files_path = cache_dir.join("tailcloud-shared-files.json");
    let shared_uploads_dir = cache_dir.join("shared-uploads");
    Ok(AppState {
        taildrive,
        mobile: MobileRuntime {
            listener,
            listener_error,
            contexts: Mutex::new(HashMap::new()),
            shared_files_path,
            shared_uploads_dir,
        },
    })
}

fn enqueue_shared_paths(state: &AppState, paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    if fs::create_dir_all(&state.mobile.shared_uploads_dir).is_err() {
        return;
    }
    let mut queued: Vec<String> = fs::read(&state.mobile.shared_files_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    for (index, source) in paths.iter().enumerate() {
        let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let safe_name = name.replace(['/', '\\', '\0'], "_");
        let destination = state
            .mobile
            .shared_uploads_dir
            .join(format!("{stamp}-{index}-{safe_name}"));
        if fs::copy(source, &destination).is_ok() {
            queued.push(destination.to_string_lossy().into_owned());
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&queued) {
        let _ = fs::write(&state.mobile.shared_files_path, bytes);
    }
}

/// Starts the TailCloud mobile Client app.
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_file_open_plugin());

    let app = builder
        .setup(|app| {
            let state = build_state(app)?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            discover_hosts,
            confirm_host_node_change,
            reject_host_node_change,
            mobile_take_shared_files,
            copy_text,
            open_external,
            client_list_shares,
            client_list_folder,
            client_download_file,
            pick_upload_files,
            client_upload_file,
            client_create_folder,
            client_rename_item,
            client_delete_item,
            client_get_link_request_policy,
            client_submit_link_request,
            client_list_link_requests
        ])
        .build(tauri::generate_context!())
        .expect("error while building TailCloud");

    app.run(|app_handle, event| {
        if let RunEvent::Opened { urls } = event {
            let paths: Vec<PathBuf> = urls
                .into_iter()
                .filter_map(|url| url.to_file_path().ok())
                .collect();
            if let Some(state) = app_handle.try_state::<AppState>() {
                enqueue_shared_paths(&state, &paths);
            }
        }
    });
}
