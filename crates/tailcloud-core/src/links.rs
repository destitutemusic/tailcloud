//! Public Share Links: Download Links (#23), the loopback link server, and
//! the active-link seam used by the Host Quit flow.
//!
//! Share Links are served by a loopback-only HTTP server mounted by Tailscale
//! Funnel; the server never trusts a client-supplied recipient address and
//! always checks the link's live state (unknown, expired and revoked tokens
//! produce the same unavailable page).

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::body::{to_bytes, Body};
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum::Router;
use bytes::Bytes;
use futures_core::Stream;
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use sha2::{Digest, Sha256};

use crate::clock::Clock;
use crate::funnel::{sync_funnel, FunnelError, FunnelStateKind};
use crate::service::{bind_listeners, BindError, RunningServer};
use crate::store::{
    LinkEvent, ShareLink, Store, StoreError, KIND_DOWNLOAD, KIND_DROP, TARGET_KIND_FILE,
    TARGET_KIND_FOLDER,
};
use crate::tailscale::{TailscaleAdapter, TailscaleError, TailscaleStatus};

/// Source of the number of active Share Links on this Host.
pub trait ActiveLinks: Send + Sync {
    fn active_link_count(&self) -> usize;
}

/// The seam's default: no active links.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoActiveLinks;

impl ActiveLinks for NoActiveLinks {
    fn active_link_count(&self) -> usize {
        0
    }
}

/// Live active-link count backed by the local store and injected clock.
pub struct StoreActiveLinks {
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
}

impl StoreActiveLinks {
    pub fn new(store: Arc<Mutex<Store>>, clock: Arc<dyn Clock>) -> Self {
        Self { store, clock }
    }
}

impl ActiveLinks for StoreActiveLinks {
    fn active_link_count(&self) -> usize {
        let now = self.clock.now_epoch_secs();
        self.store
            .lock()
            .ok()
            .and_then(|store| store.active_share_link_count(now).ok())
            .unwrap_or(0)
    }
}

/// Copy shown when quitting with active Share Links would take them offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuitWarning {
    pub count: usize,
    pub title: String,
    pub body: String,
}

/// Returns the Quit warning when active links exist; `None` means quit
/// normally without a warning.
pub fn quit_warning(links: &dyn ActiveLinks) -> Option<QuitWarning> {
    let count = links.active_link_count();
    if count == 0 {
        return None;
    }
    let verb = if count == 1 { "Link is" } else { "Links are" };
    Some(QuitWarning {
        count,
        title: format!("Quit TailCloud while {count} Share {verb} active?"),
        body: "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.".to_string(),
    })
}

// ---- link model helpers ------------------------------------------------------------------------

pub const SHARE_LINK_TOKEN_BYTES: usize = 16;
pub const SHARE_LINK_TOKEN_LENGTH: usize = 22;

pub const LINK_EVENT_CREATED: &str = "created";
pub const LINK_EVENT_PASSWORD_SET: &str = "password_set";
pub const LINK_EVENT_EXPIRY_CHANGED: &str = "expiry_changed";
pub const LINK_EVENT_REVOKED: &str = "revoked";
pub const LINK_EVENT_DOWNLOAD: &str = "download";
pub const LINK_EVENT_UPLOAD: &str = "upload";

/// Desktop alert seam. Implementations show a native notification; tests use
/// a fake to assert alerts and the `alertsEnabled` switch.
pub trait LinkNotifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

/// The default notifier when no desktop integration is wired (tests, headless).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopNotifier;

impl LinkNotifier for NoopNotifier {
    fn notify(&self, _title: &str, _body: &str) {}
}

/// Shows an alert only when the Host Owner's alerts setting is enabled at the
/// moment of the event, so toggling Settings takes effect immediately.
pub fn notify_if_alerts_enabled(
    store: &Store,
    notifier: &dyn LinkNotifier,
    title: &str,
    body: &str,
) {
    if store.alerts_enabled().unwrap_or(false) {
        notifier.notify(title, body);
    }
}

fn link_event(
    link_id: &str,
    timestamp: i64,
    event: &str,
    name: Option<String>,
    size_bytes: Option<u64>,
    completed: Option<bool>,
    recipient_ip: Option<String>,
) -> LinkEvent {
    LinkEvent {
        id: 0,
        link_id: link_id.to_string(),
        timestamp,
        event: event.to_string(),
        name,
        size_bytes,
        completed,
        recipient_ip,
        login_name: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStatus {
    Active,
    Expired,
    Revoked,
}

impl LinkStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
        }
    }
}

/// Active means not revoked and not expired (expires_at == now counts as
/// expired). Revoked wins over expired.
pub fn link_status(link: &ShareLink, now: i64) -> LinkStatus {
    if link.revoked {
        LinkStatus::Revoked
    } else if link.expires_at.is_some_and(|expires| expires <= now) {
        LinkStatus::Expired
    } else {
        LinkStatus::Active
    }
}

