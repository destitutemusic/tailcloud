//! Client-side Link Request transport to a Host's 47800 app service.
//!
//! The Client sends requests to `http://<host.magicDnsName>:47800` over the
//! Tailnet; the Host's 47800 gate authenticates the caller with `whois`. This
//! module only maps those three routes and their errors — it adds no Host
//! routes and never falls back to fixture/default policies.

use std::fmt;
use std::time::Duration;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

use crate::service::HOST_SERVICE_PORT;
use crate::store::LinkRequestPolicy;
use crate::taildrive::encode_segment;

pub const DEFAULT_LINK_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct LinkRequestClientConfig {
    pub base_url: String,
    pub timeout: Duration,
}

impl LinkRequestClientConfig {
    /// Configures the Host app service URL from the Host's MagicDNS name.
    pub fn for_host(
        magic_dns_name: &str,
        timeout: Duration,
    ) -> Result<Self, LinkRequestClientError> {
        let host = magic_dns_name.trim().trim_end_matches('.');
        if host.is_empty()
            || host.contains('/')
            || host.contains(' ')
            || host.contains('\0')
            || host.contains(':')
        {
            return Err(LinkRequestClientError::InvalidRequest(
                "The Host's MagicDNS name is missing or invalid.".to_string(),
            ));
        }
        Ok(Self {
            base_url: format!("http://{host}:{HOST_SERVICE_PORT}"),
            timeout,
        })
    }

    /// Loopback/stub configuration with an explicit base URL.
    pub fn with_base_url(base_url: impl Into<String>, timeout: Duration) -> Self {
        Self {
            base_url: base_url.into(),
            timeout,
        }
    }
}

#[derive(Debug)]
pub enum LinkRequestClientError {
    /// 403: the caller is not a member device of this Tailnet, or whois failed.
    Forbidden,
    /// 404: the Shared Folder id is unknown or was removed.
    NotFound,
    /// 400/network-local validation: malformed target or request.
    InvalidRequest(String),
    /// Connection refused/timeout/transport or 5xx failure.
    HostOffline(String),
    /// Unexpected Host error status.
    HostError(String),
    /// Malformed JSON/unexpected response shape.
    InvalidResponse(String),
}

impl fmt::Display for LinkRequestClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Forbidden => write!(f, "only Tailnet members can request links from this Host"),
            Self::NotFound => write!(f, "this Shared Folder is unavailable for Link Requests"),
            Self::InvalidRequest(message) => write!(f, "{message}"),
            Self::HostOffline(message) => write!(f, "the Host is offline: {message}"),
            Self::HostError(message) => write!(f, "the Host returned an error: {message}"),
            Self::InvalidResponse(message) => write!(f, "invalid Host response: {message}"),
        }
    }
}

impl std::error::Error for LinkRequestClientError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRequestShareLink {
    pub token: String,
    pub path: String,
    pub kind: String,
    pub shared_folder_id: String,
    pub target: String,
    pub expiry_days: Option<u32>,
    pub status: String,
    pub expires_at: Option<String>,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientLinkRequest {
    pub id: String,
    pub shared_folder_id: String,
    pub target: String,
    pub kind: String,
    pub expiry_days: Option<u32>,
    pub password_set: bool,
    pub status: String,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub requested_by: String,
    pub share_link: LinkRequestShareLink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRequestResult {
    pub granted: bool,
    pub request: Option<ClientLinkRequest>,
    pub reason: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRequestSubmission {
    pub shared_folder_id: String,
    pub target: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiry_days: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSubmitResponse {
    granted: bool,
    #[serde(default)]
    request: Option<ClientLinkRequest>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRequestList {
    requests: Vec<ClientLinkRequest>,
}

/// Validates a `/`-separated path relative to the Shared Folder root. The
/// share root itself is not a valid target; `.`/`..`, absolute paths and
/// separators inside a segment are rejected.
pub fn validate_link_request_target(target: &str) -> Result<(), LinkRequestClientError> {
    if target.is_empty()
        || target.starts_with('/')
        || target.starts_with('\\')
        || target.contains('\0')
        || target.contains('\\')
    {
        return Err(LinkRequestClientError::InvalidRequest(
            "The target must be a relative path inside the Shared Folder.".to_string(),
        ));
    }
    for segment in target.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(LinkRequestClientError::InvalidRequest(
                "The target must not contain empty, . or .. segments.".to_string(),
            ));
        }
    }
    Ok(())
}

/// Extracts the literal `<share>` segment from a Taildrive path shaped
/// `/<tailnet>/<machine>/<share>/…`. The returned share name is decoded
/// literally and never sanitised or lowercased; it is the Host's
/// `sharedFolderId`.
pub fn shared_folder_id_from_taildrive_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let mut parts = rest.split('/');
    let tailnet = parts.next()?;
    let machine = parts.next()?;
    let share_raw = parts.next()?;
    if tailnet.is_empty() || machine.is_empty() || share_raw.is_empty() {
        return None;
    }
    let share = percent_decode_str(share_raw)
        .decode_utf8()
        .ok()?
        .into_owned();
    if share.is_empty()
        || share == "."
        || share == ".."
        || share.contains('/')
        || share.contains('\\')
        || share.contains('\0')
    {
        return None;
    }
    Some(share)
}

pub struct LinkRequestClient {
    config: LinkRequestClientConfig,
    agent: ureq::Agent,
}

impl LinkRequestClient {
    pub fn new(config: LinkRequestClientConfig) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(config.timeout))
            .http_status_as_error(false)
            .proxy(None)
            .build()
            .into();
        Self { config, agent }
    }

