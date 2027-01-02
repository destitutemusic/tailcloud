//! Tailscale adapter.
//!
//! Wraps the local Tailscale CLI and LocalAPI: read-only `status` and `whois`,
//! `drive share`/`unshare`/`list`, and read-modify-write of the Funnel mounts
//! in ServeConfig (added in a later ticket).

use std::collections::BTreeMap;
use std::fmt;
#[cfg(any(unix, windows))]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
#[cfg(unix)]
use std::time::Duration;

/// Minimum Tailscale version that supports Taildrive sharing.
pub const MIN_TAILSCALE_VERSION: (u64, u64, u64) = (1, 64, 0);
pub const DRIVE_SHARE_ATTR: &str = "drive:share";
pub const DRIVE_ACCESS_ATTR: &str = "drive:access";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailscaleError {
    /// The Tailscale CLI is not installed (or not on PATH).
    NotFound,
    /// Tailscale is installed but `tailscaled` is not running/reachable.
    NotRunning,
    /// A Tailscale command exited with an error.
    CommandFailed { command: String, message: String },
    /// A Tailscale command returned output we could not understand.
    InvalidOutput(String),
    /// An input could not be passed to Tailscale.
    InvalidInput(String),
    /// `whois` resolved no user (for example a tagged node).
    WhoIsNoUser(String),
    /// A ServeConfig write lost the ETag/If-Match race.
    PreconditionFailed(String),
    /// ServeConfig management has no LocalAPI transport on this OS.
    UnsupportedPlatform(String),
}

impl fmt::Display for TailscaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "Tailscale is not installed"),
            Self::NotRunning => write!(f, "Tailscale is not running"),
            Self::CommandFailed { command, message } => {
                write!(f, "`{command}` failed: {message}")
            }
            Self::InvalidOutput(message) => write!(f, "unexpected Tailscale output: {message}"),
            Self::InvalidInput(message) => write!(f, "invalid Tailscale input: {message}"),
            Self::WhoIsNoUser(message) => write!(f, "no Tailscale user for source: {message}"),
            Self::PreconditionFailed(message) => {
                write!(f, "Tailscale Serve config changed concurrently: {message}")
            }
            Self::UnsupportedPlatform(message) => {
                write!(
                    f,
                    "ServeConfig management is not available on this platform: {message}"
                )
            }
        }
    }
}

impl std::error::Error for TailscaleError {}

/// A user in the tailnet's `User` map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserProfile {
    pub id: String,
    pub login_name: String,
    pub display_name: Option<String>,
}

/// One peer from the `Peer` map of `tailscale status --json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: Option<String>,
    pub host_name: String,
    pub dns_name: String,
    pub tailscale_ips: Vec<String>,
    pub online: bool,
    pub last_seen: Option<String>,
    pub user_id: Option<String>,
    pub tags: Vec<String>,
}

/// Parsed, normalised result of `tailscale status --json`.
#[derive(Debug, Clone, PartialEq)]
pub struct TailscaleStatus {
    pub version: String,
    pub tailnet_name: String,
    pub magic_dns_suffix: Option<String>,
    pub self_id: Option<String>,
    pub host_name: String,
    pub dns_name: String,
    pub tailscale_ips: Vec<String>,
    pub self_user_id: Option<String>,
    pub cap_map: BTreeMap<String, serde_json::Value>,
    pub peers: Vec<PeerInfo>,
    pub users: BTreeMap<String, UserProfile>,
}

impl TailscaleStatus {
    /// Peers eligible for TailCloud discovery/announcements: online, untagged
    /// devices owned by a user in this tailnet's `User` map, with a usable
    /// MagicDNS name and at least one Tailscale IP, excluding this device.
    pub fn member_peers(&self) -> Vec<&PeerInfo> {
        self.peers
            .iter()
            .filter(|peer| {
                peer.online
                    && peer.tags.is_empty()
                    && !peer.dns_name.is_empty()
                    && !peer.tailscale_ips.is_empty()
                    && peer
                        .user_id
                        .as_deref()
                        .is_some_and(|user_id| self.users.contains_key(user_id))
                    && peer.id.as_deref() != Some(self.self_id.as_deref().unwrap_or(""))
            })
            .collect()
    }

