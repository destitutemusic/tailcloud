//! HTTP services on port 47800: the desktop Host app service (`GET /hello`,
//! `whois`-gated Link Request routes) and the mobile presence listener
//! (`POST /hello`, unauthenticated).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::clock::{iso_from_epoch, Clock};
use crate::funnel::sync_funnel;
use crate::hello::{HelloPayload, HELLO_PATH};
use crate::links::{
    hash_link_password, notify_if_alerts_enabled, recipient_url, remembered_funnel_hostname,
    remembered_funnel_port, LinkNotifier, LINK_EVENT_CREATED,
};
use crate::store::{
    LinkEvent, LinkRequestPolicy, ShareLink, Store, StoredLinkRequest, KIND_DROP, TARGET_KIND_FILE,
    TARGET_KIND_FOLDER,
};
use crate::tailscale::{TailscaleAdapter, WhoisIdentity};

/// Fixed TailCloud app-service port (never auto-switched).
pub const HOST_SERVICE_PORT: u16 = 47800;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindError {
    PortInUse(SocketAddr),
    Other { addr: SocketAddr, message: String },
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse(addr) => write!(f, "address already in use: {addr}"),
            Self::Other { addr, message } => write!(f, "cannot bind {addr}: {message}"),
        }
    }
}

impl std::error::Error for BindError {}

/// An address the Host service could not bind while starting with at least
/// one other bound address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedAddress {
    pub addr: SocketAddr,
    pub error: String,
}

#[derive(Debug)]
pub(crate) struct BoundListeners {
    listeners: Vec<TcpListener>,
    addrs: Vec<SocketAddr>,
    skipped: Vec<SkippedAddress>,
}

impl BoundListeners {
    pub(crate) fn addresses(&self) -> &[SocketAddr] {
        &self.addrs
    }

    pub(crate) fn skipped(&self) -> &[SkippedAddress] {
        &self.skipped
    }
}

/// Binds each address independently. Non-`AddrInUse` failures skip the address
/// and keep the listeners that bound; if no address binds, the first bind
/// error is returned. `AddrInUse` always fails the whole bind so two Host
/// instances cannot serve different addresses on the same port.
pub(crate) fn bind_listeners(addrs: &[SocketAddr]) -> Result<BoundListeners, BindError> {
    let mut listeners = Vec::new();
    let mut bound = Vec::new();
    let mut skipped = Vec::new();
    let mut port_in_use: Option<SocketAddr> = None;
    for addr in addrs {
        match TcpListener::bind(addr) {
            Ok(listener) => {
                if let Err(err) = listener.set_nonblocking(true) {
                    skipped.push(SkippedAddress {
                        addr: *addr,
                        error: err.to_string(),
                    });
                    continue;
                }
                let local = listener.local_addr().unwrap_or(*addr);
                listeners.push(listener);
                bound.push(local);
            }
            Err(err) => {
                if err.kind() == std::io::ErrorKind::AddrInUse {
                    port_in_use.get_or_insert(*addr);
                } else {
                    skipped.push(SkippedAddress {
                        addr: *addr,
                        error: err.to_string(),
                    });
                }
            }
        }
    }
    if let Some(addr) = port_in_use {
        drop(listeners);
        return Err(BindError::PortInUse(addr));
    }
    if bound.is_empty() {
        if let Some(first) = skipped.first() {
            return Err(BindError::Other {
                addr: first.addr,
                message: first.error.clone(),
            });
        }
        return Ok(BoundListeners {
            listeners,
            addrs: bound,
            skipped,
        });
    }
    Ok(BoundListeners {
        listeners,
        addrs: bound,
        skipped,
    })
}

/// A running axum server on one or more bound TCP listeners.
pub(crate) struct RunningServer {
    addrs: Vec<SocketAddr>,
    stop: watch::Sender<bool>,
    thread: Option<JoinHandle<()>>,
}