#[derive(Debug)]
pub enum LinkError {
    Store(StoreError),
    Tailscale(TailscaleError),
    Funnel(FunnelError),
    FolderNotFound(String),
    TargetNotFound(String),
    InvalidTarget(String),
    TargetNotFolder(String),
    InvalidExpiry(u32),
    LinkNotFound(String),
    TokenGeneration(String),
    PasswordHash(String),
    InvalidPassword(String),
    Io(io::Error),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(err) => write!(f, "{err}"),
            Self::Tailscale(err) => write!(f, "{err}"),
            Self::Funnel(err) => write!(f, "{err}"),
            Self::FolderNotFound(id) => write!(f, "Shared Folder not found: {id}"),
            Self::TargetNotFound(path) => write!(f, "target not found: {path}"),
            Self::InvalidTarget(path) => write!(f, "invalid Share Link target: {path}"),
            Self::TargetNotFolder(path) => {
                write!(f, "Drop Links can only target a folder: {path}")
            }
            Self::InvalidExpiry(days) => write!(f, "unsupported expiry: {days} days"),
            Self::LinkNotFound(id) => write!(f, "Share Link not found: {id}"),
            Self::TokenGeneration(message) => {
                write!(f, "could not generate a link token: {message}")
            }
            Self::PasswordHash(message) => {
                write!(f, "could not hash the Share Link password: {message}")
            }
            Self::InvalidPassword(message) => write!(f, "{message}"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for LinkError {}

impl From<StoreError> for LinkError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

impl From<TailscaleError> for LinkError {
    fn from(value: TailscaleError) -> Self {
        Self::Tailscale(value)
    }
}

impl From<FunnelError> for LinkError {
    fn from(value: FunnelError) -> Self {
        Self::Funnel(value)
    }
}

impl From<io::Error> for LinkError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn base64url_no_pad(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let (chunks, remainder) = bytes.as_chunks::<3>();
    for chunk in chunks {
        let value = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(BASE64URL_ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(BASE64URL_ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(BASE64URL_ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push(BASE64URL_ALPHABET[(value & 63) as usize] as char);
    }
    match remainder {
        [first] => {
            let value = u32::from(*first) << 16;
            out.push(BASE64URL_ALPHABET[((value >> 18) & 63) as usize] as char);
            out.push(BASE64URL_ALPHABET[((value >> 12) & 63) as usize] as char);
        }
        [first, second] => {
            let value = (u32::from(*first) << 16) | (u32::from(*second) << 8);
            out.push(BASE64URL_ALPHABET[((value >> 18) & 63) as usize] as char);
            out.push(BASE64URL_ALPHABET[((value >> 12) & 63) as usize] as char);
            out.push(BASE64URL_ALPHABET[((value >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

pub fn generate_token() -> Result<String, LinkError> {
    let mut bytes = [0u8; SHARE_LINK_TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|err| LinkError::TokenGeneration(err.to_string()))?;
    Ok(base64url_no_pad(&bytes))
}

/// URL shown to Recipients: HTTPS via Funnel; `:port` is omitted only for 443.
pub fn recipient_url(host_name: &str, funnel_port: u16, token: &str) -> String {
    let host = host_name.trim().trim_end_matches('.');
    if funnel_port == 443 {
        format!("https://{host}/s/{token}")
    } else {
        format!("https://{host}:{funnel_port}/s/{token}")
    }
}

pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.0;
    let mut index = 0usize;
    while value >= 1024.0 && index < units.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    if value >= 10.0 {
        format!("{} {}", value.round() as u64, units[index])
    } else {
        format!("{value:.1} {}", units[index])
    }
}

/// Recipient IP for logs/limits: the first address in the trusted
/// `X-Forwarded-For` header written by the local `tailscaled` proxy, or
/// `127.0.0.1` when absent in loopback tests. Other client-supplied headers
/// (`Forwarded`, `X-Real-IP`, ...) are ignored.
pub fn recipient_ip(headers: &HeaderMap) -> String {
    if let Some(value) = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
    {
        if let Some(first) = value
            .split(',')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Ok(ip) = first.parse::<IpAddr>() {
                return ip.to_string();
            }
            if let Ok(addr) = first.parse::<SocketAddr>() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn validate_expiry(expiry_days: Option<u32>) -> Result<(), LinkError> {
    match expiry_days {
        None | Some(1) | Some(7) | Some(30) => Ok(()),
        Some(days) => Err(LinkError::InvalidExpiry(days)),
    }
}

fn parse_relative_segments(target: &str) -> Result<Vec<String>, LinkError> {
    if target.is_empty()
        || target.starts_with('/')
        || target.ends_with('/')
        || target.contains('\\')
        || target.contains('\0')
    {
        return Err(LinkError::InvalidTarget(target.to_string()));
    }
    let mut segments = Vec::new();
    for segment in target.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(LinkError::InvalidTarget(target.to_string()));
        }
        segments.push(segment.to_string());
    }
    Ok(segments)
}

fn target_segments_from_link(target: &str) -> Option<Vec<String>> {
    parse_relative_segments(target).ok()
}

enum ConfinedError {
    NotFound,
    Outside,
    Io(io::Error),
}

fn resolve_existing_under(root: &Path, segments: &[String]) -> Result<PathBuf, ConfinedError> {
    let mut candidate = root.to_path_buf();
    for segment in segments {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains('/')
            || segment.contains('\\')
            || segment.contains('\0')
        {
            return Err(ConfinedError::Outside);
        }
        candidate.push(segment);
    }
    let canonical = match fs::canonicalize(&candidate) {
        Ok(path) => path,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(ConfinedError::NotFound),
        Err(err) => return Err(ConfinedError::Io(err)),
    };
    if !canonical.starts_with(root) {
        return Err(ConfinedError::Outside);
    }
    Ok(canonical)
}

pub const PASSWORD_SESSION_TTL_SECS: i64 = 3600;
const PASSWORD_SESSION_BYTES: usize = 32;
const PASSWORD_SALT_BYTES: usize = 16;

fn link_argon2() -> Argon2<'static> {
    #[cfg(debug_assertions)]
    {
        // Unoptimised debug builds make the default Argon2id cost very slow in
        // tests; verification reads the parameters from the stored PHC string,
        // so release builds still create/verify with the full default params.
        use argon2::{Algorithm, Params, Version};
        let params = Params::new(4096, 1, 1, None).expect("valid debug Argon2 params");
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
    }
    #[cfg(not(debug_assertions))]
    {
        Argon2::default()
    }
}

/// Hashes a Share Link password with Argon2id and a fresh per-link salt
/// generated from `getrandom`. The returned PHC string is the only form
/// stored anywhere.
pub fn hash_link_password(password: &str) -> Result<String, LinkError> {
    let mut salt_bytes = [0u8; PASSWORD_SALT_BYTES];
    getrandom::fill(&mut salt_bytes).map_err(|err| LinkError::PasswordHash(err.to_string()))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|err| LinkError::PasswordHash(err.to_string()))?;
    link_argon2()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| LinkError::PasswordHash(err.to_string()))
}

fn verify_link_password(password: &str, password_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(password_hash) else {
        return false;
    };
    link_argon2()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn hash_session_token(token: &str) -> String {
    base64url_no_pad(&Sha256::digest(token.as_bytes()))
}

fn generate_session_token() -> Result<String, LinkError> {
    let mut bytes = [0u8; PASSWORD_SESSION_BYTES];
    getrandom::fill(&mut bytes).map_err(|err| LinkError::TokenGeneration(err.to_string()))?;
    Ok(base64url_no_pad(&bytes))
}

pub struct DownloadLinkRequest<'a> {
    pub shared_folder_id: &'a str,
    pub target: &'a str,
    pub label: Option<&'a str>,
    pub expiry_days: Option<u32>,
    pub password: Option<&'a str>,
}

/// Creates a Download Link for a file or folder in a Shared Folder and
/// reconciles the Funnel mount (first active link adds it). Pre-flights
/// Funnel readiness/ports before inserting the link so failures leave no
/// stored link behind.
pub fn create_download_link(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    request: DownloadLinkRequest<'_>,
) -> Result<ShareLink, LinkError> {
    create_link_for_kind(tailscale, store, clock, link_port, request, KIND_DOWNLOAD)
}

/// Creates a Drop Link targeting a folder in a Shared Folder. The target must
/// resolve to an existing directory inside the Shared Folder.
pub fn create_drop_link(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    request: DownloadLinkRequest<'_>,
) -> Result<ShareLink, LinkError> {
    create_link_for_kind(tailscale, store, clock, link_port, request, KIND_DROP)
}

fn create_link_for_kind(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    request: DownloadLinkRequest<'_>,
    kind: &str,
) -> Result<ShareLink, LinkError> {
    validate_expiry(request.expiry_days)?;

    let folder = store
        .shared_folders()?
        .into_iter()
        .find(|folder| folder.share_name == request.shared_folder_id)
        .ok_or_else(|| LinkError::FolderNotFound(request.shared_folder_id.to_string()))?;
    let root = fs::canonicalize(&folder.path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => LinkError::FolderNotFound(folder.share_name.clone()),
        _ => LinkError::Io(err),
    })?;
    let segments = parse_relative_segments(request.target)?;
    let target_path = match resolve_existing_under(&root, &segments) {
        Ok(path) => path,
        Err(ConfinedError::NotFound) => {
            return Err(LinkError::TargetNotFound(request.target.to_string()))
        }
        Err(ConfinedError::Outside) => {
            return Err(LinkError::InvalidTarget(request.target.to_string()))
        }
        Err(ConfinedError::Io(err)) => return Err(LinkError::Io(err)),
    };
    let metadata = fs::metadata(&target_path)?;
    let target_kind = if metadata.is_dir() {
        TARGET_KIND_FOLDER
    } else if metadata.is_file() {
        TARGET_KIND_FILE
    } else {
        return Err(LinkError::InvalidTarget(request.target.to_string()));
    };
    if kind == KIND_DROP && target_kind != TARGET_KIND_FOLDER {
        return Err(LinkError::TargetNotFolder(request.target.to_string()));
    }
    let normalized_target = segments.join("/");
    let label = request
        .label
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(str::to_string);

    let now = clock.now_epoch_secs();
    let status = crate::funnel::funnel_status(tailscale, store, link_port, now)?;
    match status.state {
        FunnelStateKind::PortsTaken => {
            return Err(LinkError::Funnel(FunnelError::AllPortsTaken { link_port }));
        }
        FunnelStateKind::ApprovalRequired => {
            return Err(LinkError::Funnel(FunnelError::ApprovalRequired {
                funnel_port: status.funnel_port.unwrap_or(443),
                link_port,
                command: status.command.unwrap_or_else(|| {
                    crate::funnel::funnel_command(status.funnel_port.unwrap_or(443), link_port)
                }),
            }));
        }
        FunnelStateKind::Ready => {}
    }

    let password_hash = match request.password {
        Some(password) if !password.is_empty() => Some(hash_link_password(password)?),
        _ => None,
    };
    let token = generate_token()?;
    let id = generate_token()?;
    let expires_at = request
        .expiry_days
        .map(|days| now + i64::from(days) * 86_400);
    let link = ShareLink {
        id,
        token,
        kind: kind.to_string(),
        shared_folder_id: folder.share_name.clone(),
        target: normalized_target,
        target_kind: target_kind.to_string(),
        label,
        expiry_days: request.expiry_days,
        password_hash,
        created_at: now,
        expires_at,
        revoked: false,
        revoked_at: None,
        requested_by: None,
    };
    store.insert_share_link(&link)?;
    if let Err(err) = store.insert_link_event(&link_event(
        &link.id,
        now,
        LINK_EVENT_CREATED,
        Some(link.target.clone()),
        None,
        None,
        None,
    )) {
        let _ = store.delete_share_link(&link.id);
        return Err(LinkError::Store(err));
    }
    if let Err(err) = sync_funnel(tailscale, store, clock, link_port) {
        let _ = store.delete_share_link(&link.id);
        return Err(LinkError::Funnel(err));
    }
    Ok(link)
}

/// Sets, changes or removes (`password = None`) a Share Link's password.
/// Existing password sessions for the link are invalidated; the change is
/// logged as `password_set` without any secret material.
pub fn set_link_password(
    store: &Store,
    clock: &dyn Clock,
    id: &str,
    password: Option<&str>,
) -> Result<ShareLink, LinkError> {
    if store.share_link_by_id(id)?.is_none() {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    let password_hash = match password {
        Some(value) if !value.is_empty() => Some(hash_link_password(value)?),
        _ => None,
    };
    if !store.set_share_link_password(id, password_hash.as_deref())? {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    let now = clock.now_epoch_secs();
    store.insert_link_event(&link_event(
        id,
        now,
        LINK_EVENT_PASSWORD_SET,
        None,
        None,
        None,
        None,
    ))?;
    store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiryUpdate {
    Keep,
    Never,
    Days(u32),
}

#[derive(Debug)]
pub enum PasswordUpdate<'a> {
    Keep,
    Remove,
    Set(&'a str),
}

pub struct EditLinkRequest<'a> {
    pub label: Option<&'a str>,
    pub expiry: ExpiryUpdate,
    pub password: PasswordUpdate<'a>,
}

/// Edits a Share Link's label, expiry and password. Revoked stays revoked.
/// Expiry changes are logged and reconcile the Funnel mount; password changes
/// are hashed with Argon2id and logged as `password_set` with no secret.
pub fn edit_link(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    id: &str,
    request: EditLinkRequest<'_>,
) -> Result<ShareLink, LinkError> {
    let existing = store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))?;
    let now = clock.now_epoch_secs();

    let label = request
        .label
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(str::to_string);
    let (new_expiry_days, new_expires_at) = match request.expiry {
        ExpiryUpdate::Keep => (existing.expiry_days, existing.expires_at),
        ExpiryUpdate::Never => (None, None),
        ExpiryUpdate::Days(days) => {
            validate_expiry(Some(days))?;
            (Some(days), Some(now + i64::from(days) * 86_400))
        }
    };
    let expiry_changed =
        new_expiry_days != existing.expiry_days || new_expires_at != existing.expires_at;

    let (password_change, password_changed) = match request.password {
        PasswordUpdate::Keep => (None, false),
        PasswordUpdate::Remove => (Some(None), true),
        PasswordUpdate::Set(password) => {
            if password.is_empty() {
                return Err(LinkError::InvalidPassword(
                    "Enter a password or choose to keep the current one.".to_string(),
                ));
            }
            (Some(Some(hash_link_password(password)?)), true)
        }
    };

    let password_ref = password_change.as_ref().map(|change| change.as_deref());
    if !store.update_share_link(
        id,
        label.as_deref(),
        new_expiry_days,
        new_expires_at,
        password_ref,
    )? {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }

    if expiry_changed {
        store.insert_link_event(&link_event(
            id,
            now,
            LINK_EVENT_EXPIRY_CHANGED,
            None,
            None,
            None,
            None,
        ))?;
        let _ = sync_funnel(tailscale, store, clock, link_port);
    }
    if password_changed {
        store.insert_link_event(&link_event(
            id,
            now,
            LINK_EVENT_PASSWORD_SET,
            None,
            None,
            None,
            None,
        ))?;
    }
    store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))
}

/// Permanently deletes a Share Link, its password sessions and its activity
/// log. Deleting an active link reconciles the Funnel mount.
pub fn delete_link(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    id: &str,
) -> Result<(), LinkError> {
    let link = store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))?;
    let was_active = link_status(&link, clock.now_epoch_secs()) == LinkStatus::Active;
    if !store.delete_share_link(id)? {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    if was_active {
        let _ = sync_funnel(tailscale, store, clock, link_port);
    }
    Ok(())
}

/// Events for one link, newest first. Available for active, expired and
/// revoked links until the log is cleared or the link is deleted.
pub fn link_log(store: &Store, id: &str) -> Result<Vec<LinkEvent>, LinkError> {
    if store.share_link_by_id(id)?.is_none() {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    Ok(store.link_events_for(id)?)
}

/// Clears one link's activity log; later events are logged normally.
pub fn clear_link_log(store: &Store, id: &str) -> Result<(), LinkError> {
    if store.share_link_by_id(id)?.is_none() {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    store.clear_link_events(id)?;
    Ok(())
}

/// Revokes a Share Link permanently and reconciles the Funnel mount (removing
/// it when no active links remain). Revocation is persisted first; a Funnel
/// cleanup failure is retried at the next startup reconciliation.
pub fn revoke_link(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
    id: &str,
) -> Result<ShareLink, LinkError> {
    let now = clock.now_epoch_secs();
    let existing = store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))?;
    if !store.revoke_share_link(id, now)? {
        return Err(LinkError::LinkNotFound(id.to_string()));
    }
    if !existing.revoked {
        store.insert_link_event(&link_event(
            id,
            now,
            LINK_EVENT_REVOKED,
            None,
            None,
            None,
            None,
        ))?;
    }
    let _ = sync_funnel(tailscale, store, clock, link_port);
    store
        .share_link_by_id(id)?
        .ok_or_else(|| LinkError::LinkNotFound(id.to_string()))
}

/// Startup/reconciliation helper: removes or adds the Funnel mount according
/// to the store's active link count at the current clock time.
pub fn reconcile_funnel_at_startup(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
) -> Result<crate::funnel::FunnelStatus, FunnelError> {
    sync_funnel(tailscale, store, clock, link_port)
}

/// Returns the Funnel port remembered for this Host, if any.
pub fn remembered_funnel_port(store: &Store) -> Option<u16> {
    store
        .setting(crate::funnel::SETTING_FUNNEL_PORT)
        .ok()
        .flatten()
        .and_then(|value| value.parse::<u16>().ok())
}

/// Returns the stored public hostname used for link URLs, if any.
pub fn remembered_funnel_hostname(store: &Store) -> Option<String> {
    store
        .setting(crate::funnel::SETTING_FUNNEL_HOSTNAME)
        .ok()
        .flatten()
        .filter(|value| !value.is_empty())
}

pub fn funnel_capability_present(status: &TailscaleStatus) -> bool {
    crate::funnel::funnel_capability_present(status)
}

// ---- loopback link server ----------------------------------------------------------------------

/// Disk capacity snapshot used for the Drop Link upload floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

/// Injectable disk-space reader for the upload floor.
pub trait DiskSpaceReader: Send + Sync {
    fn read(&self, path: &Path) -> io::Result<DiskSpace>;
}

/// Real filesystem disk-space reader.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDiskSpace;

#[cfg(unix)]
impl DiskSpaceReader for SystemDiskSpace {
    fn read(&self, path: &Path) -> io::Result<DiskSpace> {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let block = if stat.f_frsize > 0 {
            stat.f_frsize as u64
        } else {
            stat.f_bsize as u64
        };
        Ok(DiskSpace {
            total_bytes: (stat.f_blocks as u64).saturating_mul(block),
            available_bytes: (stat.f_bavail as u64).saturating_mul(block),
        })
    }
}

#[cfg(windows)]
impl DiskSpaceReader for SystemDiskSpace {
    fn read(&self, path: &Path) -> io::Result<DiskSpace> {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut available = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(DiskSpace {
            total_bytes: total,
            available_bytes: available,
        })
    }
}

#[cfg(not(any(unix, windows)))]
impl DiskSpaceReader for SystemDiskSpace {
    fn read(&self, _path: &Path) -> io::Result<DiskSpace> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "disk space reading is not available on this platform",
        ))
    }
}

/// Uploads are refused if free space would drop below the larger of 1 GiB or
/// 5% of total disk capacity.
pub fn required_free_floor(space: DiskSpace) -> u64 {
    const ONE_GIB: u64 = 1024 * 1024 * 1024;
    ONE_GIB.max(space.total_bytes / 20)
}

pub struct LinkServerConfig {
    pub bind_addr: SocketAddr,
    pub store: Arc<Mutex<Store>>,
    pub clock: Arc<dyn Clock>,
    pub disk_space: Arc<dyn DiskSpaceReader>,
    pub notifier: Arc<dyn LinkNotifier>,
}

#[derive(Debug)]
pub enum LinkServerStartError {
    NonLoopback(SocketAddr),
    Bind(BindError),
}

impl fmt::Display for LinkServerStartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonLoopback(addr) => write!(f, "link server must bind loopback, not {addr}"),
            Self::Bind(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for LinkServerStartError {}

const RATE_LIMIT_BURST: f64 = 30.0;
const RATE_LIMIT_REFILL_PER_SEC: f64 = 1.0;
const LOCKOUT_THRESHOLD: u32 = 5;
const LOCKOUT_BASE_SECS: i64 = 60;
const LOCKOUT_CAP_SECS: i64 = 900;
const SESSION_COOKIE_NAME: &str = "tc_session";

#[derive(Debug, Clone, Copy, Default)]
struct TokenBucket {
    tokens: f64,
    last_refill: i64,
}

#[derive(Debug, Clone, Default)]
struct LockoutState {
    failures: u32,
    lockout_level: u32,
    locked_until: Option<i64>,
}

#[derive(Debug, Default)]
struct AuthState {
    rate: HashMap<String, TokenBucket>,
    lockouts: HashMap<(String, String), LockoutState>,
}

impl AuthState {
    fn allow_request(&mut self, ip: &str, now: i64) -> bool {
        let bucket = self.rate.entry(ip.to_string()).or_insert(TokenBucket {
            tokens: RATE_LIMIT_BURST,
            last_refill: now,
        });
        let elapsed = now.saturating_sub(bucket.last_refill).max(0) as f64;
        if elapsed > 0.0 {
            bucket.tokens =
                (bucket.tokens + elapsed * RATE_LIMIT_REFILL_PER_SEC).min(RATE_LIMIT_BURST);
            bucket.last_refill = now;
        }
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    fn lockout_remaining(&mut self, link_id: &str, ip: &str, now: i64) -> Option<i64> {
        let key = (link_id.to_string(), ip.to_string());
        let entry = self.lockouts.get_mut(&key)?;
        match entry.locked_until {
            Some(until) if until > now => Some(until - now),
            Some(_) => {
                entry.locked_until = None;
                entry.failures = 0;
                None
            }
            None => None,
        }
    }

    fn record_password_failure(&mut self, link_id: &str, ip: &str, now: i64) -> Option<i64> {
        let key = (link_id.to_string(), ip.to_string());
        let entry = self.lockouts.entry(key).or_default();
        if entry.locked_until.is_some_and(|until| until <= now) {
            entry.locked_until = None;
            entry.failures = 0;
        }
        entry.failures += 1;
        if entry.failures >= LOCKOUT_THRESHOLD {
            let exponent = entry.lockout_level.min(4);
            let seconds = (LOCKOUT_BASE_SECS * (1i64 << exponent)).min(LOCKOUT_CAP_SECS);
            entry.lockout_level = (entry.lockout_level + 1).min(4);
            entry.failures = 0;
            entry.locked_until = Some(now + seconds);
            return Some(seconds);
        }
        None
    }

    fn reset_password_failures(&mut self, link_id: &str, ip: &str) {
        self.lockouts.remove(&(link_id.to_string(), ip.to_string()));
    }
}

struct LinkServerInner {
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
    auth: Mutex<AuthState>,
    disk_space: Arc<dyn DiskSpaceReader>,
    notifier: Arc<dyn LinkNotifier>,
    uploads: Arc<Mutex<HashMap<String, usize>>>,
}

pub struct RunningLinkServer {
    addr: SocketAddr,
    server: RunningServer,
    _inner: Arc<LinkServerInner>,
}

impl RunningLinkServer {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn shutdown(self) {
        self.server.shutdown();
    }
}

/// Starts the loopback-only link server (`/s/<token>`, `/f/<path>`, `/zip`;
/// plain 404 elsewhere).
pub fn start_link_server(
    config: LinkServerConfig,
) -> Result<RunningLinkServer, LinkServerStartError> {
    if !config.bind_addr.ip().is_loopback() {
        return Err(LinkServerStartError::NonLoopback(config.bind_addr));
    }
    let bound = bind_listeners(&[config.bind_addr]).map_err(LinkServerStartError::Bind)?;
    let addr = bound
        .addresses()
        .first()
        .copied()
        .unwrap_or(config.bind_addr);
    if let Ok(store) = config.store.lock() {
        let _ = cleanup_orphaned_upload_parts(&store);
    }
    let inner = Arc::new(LinkServerInner {
        store: config.store,
        clock: config.clock,
        auth: Mutex::new(AuthState::default()),
        disk_space: config.disk_space,
        notifier: config.notifier,
        uploads: Arc::new(Mutex::new(HashMap::new())),
    });
    let router: Router = Router::new()
        .fallback(link_dispatch)
        .layer(DefaultBodyLimit::disable())
        .with_state(inner.clone());
    let server = RunningServer::spawn(bound, router);
    Ok(RunningLinkServer {
        addr,
        server,
        _inner: inner,
    })
}

fn base64_standard(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let (chunks, remainder) = bytes.as_chunks::<3>();
    for chunk in chunks {
        let value = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        out.push(ALPHABET[(value & 63) as usize] as char);
    }
    match remainder {
        [first] => {
            let value = u32::from(*first) << 16;
            out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [first, second] => {
            let value = (u32::from(*first) << 16) | (u32::from(*second) << 8);
            out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
            out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

const UPLOAD_SCRIPT: &str = r#"
(function () {
  var form = document.getElementById('upload-form');
  var input = document.getElementById('file-input');
  var rows = document.getElementById('upload-rows');
  var errorBox = document.getElementById('upload-error');
  var done = document.getElementById('done-btn');
  if (!form || !input || !rows || !errorBox || !done) return;
  var pending = 0;

  function addRow(name) {
    var row = document.createElement('div');
    row.className = 'web-row';
    var label = document.createElement('span');
    label.className = 'w-name';
    label.textContent = name;
    var status = document.createElement('span');
    status.className = 'w-size';
    status.textContent = ' · Waiting';
    row.appendChild(label);
    row.appendChild(status);
    rows.appendChild(row);
    return status;
  }

  function showError(message) {
    errorBox.textContent = message;
    errorBox.hidden = false;
  }

  function finishOne() {
    pending -= 1;
    if (pending <= 0) {
      pending = 0;
      done.hidden = false;
    }
  }

  input.addEventListener('change', function () {
    errorBox.hidden = true;
    rows.innerHTML = '';
    var files = Array.prototype.slice.call(input.files || []);
    if (!files.length) {
      rows.hidden = true;
      done.hidden = true;
      return;
    }
    rows.hidden = false;
    done.hidden = true;
    pending = files.length;
    files.forEach(function (file) {
      var status = addRow(file.name);
      var xhr = new XMLHttpRequest();
      xhr.open('POST', form.action);
      xhr.upload.onprogress = function (event) {
        if (event.lengthComputable && event.total > 0) {
          var pct = Math.min(100, Math.round((event.loaded / event.total) * 100));
          status.textContent = ' · ' + pct + '%';
        }
      };
      xhr.onload = function () {
        if (xhr.status >= 200 && xhr.status < 300) {
          status.textContent = ' · Uploaded';
        } else {
          var message = 'Upload failed. Try again.';
          if (xhr.status === 401) {
            message = 'This link needs a password. Refresh the page and enter it.';
          } else if (xhr.status === 429) {
            message = 'Too many uploads are running. Wait a moment and try again.';
          } else {
            try {
              var body = JSON.parse(xhr.responseText);
              if (body && typeof body.message === 'string') message = body.message;
            } catch (ignored) {}
          }
          status.textContent = ' · Failed';
          showError(message);
        }
        finishOne();
      };
      xhr.onerror = function () {
        status.textContent = ' · Failed';
        showError('Upload failed. Check your connection and try again.');
        finishOne();
      };
      var data = new FormData();
      data.append('files', file, file.name);
      xhr.send(data);
    });
  });

  done.addEventListener('click', function () {
    window.location.href = window.location.pathname;
  });
})();
"#;

fn content_security_policy() -> &'static str {
    static POLICY: OnceLock<String> = OnceLock::new();
    POLICY
        .get_or_init(|| {
            let style_digest = Sha256::digest(WEB_CSS.as_bytes());
            let script_digest = Sha256::digest(UPLOAD_SCRIPT.as_bytes());
            format!(
                "default-src 'self'; style-src 'self' 'sha256-{}'; script-src 'self' 'sha256-{}'; img-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
                base64_standard(&style_digest),
                base64_standard(&script_digest)
            )
        })
        .as_str()
}

fn security_headers(response: &mut Response) {
    let headers = response.headers_mut();
    headers.insert(
        "Content-Security-Policy",
        HeaderValue::from_str(content_security_policy()).unwrap_or_else(|_| {
            HeaderValue::from_static("default-src 'self'; img-src 'self'; base-uri 'none'")
        }),
    );
    headers.insert(
        "X-Content-Type-Options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("X-Frame-Options", HeaderValue::from_static("DENY"));
    headers.insert("Referrer-Policy", HeaderValue::from_static("no-referrer"));
    headers.insert("Cache-Control", HeaderValue::from_static("no-store"));
    headers.insert(
        "Strict-Transport-Security",
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
}

fn with_security_headers(mut response: Response) -> Response {
    security_headers(&mut response);
    response
}

fn plain_404() -> Response {
    let mut response = Response::new(Body::from("Not Found\n"));
    *response.status_mut() = StatusCode::NOT_FOUND;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}

fn html_response(status: StatusCode, html: String) -> Response {
    let mut response = Response::new(Body::from(html));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
}

fn json_response(status: StatusCode, value: &serde_json::Value) -> Response {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    let mut response = Response::new(Body::from(text));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

fn json_error(status: StatusCode, code: &str, message: &str) -> Response {
    json_response(
        status,
        &serde_json::json!({ "error": code, "message": message }),
    )
}

fn unavailable_page() -> Response {
    html_response(StatusCode::NOT_FOUND, render_unavailable_page())
}

fn too_many_requests() -> Response {
    let mut response = Response::new(Body::from("Too Many Requests\n"));
    *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}

fn redirect_with_cookie(location: &str, cookie: Option<&str>) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    if let Some(cookie) = cookie {
        if let Ok(value) = HeaderValue::from_str(cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    response
}

fn session_token_from_headers(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let mut pair = part.trim().splitn(2, '=');
            let name = pair.next().unwrap_or("").trim();
            let value = pair.next().unwrap_or("").trim();
            if name == SESSION_COOKIE_NAME && !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn valid_session(store: &Store, headers: &HeaderMap, link: &ShareLink, now: i64) -> bool {
    let Some(token) = session_token_from_headers(headers) else {
        return false;
    };
    let token_hash = hash_session_token(&token);
    matches!(
        store.link_session(&token_hash),
        Ok(Some(session)) if session.link_id == link.id && session.expires_at > now
    )
}

fn parse_password_form(body: &[u8]) -> String {
    let Ok(text) = std::str::from_utf8(body) else {
        return String::new();
    };
    for pair in text.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let decoded_key = percent_decode_str(key).decode_utf8().ok();
        if decoded_key.as_deref() == Some("password") {
            let replaced = value.replace('+', " ");
            return percent_decode_str(&replaced)
                .decode_utf8()
                .map(|decoded| decoded.into_owned())
                .unwrap_or_default();
        }
    }
    String::new()
}

fn request_is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("https")
        })
        .unwrap_or(false)
}

fn session_cookie_header(value: &str, link_token: &str, secure: bool) -> String {
    let mut cookie = format!(
        "{SESSION_COOKIE_NAME}={value}; Path=/s/{link_token}; Max-Age={PASSWORD_SESSION_TTL_SECS}; HttpOnly; SameSite=Lax"
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn password_lockout_message(remaining_secs: i64) -> String {
    let minutes = ((remaining_secs + 59) / 60).max(1);
    format!(
        "Too many incorrect attempts. Try again in {minutes} minute{}.",
        if minutes == 1 { "" } else { "s" }
    )
}

enum RequestBody {
    None,
    Buffered(Vec<u8>),
    Stream(Request),
}

async fn link_dispatch(State(state): State<Arc<LinkServerInner>>, request: Request) -> Response {
    let method = request.method().clone();
    let raw_path = request.uri().path().to_string();
    let headers = request.headers().clone();
    let now = state.clock.now_epoch_secs();
    let public_link_route = raw_path == "/s" || raw_path.starts_with("/s/");
    if public_link_route {
        let ip = recipient_ip(&headers);
        let allowed = {
            let mut auth = state.auth.lock().unwrap_or_else(|err| err.into_inner());
            auth.allow_request(&ip, now)
        };
        if !allowed {
            return with_security_headers(too_many_requests());
        }
    }
    let is_upload_route = matches!(parse_link_route(&raw_path), Some(LinkRoute::Upload { .. }));
    let response = if method == Method::GET {
        handle_link_request(&state, &raw_path, &method, &headers, RequestBody::None, now).await
    } else if method == Method::POST && public_link_route && is_upload_route {
        handle_link_request(
            &state,
            &raw_path,
            &method,
            &headers,
            RequestBody::Stream(request),
            now,
        )
        .await
    } else if method == Method::POST && public_link_route {
        match to_bytes(request.into_body(), 16 * 1024).await {
            Ok(body) => {
                handle_link_request(
                    &state,
                    &raw_path,
                    &method,
                    &headers,
                    RequestBody::Buffered(body.to_vec()),
                    now,
                )
                .await
            }
            Err(_) => plain_404(),
        }
    } else {
        plain_404()
    };
    with_security_headers(response)
}

#[derive(Debug)]
enum LinkRoute {
    Page { token: String },
    Zip { token: String },
    File { token: String, path: Vec<String> },
    Upload { token: String },
}

fn decode_segment(segment: &str) -> Option<String> {
    let decoded = percent_decode_str(segment).decode_utf8().ok()?.into_owned();
    if decoded.is_empty()
        || decoded == "."
        || decoded == ".."
        || decoded.contains('/')
        || decoded.contains('\\')
        || decoded.contains('\0')
    {
        return None;
    }
    Some(decoded)
}

fn parse_link_route(raw_path: &str) -> Option<LinkRoute> {
    let segments: Vec<&str> = raw_path.strip_prefix('/')?.split('/').collect();
    if segments.first().copied() != Some("s") {
        return None;
    }
    let token_raw = *segments.get(1)?;
    if token_raw.is_empty() {
        return None;
    }
    let token = percent_decode_str(token_raw)
        .decode_utf8()
        .ok()?
        .into_owned();
    if token.is_empty() || token.contains('/') || token.contains('\0') {
        return None;
    }
    match segments.len() {
        2 => Some(LinkRoute::Page { token }),
        3 if segments[2] == "zip" => Some(LinkRoute::Zip { token }),
        3 if segments[2] == "u" => Some(LinkRoute::Upload { token }),
        4.. if segments[2] == "f" => {
            let mut path = Vec::new();
            for raw in &segments[3..] {
                path.push(decode_segment(raw)?);
            }
            if path.is_empty() {
                return None;
            }
            Some(LinkRoute::File { token, path })
        }
        _ => None,
    }
}

async fn handle_link_request(
    state: &LinkServerInner,
    raw_path: &str,
    method: &Method,
    headers: &HeaderMap,
    body: RequestBody,
    now: i64,
) -> Response {
    let Some(route) = parse_link_route(raw_path) else {
        return plain_404();
    };
    let token = match &route {
        LinkRoute::Page { token }
        | LinkRoute::Zip { token }
        | LinkRoute::File { token, .. }
        | LinkRoute::Upload { token } => token.clone(),
    };
    let link = {
        let store = match state.store.lock() {
            Ok(store) => store,
            Err(_) => return plain_404(),
        };
        match store.find_share_link_by_token_constant_time(&token) {
            Ok(Some(link)) => link,
            Ok(None) => return unavailable_page(),
            Err(_) => return plain_404(),
        }
    };
    if (link.kind != KIND_DOWNLOAD && link.kind != KIND_DROP)
        || link_status(&link, now) != LinkStatus::Active
    {
        return unavailable_page();
    }
    let is_upload = matches!(&route, LinkRoute::Upload { .. });
    match &route {
        LinkRoute::Page { .. } => {}
        LinkRoute::File { .. } | LinkRoute::Zip { .. } => {
            if link.kind != KIND_DOWNLOAD {
                return plain_404();
            }
        }
        LinkRoute::Upload { .. } => {
            if link.kind != KIND_DROP || *method != Method::POST {
                return plain_404();
            }
        }
    }

    let ip = recipient_ip(headers);
    if let Some(password_hash) = link.password_hash.as_deref() {
        let has_session = {
            let store = match state.store.lock() {
                Ok(store) => store,
                Err(_) => return plain_404(),
            };
            valid_session(&store, headers, &link, now)
        };
        if has_session {
            if *method == Method::POST && !is_upload {
                return redirect_with_cookie(raw_path, None);
            }
        } else if is_upload {
            return json_error(
                StatusCode::UNAUTHORIZED,
                "password_required",
                "Enter the password before uploading.",
            );
        } else {
            let locked = {
                let mut auth = state.auth.lock().unwrap_or_else(|err| err.into_inner());
                auth.lockout_remaining(&link.id, &ip, now)
            };
            if let Some(remaining) = locked {
                return html_response(
                    StatusCode::OK,
                    render_password_prompt_page(
                        raw_path,
                        Some(&password_lockout_message(remaining)),
                    ),
                );
            }
            if *method == Method::POST {
                let body_bytes = match &body {
                    RequestBody::Buffered(bytes) => bytes.as_slice(),
                    _ => &[],
                };
                let password = parse_password_form(body_bytes);
                if verify_link_password(&password, password_hash) {
                    {
                        let mut auth = state.auth.lock().unwrap_or_else(|err| err.into_inner());
                        auth.reset_password_failures(&link.id, &ip);
                    }
                    let Ok(session_token) = generate_session_token() else {
                        return plain_404();
                    };
                    let token_hash = hash_session_token(&session_token);
                    let expires_at = now + PASSWORD_SESSION_TTL_SECS;
                    {
                        let store = match state.store.lock() {
                            Ok(store) => store,
                            Err(_) => return plain_404(),
                        };
                        if store
                            .insert_link_session(&token_hash, &link.id, now, expires_at)
                            .is_err()
                        {
                            return plain_404();
                        }
                    }
                    let cookie = session_cookie_header(
                        &session_token,
                        &link.token,
                        request_is_https(headers),
                    );
                    return redirect_with_cookie(raw_path, Some(&cookie));
                }
                let locked = {
                    let mut auth = state.auth.lock().unwrap_or_else(|err| err.into_inner());
                    auth.record_password_failure(&link.id, &ip, now)
                };
                let message = match locked {
                    Some(remaining) => password_lockout_message(remaining),
                    None => "Incorrect password. Try again.".to_string(),
                };
                return html_response(
                    StatusCode::OK,
                    render_password_prompt_page(raw_path, Some(&message)),
                );
            }
            return html_response(StatusCode::OK, render_password_prompt_page(raw_path, None));
        }
    } else if *method == Method::POST && !is_upload {
        return redirect_with_cookie(raw_path, None);
    }

    if is_upload {
        let RequestBody::Stream(request) = body else {
            return plain_404();
        };
        return handle_upload(state, request, &link, &ip).await;
    }

    let folder = {
        let store = match state.store.lock() {
            Ok(store) => store,
            Err(_) => return plain_404(),
        };
        match store.shared_folders() {
            Ok(folders) => folders
                .into_iter()
                .find(|folder| folder.share_name == link.shared_folder_id),
            Err(_) => None,
        }
    };
    let Some(folder) = folder else {
        return unavailable_page();
    };
    let Ok(root) = fs::canonicalize(&folder.path) else {
        return unavailable_page();
    };
    let Some(target_segments) = target_segments_from_link(&link.target) else {
        return plain_404();
    };
    let target_path = match resolve_existing_under(&root, &target_segments) {
        Ok(path) => path,
        Err(ConfinedError::NotFound) | Err(ConfinedError::Outside) => {
            return unavailable_page();
        }
        Err(ConfinedError::Io(_)) => return plain_404(),
    };

    match route {
        LinkRoute::Page { .. } if link.kind == KIND_DROP => {
            if !fs::metadata(&target_path)
                .map(|metadata| metadata.is_dir())
                .unwrap_or(false)
            {
                return unavailable_page();
            }
            let folder_name = target_segments
                .last()
                .cloned()
                .unwrap_or_else(|| link.target.clone());
            html_response(
                StatusCode::OK,
                render_drop_upload_page(&folder_name, &link.token),
            )
        }
        LinkRoute::Page { .. } => match link.target_kind.as_str() {
            TARGET_KIND_FILE => {
                let metadata = match fs::metadata(&target_path) {
                    Ok(metadata) if metadata.is_file() => metadata,
                    _ => return unavailable_page(),
                };
                let display_name = target_segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| link.target.clone());
                let href = format!(
                    "/s/{}/f/{}",
                    link.token,
                    target_segments
                        .iter()
                        .map(|segment| encode_segment(segment))
                        .collect::<Vec<_>>()
                        .join("/")
                );
                html_response(
                    StatusCode::OK,
                    render_file_page(&display_name, metadata.len(), &href),
                )
            }
            TARGET_KIND_FOLDER => {
                if !fs::metadata(&target_path)
                    .map(|metadata| metadata.is_dir())
                    .unwrap_or(false)
                {
                    return unavailable_page();
                }
                let files = match list_visible_files(&target_path) {
                    Ok(files) => files,
                    Err(_) => return plain_404(),
                };
                let display_name = target_segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| link.target.clone());
                let rows: Vec<(String, u64, String)> = files
                    .into_iter()
                    .map(|(name, size)| {
                        let href = format!("/s/{}/f/{}", link.token, encode_segment(&name));
                        (name, size, href)
                    })
                    .collect();
                html_response(
                    StatusCode::OK,
                    render_folder_page(&display_name, &rows, &link.token),
                )
            }
            _ => plain_404(),
        },
        LinkRoute::File { path, .. } => {
            let file_path = match link.target_kind.as_str() {
                TARGET_KIND_FILE => {
                    if path != target_segments {
                        return plain_404();
                    }
                    target_path.clone()
                }
                TARGET_KIND_FOLDER => {
                    let resolved = match resolve_existing_under(&target_path, &path) {
                        Ok(path) => path,
                        Err(ConfinedError::NotFound) | Err(ConfinedError::Outside) => {
                            return plain_404();
                        }
                        Err(ConfinedError::Io(_)) => return plain_404(),
                    };
                    if !fs::metadata(&resolved)
                        .map(|metadata| metadata.is_file())
                        .unwrap_or(false)
                    {
                        return plain_404();
                    }
                    resolved
                }
                _ => return plain_404(),
            };
            serve_file(
                state,
                &link,
                &file_path,
                path.last().map(String::as_str).unwrap_or("download"),
                &ip,
            )
        }
        LinkRoute::Zip { .. } => {
            if link.target_kind != TARGET_KIND_FOLDER {
                return plain_404();
            }
            let entries = match collect_zip_files(&target_path) {
                Ok(entries) => entries,
                Err(_) => return plain_404(),
            };
            let display_name = target_segments
                .last()
                .cloned()
                .unwrap_or_else(|| "download".to_string());
            serve_zip(state, &link, &display_name, entries, &ip)
        }
        LinkRoute::Upload { .. } => plain_404(),
    }
}

// ---- Drop Link uploads -------------------------------------------------------------------------

const MAX_UPLOADS_PER_LINK: usize = 4;
pub const UPLOAD_PART_PREFIX: &str = ".tailcloud-upload-";
pub const UPLOAD_PART_SUFFIX: &str = ".part";
const MAX_UPLOAD_FILENAME_BYTES: usize = 255;

#[derive(Debug)]
enum UploadError {
    InvalidName(&'static str),
    DiskFull,
    DiskUnavailable,
    TooManyUploads,
    Interrupted,
    Io(io::Error),
}

impl From<io::Error> for UploadError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

fn upload_error_response(err: UploadError) -> Response {
    match err {
        UploadError::InvalidName(message) => {
            json_error(StatusCode::BAD_REQUEST, "invalid_filename", message)
        }
        UploadError::DiskFull => json_error(
            StatusCode::INSUFFICIENT_STORAGE,
            "disk_full",
            "Not enough free disk space on the Host.",
        ),
        UploadError::DiskUnavailable => json_error(
            StatusCode::INSUFFICIENT_STORAGE,
            "disk_unavailable",
            "Couldn't check free disk space on the Host.",
        ),
        UploadError::TooManyUploads => json_error(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_uploads",
            "At most 4 uploads can run at once for this link. Try again.",
        ),
        UploadError::Interrupted => json_error(
            StatusCode::BAD_REQUEST,
            "upload_interrupted",
            "The upload was interrupted. Try again.",
        ),
        UploadError::Io(err) => {
            let _ = err.kind();
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "upload_failed",
                "Couldn't save that file. Try again.",
            )
        }
    }
}

pub fn is_upload_part_filename(name: &str) -> bool {
    name.starts_with(UPLOAD_PART_PREFIX)
        && name.ends_with(UPLOAD_PART_SUFFIX)
        && name.len() > UPLOAD_PART_PREFIX.len() + UPLOAD_PART_SUFFIX.len()
}

fn sanitize_upload_filename(raw: &str) -> Result<String, UploadError> {
    if raw.is_empty()
        || raw.trim().is_empty()
        || raw == "."
        || raw == ".."
        || raw.len() > MAX_UPLOAD_FILENAME_BYTES
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.chars().any(|ch| ch.is_control())
    {
        return Err(UploadError::InvalidName(
            "That file name isn't allowed. Remove path separators and control characters.",
        ));
    }
    Ok(raw.to_string())
}

fn collision_name(name: &str, index: u32) -> String {
    let path = Path::new(name);
    match (
        path.file_stem().and_then(|stem| stem.to_str()),
        path.extension().and_then(|ext| ext.to_str()),
    ) {
        (Some(stem), Some(extension)) if !extension.is_empty() => {
            format!("{stem} ({index}).{extension}")
        }
        _ => format!("{name} ({index})"),
    }
}

struct UploadPermit {
    uploads: Arc<Mutex<HashMap<String, usize>>>,
    link_id: String,
}

impl Drop for UploadPermit {
    fn drop(&mut self) {
        let mut uploads = self.uploads.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(count) = uploads.get_mut(&self.link_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                uploads.remove(&self.link_id);
            }
        }
    }
}

fn acquire_upload_permit(
    state: &LinkServerInner,
    link_id: &str,
) -> Result<UploadPermit, UploadError> {
    let mut uploads = state.uploads.lock().unwrap_or_else(|err| err.into_inner());
    let count = uploads.entry(link_id.to_string()).or_insert(0);
    if *count >= MAX_UPLOADS_PER_LINK {
        return Err(UploadError::TooManyUploads);
    }
    *count += 1;
    Ok(UploadPermit {
        uploads: state.uploads.clone(),
        link_id: link_id.to_string(),
    })
}

struct PartFileGuard {
    temp_path: PathBuf,
    file: Option<File>,
    size: u64,
    committed: bool,
}

impl PartFileGuard {
    fn create(target_dir: &Path) -> Result<Self, UploadError> {
        for _ in 0..8 {
            let mut random = [0u8; 12];
            getrandom::fill(&mut random)
                .map_err(|err| UploadError::Io(io::Error::other(err.to_string())))?;
            let suffix = base64url_no_pad(&random);
            let name = format!("{UPLOAD_PART_PREFIX}{suffix}{UPLOAD_PART_SUFFIX}");
            let temp_path = target_dir.join(name);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
            {
                Ok(file) => {
                    return Ok(Self {
                        temp_path,
                        file: Some(file),
                        size: 0,
                        committed: false,
                    })
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(UploadError::Io(err)),
            }
        }
        Err(UploadError::Io(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate a temporary upload file",
        )))
    }

    fn size(&self) -> u64 {
        self.size
    }

    fn write_chunk(&mut self, chunk: &[u8]) -> Result<(), UploadError> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| UploadError::Io(io::Error::other("upload file closed")))?;
        file.write_all(chunk)?;
        self.size = self.size.saturating_add(chunk.len() as u64);
        Ok(())
    }

    fn finalize(
        mut self,
        target_dir: &Path,
        requested_name: &str,
    ) -> Result<(String, u64), UploadError> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
        }
        let mut index = 0u32;
        loop {
            let candidate = if index == 0 {
                requested_name.to_string()
            } else {
                collision_name(requested_name, index)
            };
            let final_path = target_dir.join(&candidate);
            match fs::hard_link(&self.temp_path, &final_path) {
                Ok(()) => {
                    let _ = fs::remove_file(&self.temp_path);
                    self.committed = true;
                    return Ok((candidate, self.size));
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    index = index.saturating_add(1);
                    if index > 10_000 {
                        return Err(UploadError::Io(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "too many files with the same name",
                        )));
                    }
                }
                Err(err) => return Err(UploadError::Io(err)),
            }
        }
    }
}

impl Drop for PartFileGuard {
    fn drop(&mut self) {
        self.file.take();
        if !self.committed {
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

fn remove_parts_in_dir(dir: &Path) -> usize {
    let mut removed = 0;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            removed += remove_parts_in_dir(&entry.path());
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_upload_part_filename(&name) && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Removes orphaned TailCloud upload `.part` files from every Shared Folder.
/// Only files matching `.tailcloud-upload-*.part` are touched; user files
/// (including other `.part` files) are left alone.
pub fn cleanup_orphaned_upload_parts(store: &Store) -> usize {
    let Ok(folders) = store.shared_folders() else {
        return 0;
    };
    folders
        .iter()
        .map(|folder| remove_parts_in_dir(Path::new(&folder.path)))
        .sum()
}

/// Logs one download/upload transfer when it completes or aborts. Drop
/// records `completed = false` for an interrupted transfer, so a client
/// disconnect always leaves an accurate log entry.
struct TransferLog {
    store: Arc<Mutex<Store>>,
    notifier: Arc<dyn LinkNotifier>,
    clock: Arc<dyn Clock>,
    link_id: String,
    event: &'static str,
    name: String,
    size_bytes: Option<u64>,
    recipient_ip: String,
    finished: bool,
}

impl TransferLog {
    fn new(
        state: &LinkServerInner,
        link_id: &str,
        event: &'static str,
        name: &str,
        size_bytes: Option<u64>,
        recipient_ip: &str,
    ) -> Self {
        Self {
            store: state.store.clone(),
            notifier: state.notifier.clone(),
            clock: state.clock.clone(),
            link_id: link_id.to_string(),
            event,
            name: name.to_string(),
            size_bytes,
            recipient_ip: recipient_ip.to_string(),
            finished: false,
        }
    }

    fn record(&mut self, completed: bool, size_bytes: Option<u64>, alert: Option<(&str, String)>) {
        if let Some(size) = size_bytes {
            self.size_bytes = Some(size);
        }
        let timestamp = self.clock.now_epoch_secs();
        if let Ok(store) = self.store.lock() {
            let event = link_event(
                &self.link_id,
                timestamp,
                self.event,
                Some(self.name.clone()),
                self.size_bytes,
                Some(completed),
                Some(self.recipient_ip.clone()),
            );
            let _ = store.insert_link_event(&event);
            if completed {
                if let Some((title, body)) = alert {
                    notify_if_alerts_enabled(&store, self.notifier.as_ref(), title, &body);
                }
            }
        }
        self.finished = true;
    }

    fn complete(mut self, size_bytes: Option<u64>, alert: Option<(&str, String)>) {
        self.record(true, size_bytes, alert);
    }

    fn fail(mut self, size_bytes: Option<u64>) {
        self.record(false, size_bytes, None);
    }
}

impl Drop for TransferLog {
    fn drop(&mut self) {
        if !self.finished {
            self.record(false, None, None);
        }
    }
}

async fn handle_upload(
    state: &LinkServerInner,
    request: Request,
    link: &ShareLink,
    recipient_ip: &str,
) -> Response {
    let target_dir = {
        let store = match state.store.lock() {
            Ok(store) => store,
            Err(_) => {
                return json_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "upload_failed",
                    "Couldn't save that file. Try again.",
                );
            }
        };
        let Some(folder) = store.shared_folders().ok().and_then(|folders| {
            folders
                .into_iter()
                .find(|f| f.share_name == link.shared_folder_id)
        }) else {
            return json_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "This Drop Link is no longer available.",
            );
        };
        let Ok(root) = fs::canonicalize(&folder.path) else {
            return json_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "This Drop Link is no longer available.",
            );
        };
        let Some(segments) = target_segments_from_link(&link.target) else {
            return json_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "This Drop Link is no longer available.",
            );
        };
        let Ok(target) = resolve_existing_under(&root, &segments) else {
            return json_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "This Drop Link is no longer available.",
            );
        };
        if !fs::metadata(&target)
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false)
        {
            return json_error(
                StatusCode::NOT_FOUND,
                "not_found",
                "This Drop Link is no longer available.",
            );
        }
        target
    };

    let mut multipart = match Multipart::from_request(request, &()).await {
        Ok(multipart) => multipart,
        Err(_) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Send files as multipart form data.",
            );
        }
    };

    let mut uploaded: Vec<serde_json::Value> = Vec::new();
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    "upload_interrupted",
                    "The upload was interrupted. Try again.",
                );
            }
        };
        let mut field = field;
        let Some(file_name) = field.file_name().map(str::to_string) else {
            while let Ok(Some(_)) = field.chunk().await {}
            continue;
        };
        if file_name.is_empty() {
            while let Ok(Some(_)) = field.chunk().await {}
            continue;
        }
        let clean_name = match sanitize_upload_filename(&file_name) {
            Ok(name) => name,
            Err(err) => return upload_error_response(err),
        };
        let log = TransferLog::new(
            state,
            &link.id,
            LINK_EVENT_UPLOAD,
            &clean_name,
            Some(0),
            recipient_ip,
        );
        let _permit = match acquire_upload_permit(state, &link.id) {
            Ok(permit) => permit,
            Err(err) => {
                log.fail(Some(0));
                return upload_error_response(err);
            }
        };
        let space = match state.disk_space.read(&target_dir) {
            Ok(space) => space,
            Err(_) => {
                log.fail(Some(0));
                return upload_error_response(UploadError::DiskUnavailable);
            }
        };
        let floor = required_free_floor(space);
        if space.available_bytes < floor {
            log.fail(Some(0));
            return upload_error_response(UploadError::DiskFull);
        }
        let mut guard = match PartFileGuard::create(&target_dir) {
            Ok(guard) => guard,
            Err(err) => {
                log.fail(Some(0));
                return upload_error_response(err);
            }
        };
        loop {
            let chunk = match field.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(_) => {
                    let size = guard.size();
                    log.fail(Some(size));
                    return upload_error_response(UploadError::Interrupted);
                }
            };
            let projected = space
                .available_bytes
                .saturating_sub(guard.size().saturating_add(chunk.len() as u64));
            if projected < floor {
                let size = guard.size();
                log.fail(Some(size));
                return upload_error_response(UploadError::DiskFull);
            }
            if let Err(err) = guard.write_chunk(&chunk) {
                let size = guard.size();
                log.fail(Some(size));
                return upload_error_response(err);
            }
        }
        let written = guard.size();
        let (stored_as, size) = match guard.finalize(&target_dir, &clean_name) {
            Ok(result) => result,
            Err(err) => {
                log.fail(Some(written));
                return upload_error_response(err);
            }
        };
        log.complete(
            Some(size),
            Some((
                "File uploaded",
                format!("{} was uploaded to a Drop Link.", clean_name),
            )),
        );
        uploaded.push(serde_json::json!({
            "name": clean_name,
            "storedAs": stored_as,
            "size": size,
        }));
    }

    if uploaded.is_empty() {
        return json_error(
            StatusCode::BAD_REQUEST,
            "no_files",
            "Choose at least one file to upload.",
        );
    }
    json_response(StatusCode::OK, &serde_json::json!({ "files": uploaded }))
}