    /// True when `user_id` belongs to a user in this tailnet's `User` map.
    pub fn is_member_user(&self, user_id: Option<&str>) -> bool {
        user_id.is_some_and(|user_id| self.users.contains_key(user_id))
    }
}

/// One entry from `tailscale drive list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveShare {
    pub name: String,
    pub path: PathBuf,
    pub as_user: String,
}

/// Identity resolved by `tailscale whois`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhoisIdentity {
    pub login_name: String,
    pub display_name: Option<String>,
    pub node_name: Option<String>,
    pub node_id: Option<String>,
    /// Non-empty when this is a tagged device (rejected by the 47800 gate).
    pub node_tags: Vec<String>,
    /// User ID from `UserProfile.ID` (fallback `Node.User`), matched against
    /// the Host's tailnet `User` map to reject shared-in guests.
    pub user_id: Option<String>,
}

/// Read-modify-write snapshot of tailscaled's ServeConfig with its ETag.
#[derive(Debug, Clone, PartialEq)]
pub struct ServeConfigSnapshot {
    pub config: serde_json::Value,
    pub etag: Option<String>,
}

/// All Tailscale access the app needs, injected as a trait in tests.
pub trait TailscaleAdapter: Send + Sync {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError>;
    fn drive_share(&self, name: &str, path: &Path) -> Result<(), TailscaleError>;
    fn drive_unshare(&self, name: &str) -> Result<(), TailscaleError>;
    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError>;
    fn whois(&self, addr: &str) -> Result<WhoisIdentity, TailscaleError>;

    /// Reads ServeConfig plus its ETag from tailscaled. The default keeps
    /// older test adapters compiling until they implement Funnel support.
    fn get_serve_config(&self) -> Result<ServeConfigSnapshot, TailscaleError> {
        Err(TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: "ServeConfig is not supported by this adapter".into(),
        })
    }

    /// Writes ServeConfig using the supplied ETag as `If-Match`.
    fn set_serve_config(
        &self,
        config: &serde_json::Value,
        if_match: Option<&str>,
    ) -> Result<(), TailscaleError> {
        let _ = (config, if_match);
        Err(TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: "ServeConfig is not supported by this adapter".into(),
        })
    }
}

/// Why Tailscale cannot be used for onboarding or attaching a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailscaleAvailability {
    Missing,
    NotRunning,
    Failed(String),
}

/// A Taildrive policy/version block: attach must wait until this clears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyRequirement {
    pub version: String,
    pub version_supported: bool,
    pub missing_attrs: Vec<String>,
}

/// Result of checking whether this Host can attach a Shared Folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready { version: String },
    Unavailable { availability: TailscaleAvailability },
    PolicyRequired(PolicyRequirement),
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
fn tailscale_creation_flags() -> u32 {
    CREATE_NO_WINDOW
}

/// Builds every `tailscale` CLI invocation. On Windows the CLI is a console
/// app, so `CREATE_NO_WINDOW` keeps its console hidden while `Command::output`
/// still pipes stdout and stderr for capture.
fn tailscale_command(binary: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(binary);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(tailscale_creation_flags());
    }
    command
}

/// Real adapter backed by the local `tailscale` CLI.
#[derive(Debug, Clone)]
pub struct CliTailscale {
    binary: PathBuf,
}

impl Default for CliTailscale {
    fn default() -> Self {
        Self::new()
    }
}