impl RunningServer {
    pub(crate) fn spawn(bound: BoundListeners, router: Router) -> Self {
        let (stop, _) = watch::channel(false);
        let thread_stop = stop.clone();
        let addrs = bound.addrs.clone();
        let thread = std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let mut tasks = Vec::new();
                for listener in bound.listeners {
                    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                        continue;
                    };
                    let app = router.clone();
                    let mut stop_rx = thread_stop.subscribe();
                    tasks.push(tokio::spawn(async move {
                        let _ = axum::serve(
                            listener,
                            app.into_make_service_with_connect_info::<SocketAddr>(),
                        )
                        .with_graceful_shutdown(async move {
                            let _ = stop_rx.changed().await;
                        })
                        .await;
                    }));
                }
                for task in tasks {
                    let _ = task.await;
                }
            });
        });
        Self {
            addrs,
            stop,
            thread: Some(thread),
        }
    }

    pub fn local_addrs(&self) -> &[SocketAddr] {
        &self.addrs
    }

    pub fn shutdown(mut self) {
        let _ = self.stop.send(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

// ---- shared responses -------------------------------------------------------------------------

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
}

fn json_response<T: Serialize>(status: StatusCode, body: &T) -> Response {
    (status, Json(body)).into_response()
}

fn error_response(status: StatusCode, code: &'static str) -> Response {
    json_response(status, &ErrorBody { error: code })
}

fn forbidden() -> Response {
    error_response(StatusCode::FORBIDDEN, "forbidden")
}

// ---- Host app service -------------------------------------------------------------------------

pub struct HostServiceConfig {
    pub bind_addrs: Vec<SocketAddr>,
    pub hello: HelloPayload,
    pub tailscale: Arc<dyn TailscaleAdapter>,
    pub store: Arc<Mutex<Store>>,
    pub clock: Arc<dyn Clock>,
    /// Loopback link-server port used to reconcile the Funnel mount when a
    /// Link Request grants a new live Share Link. `None` in route tests that
    /// do not exercise Funnel plumbing.
    pub link_port: Option<u16>,
    pub notifier: Arc<dyn LinkNotifier>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostServiceStartError {
    PortInUse(SocketAddr),
    Bind { addr: SocketAddr, message: String },
    InvalidHello(String),
    NoAddresses,
}

impl fmt::Display for HostServiceStartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse(addr) => write!(f, "port in use on {addr}"),
            Self::Bind { addr, message } => write!(f, "cannot bind {addr}: {message}"),
            Self::InvalidHello(message) => write!(f, "invalid hello payload: {message}"),
            Self::NoAddresses => write!(f, "no bind addresses for the Host service"),
        }
    }
}

impl std::error::Error for HostServiceStartError {}

impl From<BindError> for HostServiceStartError {
    fn from(value: BindError) -> Self {
        match value {
            BindError::PortInUse(addr) => Self::PortInUse(addr),
            BindError::Other { addr, message } => Self::Bind { addr, message },
        }
    }
}

struct HostServiceInner {
    hello: HelloPayload,
    tailscale: Arc<dyn TailscaleAdapter>,
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
    link_port: Option<u16>,
    notifier: Arc<dyn LinkNotifier>,
}

/// Handle to a running 47800 Host app service.
pub struct RunningHostService {
    server: RunningServer,
    skipped_addrs: Vec<SkippedAddress>,
    _inner: Arc<HostServiceInner>,
}

impl RunningHostService {
    pub fn local_addrs(&self) -> &[SocketAddr] {
        self.server.local_addrs()
    }

    /// Configured bind addresses this instance could not bind. Empty for a
    /// fully bound service.
    pub fn skipped_addrs(&self) -> &[SkippedAddress] {
        &self.skipped_addrs
    }

    pub fn shutdown(self) {
        self.server.shutdown();
    }
}

/// Binds the Host app service independently to every address in
/// `config.bind_addrs` and serves `GET /tailcloud/v1/hello` plus the
/// `whois`-gated Link Request routes. Addresses that cannot bind are skipped
/// while at least one listener binds; the service fails only when none bind
/// or any address is already in use. Binding fails without auto-switching
/// ports.
pub fn start_host_service(
    config: HostServiceConfig,
) -> Result<RunningHostService, HostServiceStartError> {
    config
        .hello
        .validate_host()
        .map_err(|err| HostServiceStartError::InvalidHello(err.to_string()))?;
    if config.bind_addrs.is_empty() {
        return Err(HostServiceStartError::NoAddresses);
    }
    for addr in &config.bind_addrs {
        if addr.ip().is_unspecified() || addr.ip().is_multicast() {
            return Err(HostServiceStartError::Bind {
                addr: *addr,
                message: "refusing wildcard or multicast bind address".to_string(),
            });
        }
    }
    let bound = bind_listeners(&config.bind_addrs)?;
    let skipped_addrs = bound.skipped().to_vec();
    let inner = Arc::new(HostServiceInner {
        hello: config.hello,
        tailscale: config.tailscale,
        store: config.store,
        clock: config.clock,
        link_port: config.link_port,
        notifier: config.notifier,
    });
    let router: Router = Router::new()
        .fallback(host_dispatch)
        .with_state(inner.clone());
    let server = RunningServer::spawn(bound, router);
    Ok(RunningHostService {
        server,
        skipped_addrs,
        _inner: inner,
    })
}