fn serve_file(
    state: &LinkServerInner,
    link: &ShareLink,
    path: &Path,
    download_name: &str,
    recipient_ip: &str,
) -> Response {
    let metadata = match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        _ => return plain_404(),
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return plain_404(),
    };
    let log = TransferLog::new(
        state,
        &link.id,
        LINK_EVENT_DOWNLOAD,
        download_name,
        Some(metadata.len()),
        recipient_ip,
    );
    let stream = FileBodyStream {
        file,
        remaining: metadata.len(),
        log: Some(log),
    };
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&metadata.len().to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(download_name))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    response
}

fn serve_zip(
    state: &LinkServerInner,
    link: &ShareLink,
    folder_name: &str,
    entries: Vec<ZipSource>,
    recipient_ip: &str,
) -> Response {
    let total_size: u64 = entries.iter().map(|entry| entry.size).sum();
    let log = TransferLog::new(
        state,
        &link.id,
        LINK_EVENT_DOWNLOAD,
        folder_name,
        Some(total_size),
        recipient_ip,
    );
    let zip_entries: Vec<ZipEntry> = entries
        .into_iter()
        .map(|source| ZipEntry {
            name: source.archive_name.into_bytes(),
            path: source.path,
            size: source.size,
            offset: 0,
            crc: 0,
        })
        .collect();
    let stream = ZipBodyStream {
        entries: zip_entries,
        index: 0,
        state: ZipState::Header,
        current_file: None,
        current_crc: 0,
        current_size: 0,
        offset: 0,
        alert_name: folder_name.to_string(),
        log: Some(log),
    };
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    let filename = format!("{folder_name}.zip");
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(&filename))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    response
}