impl CliTailscale {
    /// Uses `tailscale` from PATH unless `TAILCLOUD_TAILSCALE_BIN` overrides it.
    pub fn new() -> Self {
        let binary = std::env::var_os("TAILCLOUD_TAILSCALE_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tailscale"));
        Self { binary }
    }

    pub fn with_binary(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    fn run(&self, args: &[&str]) -> Result<String, TailscaleError> {
        let command = format!("tailscale {}", args.join(" "));
        let output: Output = match tailscale_command(&self.binary, args).output() {
            Ok(output) => output,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(TailscaleError::NotFound)
            }
            Err(err) => {
                return Err(TailscaleError::CommandFailed {
                    command,
                    message: err.to_string(),
                })
            }
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let message = if !stderr.is_empty() { stderr } else { stdout };
            if is_not_running(&message) {
                return Err(TailscaleError::NotRunning);
            }
            return Err(TailscaleError::CommandFailed { command, message });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl TailscaleAdapter for CliTailscale {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        let output = self.run(&["status", "--json"])?;
        parse_status_json(&output)
    }

    fn drive_share(&self, name: &str, path: &Path) -> Result<(), TailscaleError> {
        let path = path
            .to_str()
            .ok_or_else(|| TailscaleError::InvalidInput("folder path is not valid UTF-8".into()))?;
        self.run(&["drive", "share", name, path]).map(|_| ())
    }

    fn drive_unshare(&self, name: &str) -> Result<(), TailscaleError> {
        self.run(&["drive", "unshare", name]).map(|_| ())
    }

    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError> {
        let output = self.run(&["drive", "list"])?;
        parse_drive_list(&output)
    }

    fn whois(&self, addr: &str) -> Result<WhoisIdentity, TailscaleError> {
        let output = self.run(&["whois", "--json", addr])?;
        parse_whois_json(&output)
    }

    fn get_serve_config(&self) -> Result<ServeConfigSnapshot, TailscaleError> {
        let (status, headers, body) = localapi_http("GET", "/localapi/v0/serve-config", &[], &[])?;
        if status == 403 {
            return Err(TailscaleError::CommandFailed {
                command: "serve-config".into(),
                message: "serve config denied".into(),
            });
        }
        if status != 200 {
            return Err(TailscaleError::CommandFailed {
                command: "serve-config".into(),
                message: format!("HTTP {status}: {}", String::from_utf8_lossy(&body).trim()),
            });
        }
        let config: serde_json::Value = serde_json::from_slice(&body).map_err(|err| {
            TailscaleError::InvalidOutput(format!("invalid ServeConfig JSON: {err}"))
        })?;
        if !config.is_object() {
            return Err(TailscaleError::InvalidOutput(
                "ServeConfig is not a JSON object".into(),
            ));
        }
        let etag = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("etag"))
            .map(|(_, value)| value.clone());
        Ok(ServeConfigSnapshot { config, etag })
    }

    fn set_serve_config(
        &self,
        config: &serde_json::Value,
        if_match: Option<&str>,
    ) -> Result<(), TailscaleError> {
        let body = serde_json::to_vec(config).map_err(|err| {
            TailscaleError::InvalidInput(format!("could not encode ServeConfig: {err}"))
        })?;
        let mut headers = vec![("Content-Type", "application/json")];
        if let Some(etag) = if_match {
            headers.push(("If-Match", etag));
        }
        let (status, _, response_body) =
            localapi_http("POST", "/localapi/v0/serve-config", &headers, &body)?;
        match status {
            200 => Ok(()),
            412 => Err(TailscaleError::PreconditionFailed(
                "If-Match ETag did not match".into(),
            )),
            403 => Err(TailscaleError::CommandFailed {
                command: "serve-config".into(),
                message: "serve config denied".into(),
            }),
            _ => Err(TailscaleError::CommandFailed {
                command: "serve-config".into(),
                message: format!(
                    "HTTP {status}: {}",
                    String::from_utf8_lossy(&response_body).trim()
                ),
            }),
        }
    }
}

#[cfg(unix)]
fn tailscale_socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("TAILCLOUD_TAILSCALE_SOCKET") {
        return Some(PathBuf::from(path));
    }
    [
        "/var/run/tailscale/tailscaled.sock",
        "/run/tailscale/tailscaled.sock",
        "/var/run/tailscaled.socket",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|path| path.exists())
}