struct CallerAuth {
    login_name: String,
}

/// Membership rule for the 47800 service: the TCP source must resolve through
/// `whois`, must not be a tagged device (non-empty `Node.Tags`), and its user
/// ID must be a member in the Host's own tailnet `User` map from `status`
/// (which rejects shared-in guests from another tailnet). Client-supplied
/// headers are never consulted. Any failure fails closed.
fn authenticate(state: &HostServiceInner, source_ip: &str) -> Result<CallerAuth, Response> {
    let identity: WhoisIdentity = state.tailscale.whois(source_ip).map_err(|_| forbidden())?;
    if !identity.node_tags.is_empty() {
        return Err(forbidden());
    }
    if identity.login_name.is_empty() {
        return Err(forbidden());
    }
    let status = state.tailscale.status().map_err(|_| forbidden())?;
    if !status.is_member_user(identity.user_id.as_deref()) {
        return Err(forbidden());
    }
    Ok(CallerAuth {
        login_name: identity.login_name,
    })
}

async fn host_dispatch(
    State(state): State<Arc<HostServiceInner>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    // The only unauthenticated Host route.
    if method == Method::GET && path == HELLO_PATH {
        return json_response(StatusCode::OK, &state.hello);
    }

    // Every other 47800 route is whois-gated first (including unknown paths).
    let caller = match authenticate(&state, &peer.ip().to_string()) {
        Ok(caller) => caller,
        Err(response) => return response,
    };

    const POLICY_PREFIX: &str = "/tailcloud/v1/link-requests/policy/";
    const REQUESTS_PATH: &str = "/tailcloud/v1/link-requests";

    if let Some(raw_segment) = path.strip_prefix(POLICY_PREFIX) {
        if method != Method::GET {
            return error_response(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
        }
        return handle_policy_read(&state, raw_segment);
    }

    if path == REQUESTS_PATH {
        return match method {
            Method::GET => handle_list_requests(&state, &caller),
            Method::POST => handle_submit_request(&state, &caller, request).await,
            _ => error_response(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
        };
    }

    error_response(StatusCode::NOT_FOUND, "not_found")
}

fn folder_exists(store: &Store, shared_folder_id: &str) -> Result<bool, crate::store::StoreError> {
    Ok(store
        .shared_folders()?
        .iter()
        .any(|folder| folder.share_name == shared_folder_id))
}

fn handle_policy_read(state: &HostServiceInner, raw_segment: &str) -> Response {
    if raw_segment.is_empty() || raw_segment.contains('/') {
        return error_response(StatusCode::NOT_FOUND, "not_found");
    }
    let decoded = match percent_decode_str(raw_segment).decode_utf8() {
        Ok(value) => value.into_owned(),
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid_shared_folder_id"),
    };
    if decoded.contains('/') {
        return error_response(StatusCode::NOT_FOUND, "not_found");
    }
    let store = match state.store.lock() {
        Ok(store) => store,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_unavailable"),
    };
    match folder_exists(&store, &decoded) {
        Ok(true) => {}
        Ok(false) => return error_response(StatusCode::NOT_FOUND, "not_found"),
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
    }
    match store.link_request_policy(&decoded) {
        Ok(policy) => json_response(StatusCode::OK, &policy),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkRequestSubmission {
    shared_folder_id: String,
    target: String,
    kind: String,
    #[serde(default)]
    expiry_days: Option<u32>,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Serialize)]
struct DeniedResponse {
    granted: bool,
    reason: &'static str,
    message: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Denial {
    RequestsDisabled,
    KindNotAllowed,
    ExpiryExceedsMax,
    PasswordRequired,
}

impl Denial {
    fn reason(self) -> &'static str {
        match self {
            Self::RequestsDisabled => "requests_disabled",
            Self::KindNotAllowed => "kind_not_allowed",
            Self::ExpiryExceedsMax => "expiry_exceeds_max",
            Self::PasswordRequired => "password_required",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::RequestsDisabled => "Link requests are off for this Shared Folder.",
            Self::KindNotAllowed => "That link kind is not allowed for this Shared Folder.",
            Self::ExpiryExceedsMax => "That expiry is longer than this Shared Folder allows.",
            Self::PasswordRequired => "This Shared Folder requires a password for link requests.",
        }
    }

    fn response(self) -> Response {
        json_response(
            StatusCode::OK,
            &DeniedResponse {
                granted: false,
                reason: self.reason(),
                message: self.message(),
            },
        )
    }
}

fn evaluate_policy(
    policy: &LinkRequestPolicy,
    submission: &LinkRequestSubmission,
) -> Result<(), Denial> {
    if !policy.requests_enabled {
        return Err(Denial::RequestsDisabled);
    }
    if !policy
        .allowed_kinds
        .iter()
        .any(|kind| kind == &submission.kind)
    {
        return Err(Denial::KindNotAllowed);
    }
    match policy.max_expiry_days {
        Some(max_days) => match submission.expiry_days {
            Some(days) if days >= 1 && days <= max_days => {}
            _ => return Err(Denial::ExpiryExceedsMax),
        },
        None => {
            if submission.expiry_days == Some(0) {
                return Err(Denial::ExpiryExceedsMax);
            }
        }
    }
    if policy.password_required
        && !submission
            .password
            .as_deref()
            .is_some_and(|password| !password.is_empty())
    {
        return Err(Denial::PasswordRequired);
    }
    Ok(())
}

fn valid_relative_target(target: &str) -> bool {
    !target.is_empty()
        && !target.contains('\0')
        && !target.starts_with('/')
        && !target.starts_with('\\')
        && !target
            .split(['/', '\\'])
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShareLinkView {
    token: String,
    path: String,
    kind: String,
    shared_folder_id: String,
    target: String,
    expiry_days: Option<u32>,
    status: String,
    expires_at: Option<String>,
    /// Exact public URL served by the Host's link server; empty when the Host
    /// does not yet know a Funnel hostname/port for this store.
    url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkRequestView {
    id: String,
    shared_folder_id: String,
    target: String,
    kind: String,
    expiry_days: Option<u32>,
    password_set: bool,
    status: String,
    created_at: String,
    expires_at: Option<String>,
    requested_by: String,
    /// Stub Share Link view for #23/#27: `path` is `/s/<token>`; the public
    /// Funnel base URL and password hash storage arrive with the Share Links
    /// ticket.
    share_link: ShareLinkView,
}

#[derive(Serialize)]
struct GrantedResponse {
    granted: bool,
    request: LinkRequestView,
}

#[derive(Serialize)]
struct LinkRequestListResponse {
    requests: Vec<LinkRequestView>,
}

fn request_status(record: &StoredLinkRequest, now: i64) -> &'static str {
    if record.revoked {
        "revoked"
    } else if record.expires_at.is_some_and(|expires| expires <= now) {
        "expired"
    } else {
        "active"
    }
}

fn share_link_view_url(store: &Store, token: &str) -> String {
    match (
        remembered_funnel_hostname(store),
        remembered_funnel_port(store),
    ) {
        (Some(host), Some(port)) => recipient_url(&host, port, token),
        _ => String::new(),
    }
}

fn request_view(store: &Store, record: &StoredLinkRequest, now: i64) -> LinkRequestView {
    let status = request_status(record, now).to_string();
    let expires_at = record.expires_at.map(iso_from_epoch);
    LinkRequestView {
        id: record.id.clone(),
        shared_folder_id: record.shared_folder_id.clone(),
        target: record.target.clone(),
        kind: record.kind.clone(),
        expiry_days: record.expiry_days,
        password_set: record.password_set,
        status: status.clone(),
        created_at: iso_from_epoch(record.created_at),
        expires_at: expires_at.clone(),
        requested_by: record.requested_by.clone(),
        share_link: ShareLinkView {
            token: record.token.clone(),
            path: format!("/s/{}", record.token),
            kind: record.kind.clone(),
            shared_folder_id: record.shared_folder_id.clone(),
            target: record.target.clone(),
            expiry_days: record.expiry_days,
            status,
            expires_at,
            url: share_link_view_url(store, &record.token),
        },
    }
}

const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_no_pad(bytes: &[u8]) -> String {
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

fn random_token(bytes: usize) -> Result<String, ()> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|_| ())?;
    Ok(base64url_no_pad(&buffer))
}

async fn handle_submit_request(
    state: &HostServiceInner,
    caller: &CallerAuth,
    request: Request,
) -> Response {
    let body = match axum::body::to_bytes(request.into_body(), 64 * 1024).await {
        Ok(body) => body,
        Err(_) => return error_response(StatusCode::PAYLOAD_TOO_LARGE, "body_too_large"),
    };
    let submission: LinkRequestSubmission = match serde_json::from_slice(&body) {
        Ok(submission) => submission,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid_request"),
    };
    if !valid_relative_target(&submission.target) {
        return error_response(StatusCode::BAD_REQUEST, "invalid_target");
    }
    if submission.expiry_days == Some(0) {
        return error_response(StatusCode::BAD_REQUEST, "invalid_expiry");
    }

    let store = match state.store.lock() {
        Ok(store) => store,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_unavailable"),
    };
    match folder_exists(&store, &submission.shared_folder_id) {
        Ok(true) => {}
        Ok(false) => return error_response(StatusCode::NOT_FOUND, "not_found"),
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
    }
    let policy = match store.link_request_policy(&submission.shared_folder_id) {
        Ok(policy) => policy,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
    };
    if let Err(denial) = evaluate_policy(&policy, &submission) {
        return denial.response();
    }

    let now = state.clock.now_epoch_secs();
    let expires_at = submission
        .expiry_days
        .map(|days| now + i64::from(days) * 86_400);
    let Ok(token) = random_token(16) else {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "random_unavailable");
    };
    let Ok(suffix) = random_token(8) else {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "random_unavailable");
    };
    let password_hash = match submission.password.as_deref() {
        Some(password) if !password.is_empty() => match hash_link_password(password) {
            Ok(hash) => Some(hash),
            Err(_) => {
                return error_response(StatusCode::INTERNAL_SERVER_ERROR, "password_failed");
            }
        },
        _ => None,
    };
    let target_kind = target_kind_for(
        &store,
        &submission.shared_folder_id,
        &submission.target,
        &submission.kind,
    );
    let link = ShareLink {
        id: format!("lr_{suffix}"),
        token,
        kind: submission.kind.clone(),
        shared_folder_id: submission.shared_folder_id.clone(),
        target: submission.target.clone(),
        target_kind: target_kind.to_string(),
        label: None,
        expiry_days: submission.expiry_days,
        password_hash,
        created_at: now,
        expires_at,
        revoked: false,
        revoked_at: None,
        requested_by: Some(caller.login_name.clone()),
    };
    if store.insert_share_link(&link).is_err() {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error");
    }
    let created_event = LinkEvent {
        id: 0,
        link_id: link.id.clone(),
        timestamp: now,
        event: LINK_EVENT_CREATED.to_string(),
        name: Some(link.target.clone()),
        size_bytes: None,
        completed: None,
        recipient_ip: None,
        login_name: Some(caller.login_name.clone()),
    };
    if store.insert_link_event(&created_event).is_err() {
        let _ = store.delete_share_link(&link.id);
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error");
    }
    if let Some(link_port) = state.link_port {
        if sync_funnel(
            state.tailscale.as_ref(),
            &store,
            state.clock.as_ref(),
            link_port,
        )
        .is_err()
        {
            let _ = store.delete_share_link(&link.id);
            return error_response(StatusCode::INTERNAL_SERVER_ERROR, "funnel_unavailable");
        }
    }
    let kind_label = if link.kind == KIND_DROP {
        "Drop"
    } else {
        "Download"
    };
    notify_if_alerts_enabled(
        &store,
        state.notifier.as_ref(),
        "Link Request granted",
        &format!(
            "{} requested a {kind_label} Link for {}.",
            caller.login_name, link.target
        ),
    );
    let record = StoredLinkRequest {
        id: link.id.clone(),
        shared_folder_id: link.shared_folder_id.clone(),
        target: link.target.clone(),
        kind: link.kind.clone(),
        expiry_days: link.expiry_days,
        password_set: link.password_hash.is_some(),
        requested_by: caller.login_name.clone(),
        token: link.token.clone(),
        created_at: link.created_at,
        expires_at: link.expires_at,
        revoked: link.revoked,
    };
    json_response(
        StatusCode::OK,
        &GrantedResponse {
            granted: true,
            request: request_view(&store, &record, now),
        },
    )
}

fn target_kind_for(
    store: &Store,
    shared_folder_id: &str,
    target: &str,
    kind: &str,
) -> &'static str {
    if kind == KIND_DROP {
        return TARGET_KIND_FOLDER;
    }
    let Some(folder) = store.shared_folders().ok().and_then(|folders| {
        folders
            .into_iter()
            .find(|folder| folder.share_name == shared_folder_id)
    }) else {
        return TARGET_KIND_FILE;
    };
    let Ok(root) = std::fs::canonicalize(&folder.path) else {
        return TARGET_KIND_FILE;
    };
    let mut candidate = root.clone();
    for segment in target.split('/') {
        candidate.push(segment);
    }
    match std::fs::canonicalize(&candidate) {
        Ok(path) if path.starts_with(&root) && path.is_dir() => TARGET_KIND_FOLDER,
        _ => TARGET_KIND_FILE,
    }
}