fn content_disposition(name: &str) -> String {
    let mut safe = String::new();
    for ch in name.chars() {
        match ch {
            '"' | '\\' => safe.push('_'),
            c if c.is_control() => safe.push('_'),
            c => safe.push(c),
        }
    }
    format!("attachment; filename=\"{safe}\"")
}

fn list_visible_files(root: &Path) -> io::Result<Vec<(String, u64)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            continue;
        }
        let metadata = entry.metadata()?;
        files.push((name, metadata.len()));
    }
    files.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    Ok(files)
}

struct ZipSource {
    archive_name: String,
    path: PathBuf,
    size: u64,
}

fn collect_zip_files(root: &Path) -> io::Result<Vec<ZipSource>> {
    fn walk(root: &Path, dir: &Path, prefix: &str, out: &mut Vec<ZipSource>) -> io::Result<()> {
        let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
                continue;
            }
            let archive_name = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let path = entry.path();
            if file_type.is_dir() {
                walk(root, &path, &archive_name, out)?;
            } else if file_type.is_file() {
                let canonical = fs::canonicalize(&path)?;
                if !canonical.starts_with(root) {
                    continue;
                }
                let metadata = entry.metadata()?;
                if metadata.len() > u64::from(u32::MAX) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "file is too large for a streaming zip",
                    ));
                }
                out.push(ZipSource {
                    archive_name,
                    path: canonical,
                    size: metadata.len(),
                });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, "", &mut out)?;
    Ok(out)
}