/// Tailscale's default LocalAPI named pipe on Windows. Only administrators
/// (and LocalSystem) may create a pipe under the ProtectedPrefix, so clients
/// can trust that the service answering there is tailscaled. The pipe DACL
/// grants local users read/write access; tailscaled performs its own LocalAPI
/// authorization on top.
///
/// Source: tailscale/tailscale `paths/paths.go` (`WindowsProtectedPipePrefix`
/// and `DefaultTailscaledSocket`, commit
/// b3c6c81757947c70eb17104a2c5403dfbf3580a5) and
/// `safesocket/pipe_windows.go` (`windowsSDDL`) in the same repository.
#[cfg(windows)]
pub const DEFAULT_TAILSCALE_PIPE: &str =
    r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled";

/// Windows LocalAPI pipe path. Tests can override it with
/// `TAILCLOUD_TAILSCALE_PIPE` (or `TAILCLOUD_TAILSCALE_SOCKET`, mirroring the
/// Unix override); the default stays separate.
#[cfg(windows)]
fn tailscale_pipe_path() -> PathBuf {
    if let Some(path) = std::env::var_os("TAILCLOUD_TAILSCALE_PIPE") {
        return PathBuf::from(path);
    }
    if let Some(path) = std::env::var_os("TAILCLOUD_TAILSCALE_SOCKET") {
        return PathBuf::from(path);
    }
    PathBuf::from(DEFAULT_TAILSCALE_PIPE)
}

type LocalApiHttpResponse = (u16, Vec<(String, String)>, Vec<u8>);

/// Shared HTTP/1.1-over-IPC request framing for the LocalAPI transport.
fn build_localapi_request(
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    let mut bytes = request.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn localapi_http(
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<LocalApiHttpResponse, TailscaleError> {
    let request = build_localapi_request(method, path, headers, body);
    let response = localapi_roundtrip(&request)?;
    parse_localapi_response(&response)
}

#[cfg(unix)]
fn localapi_roundtrip(request: &[u8]) -> Result<Vec<u8>, TailscaleError> {
    use std::os::unix::net::UnixStream;

    let socket = tailscale_socket_path().ok_or(TailscaleError::NotRunning)?;
    let mut stream = UnixStream::connect(&socket).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound
        | std::io::ErrorKind::ConnectionRefused
        | std::io::ErrorKind::ConnectionReset
        | std::io::ErrorKind::BrokenPipe => TailscaleError::NotRunning,
        std::io::ErrorKind::PermissionDenied => TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: format!("cannot access {}: {err}", socket.display()),
        },
        _ => TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: err.to_string(),
        },
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    stream
        .write_all(request)
        .and_then(|_| stream.flush())
        .map_err(|err| TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: err.to_string(),
        })?;

    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|err| TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: err.to_string(),
        })?;
    Ok(response)
}

#[cfg(windows)]
fn map_windows_pipe_error(err: std::io::Error, pipe: &Path) -> TailscaleError {
    use std::io::ErrorKind;
    let raw = err.raw_os_error();
    // ERROR_FILE_NOT_FOUND (2), ERROR_PATH_NOT_FOUND (3), ERROR_BROKEN_PIPE
    // (109), ERROR_PIPE_BUSY (231), ERROR_NO_DATA (232) and
    // ERROR_PIPE_NOT_CONNECTED (233) all mean no usable tailscaled pipe.
    let not_running = matches!(
        err.kind(),
        ErrorKind::NotFound
            | ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof
    ) || matches!(
        raw,
        Some(2) | Some(3) | Some(109) | Some(231) | Some(232) | Some(233)
    );
    if not_running {
        return TailscaleError::NotRunning;
    }
    // ERROR_ACCESS_DENIED (5)
    if err.kind() == ErrorKind::PermissionDenied || raw == Some(5) {
        return TailscaleError::CommandFailed {
            command: "serve-config".into(),
            message: format!("cannot access {}: {err}", pipe.display()),
        };
    }
    TailscaleError::CommandFailed {
        command: "serve-config".into(),
        message: err.to_string(),
    }
}