fn handle_list_requests(state: &HostServiceInner, caller: &CallerAuth) -> Response {
    let store = match state.store.lock() {
        Ok(store) => store,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_unavailable"),
    };
    let records = match store.link_requests_for(&caller.login_name) {
        Ok(records) => records,
        Err(_) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, "store_error"),
    };
    let now = state.clock.now_epoch_secs();
    let requests = records
        .iter()
        .map(|record| request_view(&store, record, now))
        .collect();
    json_response(StatusCode::OK, &LinkRequestListResponse { requests })
}

// ---- Mobile listener --------------------------------------------------------------------------

/// Persisted Host node-id pins across mobile app restarts. Keys are the
/// normalized lowercase MagicDNS name.
pub trait HostPinStore: Send + Sync {
    fn load(&self, host_key: &str) -> Option<String>;
    fn save(&self, host_key: &str, node_id: &str);
}

/// In-memory pin store (tests and ephemeral sessions).
#[derive(Debug, Default)]
pub struct MemoryHostPinStore {
    pins: Mutex<BTreeMap<String, String>>,
}

impl MemoryHostPinStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl HostPinStore for MemoryHostPinStore {
    fn load(&self, host_key: &str) -> Option<String> {
        self.pins.lock().ok()?.get(host_key).cloned()
    }