struct FileBodyStream {
    file: File,
    remaining: u64,
    log: Option<TransferLog>,
}

impl FileBodyStream {
    fn fail_log(&mut self) {
        if let Some(log) = self.log.take() {
            log.fail(None);
        }
    }

    fn complete_log(&mut self) {
        if let Some(log) = self.log.take() {
            let body = format!("{} was downloaded.", log.name);
            log.complete(None, Some(("Share Link downloaded", body)));
        }
    }
}

impl Stream for FileBodyStream {
    type Item = Result<Bytes, io::Error>;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.remaining == 0 {
            this.complete_log();
            return Poll::Ready(None);
        }
        let want = this.remaining.min(64 * 1024) as usize;
        let mut buffer = vec![0u8; want];
        match this.file.read(&mut buffer) {
            Ok(0) => {
                this.fail_log();
                Poll::Ready(Some(Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "file shrank while streaming",
                ))))
            }
            Ok(read) => {
                buffer.truncate(read);
                this.remaining = this.remaining.saturating_sub(read as u64);
                if this.remaining == 0 {
                    // With Content-Length set, hyper stops polling once the
                    // last byte is read, so complete here rather than waiting
                    // for a final None poll.
                    this.complete_log();
                }
                Poll::Ready(Some(Ok(Bytes::from(buffer))))
            }
            Err(err) => {
                this.fail_log();
                Poll::Ready(Some(Err(err)))
            }
        }
    }
}