#[cfg(windows)]
fn localapi_roundtrip(request: &[u8]) -> Result<Vec<u8>, TailscaleError> {
    use std::os::windows::fs::OpenOptionsExt;

    // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION (0x0011_0000) lets
    // tailscaled identify the caller with ImpersonateNamedPipeClient before
    // reading the request. Without it, Windows treats the pipe client as
    // anonymous and tailscaled answers 401 for ServeConfig calls.
    const SECURITY_SQOS_IDENTIFICATION: u32 = 0x0011_0000;
    let pipe = tailscale_pipe_path();
    let mut stream = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(SECURITY_SQOS_IDENTIFICATION)
        .open(&pipe)
        .map_err(|err| map_windows_pipe_error(err, &pipe))?;
    // Named pipe handles are not buffered; write_all issues WriteFile directly.
    stream
        .write_all(request)
        .map_err(|err| map_windows_pipe_error(err, &pipe))?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|err| map_windows_pipe_error(err, &pipe))?;
    Ok(response)
}

#[cfg(not(any(unix, windows)))]
fn localapi_roundtrip(_request: &[u8]) -> Result<Vec<u8>, TailscaleError> {
    Err(TailscaleError::UnsupportedPlatform(
        "no LocalAPI transport for this OS".into(),
    ))
}

fn parse_localapi_response(response: &[u8]) -> Result<LocalApiHttpResponse, TailscaleError> {
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| {
            TailscaleError::InvalidOutput("LocalAPI response has no header end".into())
        })?;
    let head = String::from_utf8_lossy(&response[..split]);
    let body = response[split + 4..].to_vec();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or_else(|| {
        TailscaleError::InvalidOutput("LocalAPI response has no status line".into())
    })?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| {
            TailscaleError::InvalidOutput(format!("bad LocalAPI status line: {status_line}"))
        })?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    Ok((status, headers, body))
}

fn is_not_running(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("failed to connect to local tailscaled")
        || lower.contains("doesn't appear to be running")
        || lower.contains("tailscale is stopped")
        || lower.contains("tailscaled is not running")
}

