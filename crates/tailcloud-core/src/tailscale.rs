//! Tailscale adapter.
//!
//! Wraps the local Tailscale CLI and LocalAPI: read-only `status` and `whois`,
//! `drive share`/`unshare`/`list`, and read-modify-write of the Funnel mounts
//! in ServeConfig (added in a later ticket).

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
        }
    }
}

impl std::error::Error for TailscaleError {}

/// Parsed, normalised result of `tailscale status --json`.
#[derive(Debug, Clone, PartialEq)]
pub struct TailscaleStatus {
    pub version: String,
    pub tailnet_name: String,
    pub dns_name: String,
    pub tailscale_ips: Vec<String>,
    pub cap_map: BTreeMap<String, serde_json::Value>,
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
}

/// All Tailscale access the app needs, injected as a trait in tests.
pub trait TailscaleAdapter: Send + Sync {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError>;
    fn drive_share(&self, name: &str, path: &Path) -> Result<(), TailscaleError>;
    fn drive_unshare(&self, name: &str) -> Result<(), TailscaleError>;
    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError>;
    fn whois(&self, addr: &str) -> Result<WhoisIdentity, TailscaleError>;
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
        let output: Output = match Command::new(&self.binary).args(args).output() {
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

    Ok(TailscaleStatus {
        version,
        tailnet_name,
        dns_name,
        tailscale_ips,
        cap_map,
    })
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

    Ok(WhoisIdentity {
        login_name,
        display_name,
        node_name,
        node_id,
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