struct ZipEntry {
    name: Vec<u8>,
    path: PathBuf,
    size: u64,
    offset: u64,
    crc: u32,
}

enum ZipState {
    Header,
    Data,
    Done,
    Failed,
}

struct ZipBodyStream {
    entries: Vec<ZipEntry>,
    index: usize,
    state: ZipState,
    current_file: Option<File>,
    current_crc: u32,
    current_size: u32,
    offset: u64,
    alert_name: String,
    log: Option<TransferLog>,
}

impl ZipBodyStream {
    fn fail(&mut self, err: io::Error) -> Poll<Option<Result<Bytes, io::Error>>> {
        self.state = ZipState::Failed;
        self.current_file = None;
        if let Some(log) = self.log.take() {
            log.fail(None);
        }
        Poll::Ready(Some(Err(err)))
    }
}

fn push_u16(buffer: &mut Vec<u8>, value: u16) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn zip_local_header(name: &[u8]) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(30 + name.len());
    push_u32(&mut buffer, 0x0403_4b50);
    push_u16(&mut buffer, 20);
    push_u16(&mut buffer, 0x0808); // data descriptor + UTF-8 names
    push_u16(&mut buffer, 0); // stored
    push_u16(&mut buffer, 0);
    push_u16(&mut buffer, 0x0021); // 1980-01-01
    push_u32(&mut buffer, 0);
    push_u32(&mut buffer, 0);
    push_u32(&mut buffer, 0);
    push_u16(&mut buffer, name.len() as u16);
    push_u16(&mut buffer, 0);
    buffer.extend_from_slice(name);
    buffer
}