    fn save(&self, host_key: &str, node_id: &str) {
        if let Ok(mut pins) = self.pins.lock() {
            pins.insert(host_key.to_string(), node_id.to_string());
        }
    }
}

/// JSON-file-backed pin store; saves atomically via a temporary file.
#[derive(Debug)]
pub struct FileHostPinStore {
    path: PathBuf,
    io_lock: Mutex<()>,
}

impl FileHostPinStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            io_lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_map(&self) -> BTreeMap<String, String> {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write_map(&self, map: &BTreeMap<String, String>) {
        let Some(parent) = self.path.parent() else {
            return;
        };
        if !parent.as_os_str().is_empty() {
            let _ = crate::store::prepare_private_data_dir(parent);
        }
        let Ok(bytes) = serde_json::to_vec_pretty(map) else {
            return;
        };
        let mut temp = self.path.as_os_str().to_os_string();
        temp.push(".tmp");
        let temp_path = PathBuf::from(temp);
        let write_result = (|| -> std::io::Result<()> {
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temp_path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600))?;
            }
            std::io::Write::write_all(&mut file, &bytes)?;
            std::io::Write::flush(&mut file)?;
            drop(file);
            fs::rename(&temp_path, &self.path)
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
    }
}

impl HostPinStore for FileHostPinStore {
    fn load(&self, host_key: &str) -> Option<String> {
        let _guard = self.io_lock.lock().ok()?;
        self.read_map().get(host_key).cloned()
    }