/// Parses `tailscale status --json` into the fields TailCloud needs.
pub fn parse_status_json(json: &str) -> Result<TailscaleStatus, TailscaleError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|err| TailscaleError::InvalidOutput(format!("invalid status JSON: {err}")))?;

    let version = value
        .get("Version")
        .and_then(serde_json::Value::as_str)
        .filter(|version| !version.is_empty())
        .ok_or_else(|| TailscaleError::InvalidOutput("status JSON has no Version".into()))?
        .to_string();

    // A stopped daemon can still return a cached Self object; BackendState is
    // the authoritative running check when the field is present.
    if let Some(backend_state) = value
        .get("BackendState")
        .and_then(serde_json::Value::as_str)
        .filter(|state| !state.is_empty())
    {
        if backend_state != "Running" {
            return Err(TailscaleError::NotRunning);
        }
    }

    let self_node = value
        .get("Self")
        .filter(|node| node.is_object())
        .ok_or(TailscaleError::NotRunning)?;

    let dns_name = self_node
        .get("DNSName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    if dns_name.is_empty() {
        return Err(TailscaleError::NotRunning);
    }

    let tailnet_name = value
        .get("CurrentTailnet")
        .and_then(|tailnet| tailnet.get("Name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let magic_dns_suffix = value
        .get("CurrentTailnet")
        .and_then(|tailnet| tailnet.get("MagicDNSSuffix"))
        .and_then(serde_json::Value::as_str)
        .filter(|suffix| !suffix.is_empty())
        .map(str::to_string);

    let mut tailscale_ips = string_array(self_node.get("TailscaleIPs"));
    if tailscale_ips.is_empty() {
        tailscale_ips = string_array(value.get("TailscaleIPs"));
    }

    let cap_map = self_node
        .get("CapMap")
        .and_then(serde_json::Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();

    let self_id = self_node
        .get("ID")
        .or_else(|| self_node.get("StableID"))
        .and_then(scalar_to_string);
    let host_name = self_node
        .get("HostName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let self_user_id = self_node.get("UserID").and_then(scalar_to_string);

    let users = parse_users(value.get("User"));
    let peers = parse_peers(value.get("Peer"));

    Ok(TailscaleStatus {
        version,
        tailnet_name,
        magic_dns_suffix,
        self_id,
        host_name,
        dns_name,
        tailscale_ips,
        self_user_id,
        cap_map,
        peers,
        users,
    })
}

fn parse_users(value: Option<&serde_json::Value>) -> BTreeMap<String, UserProfile> {
    let mut users = BTreeMap::new();
    let Some(map) = value.and_then(serde_json::Value::as_object) else {
        return users;
    };
    for (key, raw) in map {
        let Some(object) = raw.as_object() else {
            continue;
        };
        let login_name = ["LoginName", "Name"]
            .into_iter()
            .find_map(|field| object.get(field).and_then(serde_json::Value::as_str))
            .filter(|name| !name.is_empty());
        let Some(login_name) = login_name else {
            continue;
        };
        let display_name = object
            .get("DisplayName")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_string);
        users.insert(
            key.clone(),
            UserProfile {
                id: key.clone(),
                login_name: login_name.to_string(),
                display_name,
            },
        );
    }
    users
}

fn parse_peers(value: Option<&serde_json::Value>) -> Vec<PeerInfo> {
    let mut peers = Vec::new();
    let Some(map) = value.and_then(serde_json::Value::as_object) else {
        return peers;
    };
    for raw in map.values() {
        let Some(object) = raw.as_object() else {
            continue;
        };
        let dns_name = object
            .get("DNSName")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let tailscale_ips = string_array(object.get("TailscaleIPs"));
        // Ignore peers without a usable MagicDNS name and Tailscale IP.
        if dns_name.is_empty() || tailscale_ips.is_empty() {
            continue;
        }
        let id = object
            .get("ID")
            .or_else(|| object.get("NodeID"))
            .and_then(scalar_to_string);
        let host_name = object
            .get("HostName")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let online = object
            .get("Online")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let last_seen = object
            .get("LastSeen")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let user_id = object.get("UserID").and_then(scalar_to_string);
        let mut tags = string_array(object.get("Tags"));
        tags.retain(|tag| !tag.is_empty());
        peers.push(PeerInfo {
            id,
            host_name,
            dns_name,
            tailscale_ips,
            online,
            last_seen,
            user_id,
            tags,
        });
    }
    peers
}

fn string_array(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Parses `tailscale whois --json`.
///
/// Tailscale 1.104 returns `UserProfile.LoginName`; older versions and the
/// LocalAPI may use `User.LoginName` or `User.Name`. All are accepted.
pub fn parse_whois_json(json: &str) -> Result<WhoisIdentity, TailscaleError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|err| TailscaleError::InvalidOutput(format!("invalid whois JSON: {err}")))?;

    let profile = value
        .get("UserProfile")
        .filter(|profile| profile.is_object())
        .or_else(|| value.get("User").filter(|profile| profile.is_object()))
        .ok_or_else(|| TailscaleError::WhoIsNoUser("whois response has no user profile".into()))?;

    let login_name = ["LoginName", "Name"]
        .into_iter()
        .find_map(|key| profile.get(key).and_then(serde_json::Value::as_str))
        .filter(|name| !name.is_empty())
        .ok_or_else(|| TailscaleError::WhoIsNoUser("whois profile has no login name".into()))?
        .to_string();

    let display_name = ["DisplayName", "Name"]
        .into_iter()
        .find_map(|key| profile.get(key).and_then(serde_json::Value::as_str))
        .filter(|name| !name.is_empty())
        .map(str::to_string);

    let node = value.get("Node");
    let node_name = node
        .and_then(|node| node.get("ComputedName").or_else(|| node.get("Name")))
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    let node_id = node
        .and_then(|node| node.get("StableID").or_else(|| node.get("ID")))
        .and_then(scalar_to_string);
    let mut node_tags = string_array(node.and_then(|node| node.get("Tags")));
    node_tags.retain(|tag| !tag.is_empty());
    let node_user = node
        .and_then(|node| node.get("User"))
        .and_then(scalar_to_string);
    let user_id = profile.get("ID").and_then(scalar_to_string).or(node_user);

    Ok(WhoisIdentity {
        login_name,
        display_name,
        node_name,
        node_id,
        node_tags,
        user_id,
    })
}

fn scalar_to_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Parses the `tailscale drive list` text table (`name  path  as`).
///
/// The CLI has no `--json` flag. The table is tab-aligned, so column starts
/// are read from the header line and each row is sliced at those offsets;
/// this keeps spaces inside share names and paths intact. An empty list is
/// just the header and separator lines.
pub fn parse_drive_list(text: &str) -> Result<Vec<DriveShare>, TailscaleError> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .collect();

    let header_index = lines
        .iter()
        .position(|line| {
            let mut parts = line.split_whitespace();
            parts.next() == Some("name")
                && parts.next() == Some("path")
                && parts.next() == Some("as")
        })
        .ok_or_else(|| TailscaleError::InvalidOutput("drive list has no header".into()))?;

    let header = lines[header_index];
    let name_start = header
        .find("name")
        .ok_or_else(|| TailscaleError::InvalidOutput("drive list header has no name".into()))?;
    let path_start = header
        .find("path")
        .ok_or_else(|| TailscaleError::InvalidOutput("drive list header has no path".into()))?;
    let as_start = header
        .find("as")
        .ok_or_else(|| TailscaleError::InvalidOutput("drive list header has no as".into()))?;
    if !(name_start < path_start && path_start < as_start) {
        return Err(TailscaleError::InvalidOutput(
            "drive list header columns are out of order".into(),
        ));
    }

    let mut shares = Vec::new();
    for line in &lines[header_index + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().all(|ch| ch == '-' || ch.is_whitespace()) {
            continue;
        }
        let (Some(name), Some(path), Some(as_user)) = (
            line.get(..path_start),
            line.get(path_start..as_start),
            line.get(as_start..),
        ) else {
            return Err(TailscaleError::InvalidOutput(format!(
                "unexpected drive list row: {line}"
            )));
        };
        let (name, path, as_user) = (name.trim(), path.trim(), as_user.trim());
        if name.is_empty() || path.is_empty() {
            return Err(TailscaleError::InvalidOutput(format!(
                "drive list row is missing a column: {line}"
            )));
        }
        shares.push(DriveShare {
            name: name.to_string(),
            path: PathBuf::from(path),
            as_user: as_user.to_string(),
        });
    }
    Ok(shares)
}