fn zip_data_descriptor(crc: u32, size: u32) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(16);
    push_u32(&mut buffer, 0x0807_4b50);
    push_u32(&mut buffer, crc);
    push_u32(&mut buffer, size);
    push_u32(&mut buffer, size);
    buffer
}

fn zip_central_directory(entries: &[ZipEntry], offset: u64) -> io::Result<Vec<u8>> {
    if entries.len() > usize::from(u16::MAX) || offset > u64::from(u32::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zip exceeds classic zip limits",
        ));
    }
    let mut buffer = Vec::new();
    for entry in entries {
        if entry.size > u64::from(u32::MAX) || entry.offset > u64::from(u32::MAX) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "zip entry exceeds classic zip limits",
            ));
        }
        push_u32(&mut buffer, 0x0201_4b50);
        push_u16(&mut buffer, 20);
        push_u16(&mut buffer, 20);
        push_u16(&mut buffer, 0x0808);
        push_u16(&mut buffer, 0);
        push_u16(&mut buffer, 0);
        push_u16(&mut buffer, 0x0021);
        push_u32(&mut buffer, entry.crc);
        push_u32(&mut buffer, entry.size as u32);
        push_u32(&mut buffer, entry.size as u32);
        push_u16(&mut buffer, entry.name.len() as u16);
        push_u16(&mut buffer, 0);
        push_u16(&mut buffer, 0);
        push_u16(&mut buffer, 0);
        push_u16(&mut buffer, 0);
        push_u32(&mut buffer, 0);
        push_u32(&mut buffer, entry.offset as u32);
        buffer.extend_from_slice(&entry.name);
    }
    let cd_offset = offset;
    let cd_size = buffer.len() as u64;
    if cd_size > u64::from(u32::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zip central directory exceeds classic zip limits",
        ));
    }
    push_u32(&mut buffer, 0x0605_4b50);
    push_u16(&mut buffer, 0);
    push_u16(&mut buffer, 0);
    push_u16(&mut buffer, entries.len() as u16);
    push_u16(&mut buffer, entries.len() as u16);
    push_u32(&mut buffer, cd_size as u32);
    push_u32(&mut buffer, cd_offset as u32);
    push_u16(&mut buffer, 0);
    Ok(buffer)
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

impl Stream for ZipBodyStream {
    type Item = Result<Bytes, io::Error>;