    fn save(&self, host_key: &str, node_id: &str) {
        let Ok(_guard) = self.io_lock.lock() else {
            return;
        };
        let mut map = self.read_map();
        map.insert(host_key.to_string(), node_id.to_string());
        self.write_map(&map);
    }
}

/// Hosts are marked Offline after missing two ~30 s announcement cycles plus
/// a small margin.
pub const DEFAULT_MOBILE_OFFLINE_AFTER_SECS: i64 = 75;

const MOBILE_HELLO_BURST: f64 = 10.0;
const MOBILE_HELLO_REFILL_PER_SEC: f64 = 1.0;

pub struct MobileListenerConfig {
    pub bind_addr: SocketAddr,
    pub clock: Arc<dyn Clock>,
    pub pin_store: Arc<dyn HostPinStore>,
    pub offline_after_secs: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileListenerStartError {
    PortInUse(SocketAddr),
    Bind { addr: SocketAddr, message: String },
}

impl fmt::Display for MobileListenerStartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse(addr) => write!(f, "address already in use: {addr}"),
            Self::Bind { addr, message } => write!(f, "cannot bind {addr}: {message}"),
        }
    }
}

impl std::error::Error for MobileListenerStartError {}

impl From<BindError> for MobileListenerStartError {
    fn from(value: BindError) -> Self {
        match value {
            BindError::PortInUse(addr) => Self::PortInUse(addr),
            BindError::Other { addr, message } => Self::Bind { addr, message },
        }
    }
}