/// Parses a Tailscale version like `1.104.7` or `v1.104.7-t...`.
pub fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// True when `version` is at least `minimum`.
pub fn version_at_least(version: &str, minimum: (u64, u64, u64)) -> bool {
    parse_version(version).is_some_and(|parsed| parsed >= minimum)
}

/// Evaluates Taildrive readiness from a connected status snapshot.
///
/// CapMap keys are checked for presence, not truthiness: `tailscale status
/// --json` reports granted attributes as `null`.
pub fn evaluate_readiness(status: &TailscaleStatus) -> Readiness {
    let version_supported = version_at_least(&status.version, MIN_TAILSCALE_VERSION);
    let mut missing_attrs = Vec::new();
    if !status.cap_map.contains_key(DRIVE_SHARE_ATTR) {
        missing_attrs.push(DRIVE_SHARE_ATTR.to_string());
    }
    if !status.cap_map.contains_key(DRIVE_ACCESS_ATTR) {
        missing_attrs.push(DRIVE_ACCESS_ATTR.to_string());
    }
    if version_supported && missing_attrs.is_empty() {
        Readiness::Ready {
            version: status.version.clone(),
        }
    } else {
        Readiness::PolicyRequired(PolicyRequirement {
            version: status.version.clone(),
            version_supported,
            missing_attrs,
        })
    }
}