    fn base_url(&self) -> &str {
        self.config.base_url.trim_end_matches('/')
    }

    fn policy_url(&self, shared_folder_id: &str) -> String {
        format!(
            "{}/tailcloud/v1/link-requests/policy/{}",
            self.base_url(),
            encode_segment(shared_folder_id)
        )
    }

    fn requests_url(&self) -> String {
        format!("{}/tailcloud/v1/link-requests", self.base_url())
    }

    fn map_status(&self, status: u16, body: &[u8]) -> Option<LinkRequestClientError> {
        match status {
            200 => None,
            403 => Some(LinkRequestClientError::Forbidden),
            404 => Some(LinkRequestClientError::NotFound),
            400 => Some(LinkRequestClientError::InvalidRequest(
                body_error_code(body)
                    .map(|code| format!("The Host rejected that Link Request ({code})."))
                    .unwrap_or_else(|| "The Host rejected that Link Request.".to_string()),
            )),
            500..=599 => Some(LinkRequestClientError::HostError(format!("HTTP {status}"))),
            other => Some(LinkRequestClientError::InvalidResponse(format!(
                "unexpected HTTP {other}"
            ))),
        }
    }

    fn read_body(
        response: &mut ureq::http::Response<ureq::Body>,
    ) -> Result<Vec<u8>, LinkRequestClientError> {
        response
            .body_mut()
            .read_to_vec()
            .map_err(|err| LinkRequestClientError::HostOffline(err.to_string()))
    }

    pub fn get_policy(
        &self,
        shared_folder_id: &str,
    ) -> Result<LinkRequestPolicy, LinkRequestClientError> {
        if shared_folder_id.is_empty() {
            return Err(LinkRequestClientError::InvalidRequest(
                "The Shared Folder id is empty.".to_string(),
            ));
        }
        let url = self.policy_url(shared_folder_id);
        let mut response = self
            .agent
            .get(&url)
            .call()
            .map_err(|err| LinkRequestClientError::HostOffline(err.to_string()))?;
        let status = response.status().as_u16();
        let body = Self::read_body(&mut response)?;
        if let Some(err) = self.map_status(status, &body) {
            return Err(err);
        }
        serde_json::from_slice::<LinkRequestPolicy>(&body)
            .map_err(|err| LinkRequestClientError::InvalidResponse(err.to_string()))
    }

    pub fn submit(
        &self,
        submission: &LinkRequestSubmission,
    ) -> Result<LinkRequestResult, LinkRequestClientError> {
        if submission.shared_folder_id.is_empty() {
            return Err(LinkRequestClientError::InvalidRequest(
                "The Shared Folder id is empty.".to_string(),
            ));
        }
        validate_link_request_target(&submission.target)?;
        if submission.expiry_days == Some(0) {
            return Err(LinkRequestClientError::InvalidRequest(
                "Expiry must be at least one day or Never.".to_string(),
            ));
        }
        let body = serde_json::to_string(submission)
            .map_err(|err| LinkRequestClientError::InvalidRequest(err.to_string()))?;
        let url = self.requests_url();
        let mut response = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(|err| LinkRequestClientError::HostOffline(err.to_string()))?;
        let status = response.status().as_u16();
        let response_body = Self::read_body(&mut response)?;
        if let Some(err) = self.map_status(status, &response_body) {
            return Err(err);
        }
        let raw: RawSubmitResponse = serde_json::from_slice(&response_body)
            .map_err(|err| LinkRequestClientError::InvalidResponse(err.to_string()))?;
        Ok(LinkRequestResult {
            granted: raw.granted,
            request: raw.request,
            reason: raw.reason,
            message: raw.message,
        })
    }

    pub fn list_requests(&self) -> Result<Vec<ClientLinkRequest>, LinkRequestClientError> {
        let url = self.requests_url();
        let mut response = self
            .agent
            .get(&url)
            .call()
            .map_err(|err| LinkRequestClientError::HostOffline(err.to_string()))?;
        let status = response.status().as_u16();
        let body = Self::read_body(&mut response)?;
        if let Some(err) = self.map_status(status, &body) {
            return Err(err);
        }
        let raw: RawRequestList = serde_json::from_slice(&body)
            .map_err(|err| LinkRequestClientError::InvalidResponse(err.to_string()))?;
        Ok(raw.requests)
    }
}

fn body_error_code(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
}