/// A Host announced to the mobile listener, with the pinned node id seam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnouncedHost {
    pub magic_dns_name: String,
    pub node_id: String,
    pub pinned_node_id: String,
    pub pending_node_id: Option<String>,
    pub display_name: String,
    pub last_seen: i64,
    pub online: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct MobileRateBucket {
    tokens: f64,
    last_refill: i64,
}

struct MobileState {
    hosts: Mutex<BTreeMap<String, AnnouncedHost>>,
    clock: Arc<dyn Clock>,
    pin_store: Arc<dyn HostPinStore>,
    offline_after_secs: i64,
    rate: Mutex<HashMap<IpAddr, MobileRateBucket>>,
}

/// Mobile Client listener on port 47800 (or a loopback test address).
pub struct MobileListener {
    state: Arc<MobileState>,
    server: RunningServer,
}

impl MobileListener {
    pub fn start(config: MobileListenerConfig) -> Result<Self, MobileListenerStartError> {
        let bound = bind_listeners(&[config.bind_addr])?;
        let state = Arc::new(MobileState {
            hosts: Mutex::new(BTreeMap::new()),
            clock: config.clock,
            pin_store: config.pin_store,
            offline_after_secs: config.offline_after_secs,
            rate: Mutex::new(HashMap::new()),
        });
        let router: Router = Router::new()
            .fallback(mobile_dispatch)
            .with_state(state.clone());
        let server = RunningServer::spawn(bound, router);
        Ok(Self { state, server })
    }

    pub fn local_addrs(&self) -> &[SocketAddr] {
        self.server.local_addrs()
    }

    pub fn shutdown(self) {
        self.server.shutdown();
    }

    /// Current announcements (sorted by MagicDNS name), with Online/Offline
    /// derived from the injected clock.
    pub fn announced_hosts(&self) -> Vec<AnnouncedHost> {
        let now = self.state.clock.now_epoch_secs();
        let offline_after = self.state.offline_after_secs;
        let mut hosts: Vec<AnnouncedHost> = self
            .state
            .hosts
            .lock()
            .map(|hosts| {
                hosts
                    .values()
                    .map(|host| {
                        let mut host = host.clone();
                        host.online = now.saturating_sub(host.last_seen) <= offline_after;
                        host
                    })
                    .collect()
            })
            .unwrap_or_default();
        hosts.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
                .then_with(|| a.magic_dns_name.cmp(&b.magic_dns_name))
        });
        hosts
    }

    /// Confirms a pending node-id change for a Host, pinning and persisting the
    /// new node id. Returns the newly pinned node id when a change was pending.
    pub fn confirm_node_change(&self, magic_dns_name: &str) -> Option<String> {
        let key = magic_dns_name.trim_end_matches('.').to_ascii_lowercase();
        let mut hosts = self.state.hosts.lock().ok()?;
        let entry = hosts.get_mut(&key)?;
        let pending = entry.pending_node_id.take()?;
        entry.pinned_node_id = pending.clone();
        self.state.pin_store.save(&key, &pending);
        Some(pending)
    }

    /// Rejects a pending node-id change, keeping the first-pinned node id.
    pub fn reject_node_change(&self, magic_dns_name: &str) -> bool {
        let key = magic_dns_name.trim_end_matches('.').to_ascii_lowercase();
        let Ok(mut hosts) = self.state.hosts.lock() else {
            return false;
        };
        hosts
            .get_mut(&key)
            .is_some_and(|entry| entry.pending_node_id.take().is_some())
    }
}

#[derive(Serialize)]
struct OkBody {
    ok: bool,
}