    fn poll_next(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match this.state {
            ZipState::Header => {
                if this.index >= this.entries.len() {
                    let entries = std::mem::take(&mut this.entries);
                    let cd = match zip_central_directory(&entries, this.offset) {
                        Ok(cd) => cd,
                        Err(err) => return this.fail(err),
                    };
                    this.state = ZipState::Done;
                    if cd.is_empty() {
                        if let Some(log) = this.log.take() {
                            let body = format!("{} was downloaded as a .zip.", this.alert_name);
                            log.complete(None, Some(("Share Link downloaded", body)));
                        }
                        return Poll::Ready(None);
                    }
                    return Poll::Ready(Some(Ok(Bytes::from(cd))));
                }
                let entry = &mut this.entries[this.index];
                entry.offset = this.offset;
                let header = zip_local_header(&entry.name);
                this.offset += header.len() as u64;
                let open = File::open(&entry.path);
                match open {
                    Ok(file) => {
                        this.current_file = Some(file);
                        this.current_crc = 0;
                        this.current_size = 0;
                        this.state = ZipState::Data;
                        Poll::Ready(Some(Ok(Bytes::from(header))))
                    }
                    Err(err) => this.fail(err),
                }
            }
            ZipState::Data => {
                let Some(file) = this.current_file.as_mut() else {
                    return this.fail(io::Error::other("missing zip file"));
                };
                let mut buffer = [0u8; 64 * 1024];
                let read = file.read(&mut buffer);
                match read {
                    Ok(0) => {
                        let crc = this.current_crc;
                        let size = this.current_size;
                        this.entries[this.index].crc = crc;
                        this.entries[this.index].size = u64::from(size);
                        let descriptor = zip_data_descriptor(crc, size);
                        this.offset += descriptor.len() as u64;
                        this.current_file = None;
                        this.index += 1;
                        this.state = ZipState::Header;
                        Poll::Ready(Some(Ok(Bytes::from(descriptor))))
                    }
                    Ok(read) => {
                        let chunk = &buffer[..read];
                        if this.current_size.checked_add(read as u32).is_none() {
                            return this.fail(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "file grew beyond zip limits",
                            ));
                        }
                        this.current_crc = crc32_update(this.current_crc, chunk);
                        this.current_size += read as u32;
                        this.offset += read as u64;
                        Poll::Ready(Some(Ok(Bytes::from(chunk.to_vec()))))
                    }
                    Err(err) => this.fail(err),
                }
            }
            ZipState::Done => {
                if let Some(log) = this.log.take() {
                    let body = format!("{} was downloaded as a .zip.", this.alert_name);
                    log.complete(None, Some(("Share Link downloaded", body)));
                }
                Poll::Ready(None)
            }
            ZipState::Failed => Poll::Ready(None),
        }
    }
}

// ---- Recipient HTML ----------------------------------------------------------------------------

const SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn encode_segment(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT_ENCODE_SET).to_string()
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

const WEB_CSS: &str = r#"
*{box-sizing:border-box}
html,body{margin:0;padding:0}
body{background:#F4F1EA;color:#16211F;font-family:system-ui,-apple-system,sans-serif;font-size:15px;-webkit-font-smoothing:antialiased}
.web-page{padding:40px 24px;min-height:100vh}
.web-inner{max-width:560px;margin:0 auto}
.web-brand{padding-bottom:18px;border-bottom:2px solid #16211F;margin-bottom:36px;display:flex;align-items:center;gap:9px;font-weight:700;font-size:16px;letter-spacing:-.02em}
.web-brand i{width:12px;height:12px;background:#D9532F;display:block}
.web-inner h1{font-size:24px;font-weight:600;letter-spacing:-.02em;margin:0 0 8px;line-height:1.25;overflow-wrap:anywhere}
.web-sub{font-size:13px;color:#5C6763;margin-bottom:26px;font-family:ui-monospace,monospace}
.web-btn{display:inline-flex;align-items:center;justify-content:center;height:38px;padding:0 18px;border-radius:4px;background:#D9532F;color:#FFF9F4;font-size:14px;font-weight:600;border:none;cursor:pointer;text-decoration:none}
.web-btn:hover{background:#C24625}
.web-list{border:1px solid #D9D4C7;border-radius:8px;overflow:hidden;background:#FBF9F4;margin-bottom:24px}
.web-row{display:flex;align-items:center;gap:12px;padding:10px 14px;border-bottom:1px solid #D9D4C7;font-size:13px}
.web-row:last-child{border-bottom:none}
.web-row .w-name{flex:1;font-weight:500;word-break:break-all}
.web-row .w-size{font-family:ui-monospace,monospace;font-size:11px;color:#5C6763}
.web-row a{font-size:12px;font-weight:600;color:#16211F}
.web-foot{margin-top:34px;padding-top:16px;border-top:1px solid #D9D4C7;font-size:12px;color:#5C6763;line-height:1.6}
.web-alert{border:1px solid #D9D4C7;border-left:3px solid #B53A2B;background:#FBF9F4;border-radius:4px;padding:14px 16px;font-size:13px;color:#16211F;line-height:1.6;margin-bottom:18px}
.web-form{display:flex;flex-direction:column;gap:12px;max-width:340px;margin-top:8px}
.web-label{font-family:ui-monospace,monospace;font-size:11px;letter-spacing:.06em;text-transform:uppercase;color:#5C6763}
.web-input{height:38px;width:100%;padding:0 12px;border:1px solid #16211F;border-radius:4px;background:#FBF9F4;color:#16211F;font-family:system-ui,-apple-system,sans-serif;font-size:14px}
.web-form .web-btn{align-self:flex-start;font-family:system-ui,-apple-system,sans-serif;cursor:pointer}
.web-file{position:absolute;width:1px;height:1px;opacity:0;overflow:hidden}
[hidden]{display:none !important}
"#;

fn render_page(title: &str, inner: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>{WEB_CSS}</style>\n</head>\n<body>\n<div class=\"web-page\"><div class=\"web-inner\">\n<div class=\"web-brand\"><i></i>TailCloud</div>\n{inner}\n</div></div>\n</body>\n</html>\n",
        title = html_escape(title),
        inner = inner
    )
}

fn render_file_page(name: &str, size: u64, download_href: &str) -> String {
    let inner = format!(
        "<h1 id=\"page-title\">{name}</h1>\n<div class=\"web-sub\">{size} · Shared with you</div>\n<a class=\"web-btn\" href=\"{href}\">Download</a>\n<div class=\"web-foot\">This link works only while the Host is online. No account or Tailscale needed.</div>",
        name = html_escape(name),
        size = html_escape(&format_size(size)),
        href = html_escape(download_href),
    );
    render_page(&format!("{name} · TailCloud"), &inner)
}

fn render_folder_page(name: &str, rows: &[(String, u64, String)], token: &str) -> String {
    let count = rows.len();
    let count_label = if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    };
    let mut list = String::new();
    if !rows.is_empty() {
        list.push_str("<div class=\"web-list\">\n");
        for (file_name, size, href) in rows {
            list.push_str(&format!(
                "<div class=\"web-row\"><span class=\"w-name\">{name}</span><span class=\"w-size\">{size}</span><a href=\"{href}\">Download</a></div>\n",
                name = html_escape(file_name),
                size = html_escape(&format_size(*size)),
                href = html_escape(href),
            ));
        }
        list.push_str("</div>\n");
    }
    let inner = format!(
        "<h1 id=\"page-title\">{name}</h1>\n<div class=\"web-sub\">{count_label} · Shared with you</div>\n{list}<a class=\"web-btn\" href=\"/s/{token}/zip\">Download all (.zip)</a>\n<div class=\"web-foot\">Download all streams one .zip of this folder. This link works only while the Host is online.</div>",
        name = html_escape(name),
        count_label = html_escape(&count_label),
        list = list,
        token = html_escape(token),
    );
    render_page(&format!("{name} · TailCloud"), &inner)
}

fn render_password_prompt_page(action_path: &str, message: Option<&str>) -> String {
    let alert = message
        .map(|message| {
            format!(
                "<div class=\"web-alert\" role=\"alert\">{}</div>\n",
                html_escape(message)
            )
        })
        .unwrap_or_default();
    let inner = format!(
        "<h1 id=\"page-title\">Enter the password</h1>\n<div class=\"web-sub\">This link is protected.</div>\n{alert}<form class=\"web-form\" method=\"post\" action=\"{action}\">\n<label class=\"web-label\" for=\"password\">Password</label>\n<input class=\"web-input\" id=\"password\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required autofocus>\n<button class=\"web-btn\" type=\"submit\">Continue</button>\n</form>",
        alert = alert,
        action = html_escape(action_path),
    );
    render_page("TailCloud", &inner)
}

fn render_drop_upload_page(folder_name: &str, token: &str) -> String {
    let action = format!("/s/{}/u", html_escape(token));
    let inner = format!(
        "<h1 id=\"page-title\">Upload files to {folder}</h1>\n<div class=\"web-sub\">Choose files to send. You cannot see what is already in this folder.</div>\n<div class=\"web-alert\">Uploads are untrusted and are not antivirus-scanned in v1.</div>\n<form id=\"upload-form\" class=\"web-form\" method=\"post\" action=\"{action}\" enctype=\"multipart/form-data\">\n<input id=\"file-input\" class=\"web-file\" type=\"file\" name=\"files\" multiple>\n<label class=\"web-btn\" for=\"file-input\">Choose files</label>\n</form>\n<div id=\"upload-rows\" class=\"web-list\" hidden></div>\n<div id=\"upload-error\" class=\"web-alert\" role=\"alert\" hidden></div>\n<button type=\"button\" id=\"done-btn\" class=\"web-btn\" hidden>Done</button>\n<div class=\"web-foot\">Files keep their names; an existing name becomes name (1).ext. Uploads are refused if free disk would drop below 1 GB or 5%, and at most 4 uploads run at once.</div>\n<script>{UPLOAD_SCRIPT}</script>",
        folder = html_escape(folder_name),
        action = action,
    );
    render_page(
        &format!("Upload files to {folder_name} · TailCloud"),
        &inner,
    )
}

fn render_unavailable_page() -> String {
    let inner = "<h1 id=\"page-title\">This link is no longer available.</h1>\n<div class=\"web-foot\">No account, no sign-in, no further information.</div>";
    render_page("TailCloud", inner)
}