/// Checks Tailscale availability and Taildrive readiness through the adapter.
pub fn check_readiness(adapter: &dyn TailscaleAdapter) -> Readiness {
    match adapter.status() {
        Ok(status) => evaluate_readiness(&status),
        Err(TailscaleError::NotFound) => Readiness::Unavailable {
            availability: TailscaleAvailability::Missing,
        },
        Err(TailscaleError::NotRunning) => Readiness::Unavailable {
            availability: TailscaleAvailability::NotRunning,
        },
        Err(err) => Readiness::Unavailable {
            availability: TailscaleAvailability::Failed(err.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn tailscale_command_preserves_binary_and_argument_order() {
        let command = tailscale_command(
            Path::new("tailscale-test-bin"),
            &["status", "--json", "--peer"],
        );
        assert_eq!(command.get_program(), OsStr::new("tailscale-test-bin"));
        let args: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(
            args,
            vec![
                OsStr::new("status"),
                OsStr::new("--json"),
                OsStr::new("--peer"),
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_tailscale_command_uses_create_no_window() {
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
        assert_eq!(tailscale_creation_flags(), CREATE_NO_WINDOW);
        let command = tailscale_command(Path::new("tailscale"), &["status", "--json"]);
        assert_eq!(command.get_program(), OsStr::new("tailscale"));
    }

    #[test]
    fn localapi_request_framing_covers_get_and_if_match_post() {
        let get = build_localapi_request("GET", "/localapi/v0/serve-config", &[], &[]);
        assert_eq!(
            String::from_utf8(get).unwrap(),
            "GET /localapi/v0/serve-config HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\n\r\n"
        );

        let body = br#"{"TCP":{}}"#;
        let post = build_localapi_request(
            "POST",
            "/localapi/v0/serve-config",
            &[
                ("Content-Type", "application/json"),
                ("If-Match", "\"etag-1\""),
            ],
            body,
        );
        let text = String::from_utf8(post).unwrap();
        assert!(text.starts_with("POST /localapi/v0/serve-config HTTP/1.1\r\n"));
        assert!(text.contains("Host: local-tailscaled.sock\r\n"));
        assert!(text.contains("Connection: close\r\n"));
        assert!(text.contains("Content-Type: application/json\r\n"));
        assert!(text.contains("If-Match: \"etag-1\"\r\n"));
        assert!(text.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(text.ends_with("\r\n\r\n{\"TCP\":{}}"));
    }

    #[test]
    fn localapi_response_parsing_keeps_status_headers_and_body() {
        let response =
            b"HTTP/1.1 200 OK\r\nETag: \"etag-7\"\r\nContent-Type: application/json\r\n\r\n{}\n";
        let (status, headers, body) = parse_localapi_response(response).unwrap();
        assert_eq!(status, 200);
        assert!(headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("etag") && value == "\"etag-7\""));
        assert_eq!(body, b"{}\n");

        assert!(matches!(
            parse_localapi_response(b"no header terminator"),
            Err(TailscaleError::InvalidOutput(_))
        ));
        assert!(matches!(
            parse_localapi_response(b"HTTP/1.1 nope\r\n\r\n"),
            Err(TailscaleError::InvalidOutput(_))
        ));
    }

    #[test]
    fn unsupported_platform_error_is_clear() {
        let error = TailscaleError::UnsupportedPlatform("no LocalAPI transport for this OS".into());
        let text = error.to_string();
        assert!(text.contains("not available on this platform"));
        assert!(text.contains("no LocalAPI transport for this OS"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_errors_map_to_not_running_or_access_denied() {
        let pipe = Path::new(DEFAULT_TAILSCALE_PIPE);
        assert_eq!(
            map_windows_pipe_error(std::io::Error::from_raw_os_error(2), pipe),
            TailscaleError::NotRunning
        );
        assert_eq!(
            map_windows_pipe_error(std::io::Error::from_raw_os_error(231), pipe),
            TailscaleError::NotRunning
        );
        assert_eq!(
            map_windows_pipe_error(std::io::Error::from_raw_os_error(232), pipe),
            TailscaleError::NotRunning
        );
        match map_windows_pipe_error(std::io::Error::from_raw_os_error(5), pipe) {
            TailscaleError::CommandFailed { message, .. } => {
                assert!(message.contains("cannot access"));
                assert!(message.contains(DEFAULT_TAILSCALE_PIPE));
            }
            other => panic!("expected CommandFailed, got {other:?}"),
        }
    }
}
