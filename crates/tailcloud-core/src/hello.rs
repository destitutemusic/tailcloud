//! The six-field hello payload shared by `GET /tailcloud/v1/hello` (desktop
//! Host) and `POST /tailcloud/v1/hello` (Host -> mobile listener).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::tailscale::TailscaleStatus;

pub const APP_ID: &str = "app.tailcloud";
pub const HELLO_PROTOCOL_VERSION: u32 = 1;
pub const ROLE_HOST: &str = "host";
pub const HELLO_PATH: &str = "/tailcloud/v1/hello";

/// Exactly six fields; JSON is camelCase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HelloPayload {
    pub app_id: String,
    pub protocol_version: u32,
    pub role: String,
    pub display_name: String,
    pub node_id: String,
    pub magic_dns_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelloError {
    Invalid(String),
    Json(String),
}

impl fmt::Display for HelloError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "invalid hello payload: {message}"),
            Self::Json(message) => write!(f, "invalid hello JSON: {message}"),
        }
    }
}

impl std::error::Error for HelloError {}

impl HelloPayload {
    /// Builds the Host hello payload from the local Tailscale node identity.
    pub fn from_status(status: &TailscaleStatus) -> Result<Self, HelloError> {
        let node_id = status
            .self_id
            .clone()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| HelloError::Invalid("Tailscale status has no Self.ID".into()))?;
        let display_name = if status.host_name.trim().is_empty() {
            status.dns_name.trim_end_matches('.').to_string()
        } else {
            status.host_name.clone()
        };
        if display_name.is_empty() {
            return Err(HelloError::Invalid(
                "Tailscale status has no Self.HostName".into(),
            ));
        }
        let magic_dns_name = status.dns_name.trim_end_matches('.').to_string();
        if magic_dns_name.is_empty() {
            return Err(HelloError::Invalid(
                "Tailscale status has no Self.DNSName".into(),
            ));
        }
        Ok(Self::for_host(display_name, node_id, magic_dns_name))
    }

    pub fn for_host(
        display_name: impl Into<String>,
        node_id: impl Into<String>,
        magic_dns_name: impl Into<String>,
    ) -> Self {
        Self {
            app_id: APP_ID.to_string(),
            protocol_version: HELLO_PROTOCOL_VERSION,
            role: ROLE_HOST.to_string(),
            display_name: display_name.into(),
            node_id: node_id.into(),
            magic_dns_name: magic_dns_name.into().trim_end_matches('.').to_string(),
        }
    }

    /// Validates an incoming Host hello: app id, protocol version, host role
    /// and non-empty identity fields.
    pub fn validate_host(&self) -> Result<(), HelloError> {
        if self.app_id != APP_ID {
            return Err(HelloError::Invalid("unknown app id".into()));
        }
        if self.protocol_version != HELLO_PROTOCOL_VERSION {
            return Err(HelloError::Invalid("unsupported protocol version".into()));
        }
        if self.role != ROLE_HOST {
            return Err(HelloError::Invalid("role is not host".into()));
        }
        if self.display_name.trim().is_empty() {
            return Err(HelloError::Invalid("display name is empty".into()));
        }
        if self.node_id.trim().is_empty() {
            return Err(HelloError::Invalid("node id is empty".into()));
        }
        if self.magic_dns_name.trim().is_empty() {
            return Err(HelloError::Invalid("MagicDNS name is empty".into()));
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, HelloError> {
        serde_json::to_string(self).map_err(|err| HelloError::Json(err.to_string()))
    }

    /// Parses and validates a Host hello JSON payload.
    pub fn from_json(json: &str) -> Result<Self, HelloError> {
        let payload: Self =
            serde_json::from_str(json).map_err(|err| HelloError::Json(err.to_string()))?;
        payload.validate_host()?;
        Ok(payload)
    }

    /// MagicDNS name without a trailing dot, as sent in the payload.
    pub fn normalized_magic_dns_name(&self) -> String {
        self.magic_dns_name.trim_end_matches('.').to_string()
    }
}