fn allow_mobile_hello(state: &MobileState, ip: IpAddr, now: i64) -> bool {
    let Ok(mut rate) = state.rate.lock() else {
        return false;
    };
    let bucket = rate.entry(ip).or_insert(MobileRateBucket {
        tokens: MOBILE_HELLO_BURST,
        last_refill: now,
    });
    let elapsed = now.saturating_sub(bucket.last_refill).max(0) as f64;
    if elapsed > 0.0 {
        bucket.tokens =
            (bucket.tokens + elapsed * MOBILE_HELLO_REFILL_PER_SEC).min(MOBILE_HELLO_BURST);
        bucket.last_refill = now;
    }
    if bucket.tokens >= 1.0 {
        bucket.tokens -= 1.0;
        true
    } else {
        false
    }
}

async fn mobile_dispatch(
    State(state): State<Arc<MobileState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    if path != HELLO_PATH {
        return error_response(StatusCode::NOT_FOUND, "not_found");
    }
    if method != Method::POST {
        return error_response(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
    }
    let now = state.clock.now_epoch_secs();
    if !allow_mobile_hello(&state, peer.ip(), now) {
        return error_response(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    }
    let body = match axum::body::to_bytes(request.into_body(), 16 * 1024).await {
        Ok(body) => body,
        Err(_) => return error_response(StatusCode::PAYLOAD_TOO_LARGE, "body_too_large"),
    };
    let text = match std::str::from_utf8(&body) {
        Ok(text) => text,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid_hello"),
    };
    let hello = match HelloPayload::from_json(text) {
        Ok(hello) => hello,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid_hello"),
    };
    let normalized_name = hello.normalized_magic_dns_name();
    let key = normalized_name.to_ascii_lowercase();
    let persisted_pin = state.pin_store.load(&key);
    let Ok(mut hosts) = state.hosts.lock() else {
        return error_response(StatusCode::INTERNAL_SERVER_ERROR, "listener_unavailable");
    };
    match hosts.get_mut(&key) {
        None => {
            let pinned_node_id = match persisted_pin {
                Some(pin) => pin,
                None => {
                    state.pin_store.save(&key, &hello.node_id);
                    hello.node_id.clone()
                }
            };
            let pending_node_id = if hello.node_id == pinned_node_id {
                None
            } else {
                Some(hello.node_id.clone())
            };
            hosts.insert(
                key,
                AnnouncedHost {
                    magic_dns_name: normalized_name,
                    node_id: hello.node_id,
                    pinned_node_id,
                    pending_node_id,
                    display_name: hello.display_name,
                    last_seen: now,
                    online: true,
                },
            );
        }
        Some(entry) => {
            entry.last_seen = now;
            entry.online = true;
            entry.node_id = hello.node_id.clone();
            if hello.node_id == entry.pinned_node_id {
                entry.pending_node_id = None;
                entry.display_name = hello.display_name;
            } else {
                entry.pending_node_id = Some(hello.node_id);
            }
        }
    }
    json_response(StatusCode::OK, &OkBody { ok: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free_loopback_addr() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap()
    }

    #[test]
    fn bind_listeners_keeps_successes_and_reports_skipped() {
        let bindable = free_loopback_addr();
        let unassignable = SocketAddr::from(([192, 0, 2, 1], bindable.port()));
        let bound = bind_listeners(&[bindable, unassignable]).unwrap();
        assert_eq!(bound.addresses(), &[bindable]);
        assert_eq!(bound.skipped().len(), 1);
        assert_eq!(bound.skipped()[0].addr, unassignable);
        assert!(!bound.skipped()[0].error.is_empty());
    }

    #[test]
    fn bind_listeners_errors_when_all_addresses_fail() {
        let unassignable = SocketAddr::from(([192, 0, 2, 1], 0));
        let err = bind_listeners(&[unassignable]).unwrap_err();
        assert!(matches!(err, BindError::Other { addr, .. } if addr == unassignable));
    }

    #[test]
    fn bind_listeners_fails_and_releases_successes_when_any_address_is_in_use() {
        let holder = TcpListener::bind("127.0.0.1:0").unwrap();
        let occupied = holder.local_addr().unwrap();
        let free = free_loopback_addr();
        let err = bind_listeners(&[free, occupied]).unwrap_err();
        assert_eq!(err, BindError::PortInUse(occupied));
        // The earlier successful listener must have been dropped so the
        // address is immediately reusable.
        let rebound = TcpListener::bind(free).expect("partial listener released");
        drop(rebound);
    }
}
