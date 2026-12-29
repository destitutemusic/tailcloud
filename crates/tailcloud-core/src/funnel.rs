//! Tailscale Funnel management for public Share Links.
//!
//! Picks the first usable port in 443 → 8443 → 10000 (free or already
//! TailCloud's), skipping Serve-private handlers and other apps' Funnel
//! mounts, remembers the choice, and reconciles the loopback link-server
//! mount in `tailscaled`'s ServeConfig with ETag/If-Match. It never runs a
//! reset command and never touches Serve-private handlers on other ports.

use std::fmt;

use serde_json::{json, Map, Value};

use crate::clock::Clock;
use crate::store::{Store, StoreError};
use crate::tailscale::{TailscaleAdapter, TailscaleError, TailscaleStatus};

/// Port order for Funnel mounts.
pub const FUNNEL_PORTS: [u16; 3] = [443, 8443, 10000];

pub const SETTING_FUNNEL_PORT: &str = "funnel_port";
pub const SETTING_FUNNEL_LINK_PORT: &str = "funnel_link_port";
pub const SETTING_FUNNEL_HOSTNAME: &str = "funnel_hostname";

const MAX_CONFIG_WRITE_ATTEMPTS: usize = 3;

#[derive(Debug)]
pub enum FunnelError {
    Tailscale(TailscaleError),
    Store(StoreError),
    NoHostName,
    AllPortsTaken {
        link_port: u16,
    },
    ApprovalRequired {
        funnel_port: u16,
        link_port: u16,
        command: String,
    },
}

impl fmt::Display for FunnelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tailscale(err) => write!(f, "{err}"),
            Self::Store(err) => write!(f, "{err}"),
            Self::NoHostName => write!(f, "Tailscale status has no MagicDNS host name"),
            Self::AllPortsTaken { .. } => {
                write!(f, "ports 443, 8443 and 10000 are all in use")
            }
            Self::ApprovalRequired { funnel_port, .. } => {
                write!(f, "Funnel approval is needed for port {funnel_port}")
            }
        }
    }
}

impl std::error::Error for FunnelError {}

impl From<TailscaleError> for FunnelError {
    fn from(value: TailscaleError) -> Self {
        Self::Tailscale(value)
    }
}

impl From<StoreError> for FunnelError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

/// The exact, explicit Funnel command shown in the guided approval step.
/// Always names the chosen port with `--https=` and the loopback link server;
/// never emits a bare command or any reset command.
pub fn funnel_command(funnel_port: u16, link_port: u16) -> String {
    format!("tailscale funnel --bg --https={funnel_port} http://127.0.0.1:{link_port}")
}

/// Whether `tailscale status --json` advertises the Funnel capability/attribute.
pub fn funnel_capability_present(status: &TailscaleStatus) -> bool {
    status
        .cap_map
        .keys()
        .any(|key| key == "funnel" || key.starts_with("https://tailscale.com/cap/funnel-ports"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunnelStateKind {
    Ready,
    ApprovalRequired,
    PortsTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunnelStatus {
    pub state: FunnelStateKind,
    pub funnel_port: Option<u16>,
    pub link_port: u16,
    pub command: Option<String>,
    pub hostname: Option<String>,
    pub mounted: bool,
    pub active_links: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PortClass {
    Free,
    TailCloudOwned,
    Occupied,
}

fn host_name(status: &TailscaleStatus) -> Option<String> {
    let trimmed = status.dns_name.trim().trim_end_matches('.').to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn port_of_key(key: &str) -> Option<u16> {
    let (_, port) = key.rsplit_once(':')?;
    port.parse::<u16>().ok()
}

fn host_of_key(key: &str) -> &str {
    key.rsplit_once(':').map(|(host, _)| host).unwrap_or("")
}

fn allowed_link_targets(store: &Store, link_port: u16) -> Vec<String> {
    let mut targets = vec![format!("http://127.0.0.1:{link_port}")];
    if let Ok(Some(stored)) = store.setting(SETTING_FUNNEL_LINK_PORT) {
        if let Ok(stored_port) = stored.parse::<u16>() {
            let candidate = format!("http://127.0.0.1:{stored_port}");
            if !targets.contains(&candidate) {
                targets.push(candidate);
            }
        }
    }
    targets
}

fn map_for<'a>(config: &'a Value, key: &str) -> Option<&'a Map<String, Value>> {
    config.get(key).and_then(Value::as_object)
}

type PortEntries<'a> = (
    Option<&'a Value>,
    Vec<(&'a String, &'a Value)>,
    Vec<(&'a String, bool)>,
);

fn port_entries(config: &Value, port: u16) -> PortEntries<'_> {
    let tcp = map_for(config, "TCP").and_then(|tcp| tcp.get(&port.to_string()));
    let web = map_for(config, "Web")
        .map(|web| {
            web.iter()
                .filter(|(key, _)| port_of_key(key) == Some(port))
                .collect()
        })
        .unwrap_or_default();
    let allow = map_for(config, "AllowFunnel")
        .map(|allow| {
            allow
                .iter()
                .filter(|(key, _)| port_of_key(key) == Some(port))
                .map(|(key, value)| (key, value.as_bool().unwrap_or(false)))
                .collect()
        })
        .unwrap_or_default();
    (tcp, web, allow)
}

fn tcp_entry_is_plain_https(tcp: Option<&Value>) -> Option<bool> {
    match tcp {
        None => Some(false),
        Some(Value::Object(map)) => {
            if map.is_empty() {
                Some(false)
            } else if map.len() == 1 && map.get("HTTPS") == Some(&Value::Bool(true)) {
                Some(true)
            } else {
                None
            }
        }
        Some(_) => None,
    }
}

fn classify_port(
    config: &Value,
    port: u16,
    our_host: &str,
    allowed_targets: &[String],
) -> PortClass {
    let (tcp, web, allow) = port_entries(config, port);
    if tcp.is_none() && web.is_empty() && allow.is_empty() {
        return PortClass::Free;
    }

    let plain_https = tcp_entry_is_plain_https(tcp);
    let ours = plain_https.is_some()
        && web.len() == 1
        && allow.len() == 1
        && web.first().is_some_and(|(key, value)| {
            let host_matches = host_of_key(key).trim_end_matches('.') == our_host;
            let handlers = value.get("Handlers").and_then(Value::as_object);
            let only_root =
                handlers.is_some_and(|handlers| handlers.len() == 1 && handlers.contains_key("/"));
            let proxy_ok = handlers
                .and_then(|handlers| handlers.get("/"))
                .and_then(|root| root.get("Proxy"))
                .and_then(Value::as_str)
                .is_some_and(|proxy| allowed_targets.iter().any(|target| target == proxy));
            host_matches && only_root && proxy_ok
        })
        && allow.first().is_some_and(|(key, is_true)| {
            *is_true && host_of_key(key).trim_end_matches('.') == our_host
        });

    if ours {
        PortClass::TailCloudOwned
    } else {
        PortClass::Occupied
    }
}

fn remembered_port(store: &Store) -> Option<u16> {
    store
        .setting(SETTING_FUNNEL_PORT)
        .ok()
        .flatten()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| FUNNEL_PORTS.contains(port))
}

fn choose_port(
    store: &Store,
    config: &Value,
    our_host: &str,
    targets: &[String],
) -> Option<(u16, PortClass)> {
    if let Some(remembered) = remembered_port(store) {
        let class = classify_port(config, remembered, our_host, targets);
        if matches!(class, PortClass::Free | PortClass::TailCloudOwned) {
            return Some((remembered, class));
        }
    }
    for port in FUNNEL_PORTS {
        let class = classify_port(config, port, our_host, targets);
        if matches!(class, PortClass::Free | PortClass::TailCloudOwned) {
            let _ = store.set_setting(SETTING_FUNNEL_PORT, &port.to_string());
            return Some((port, class));
        }
    }
    None
}

/// Reads Tailscale status and ServeConfig and reports the current Funnel
/// readiness/port choice without writing ServeConfig. Remembers the chosen
/// port and hostname when one is available.
pub fn funnel_status(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    link_port: u16,
    now: i64,
) -> Result<FunnelStatus, FunnelError> {
    let status = tailscale.status()?;
    let host = host_name(&status).ok_or(FunnelError::NoHostName)?;
    let snapshot = tailscale.get_serve_config()?;
    let targets = allowed_link_targets(store, link_port);
    let active_links = store.active_share_link_count(now)?;

    let chosen = choose_port(store, &snapshot.config, &host, &targets);
    let Some((port, class)) = chosen else {
        return Ok(FunnelStatus {
            state: FunnelStateKind::PortsTaken,
            funnel_port: None,
            link_port,
            command: None,
            hostname: Some(host),
            mounted: false,
            active_links,
        });
    };
    let _ = store.set_setting(SETTING_FUNNEL_HOSTNAME, &host);
    let _ = store.set_setting(SETTING_FUNNEL_LINK_PORT, &link_port.to_string());
    let mounted = class == PortClass::TailCloudOwned;
    if !funnel_capability_present(&status) {
        return Ok(FunnelStatus {
            state: FunnelStateKind::ApprovalRequired,
            funnel_port: Some(port),
            link_port,
            command: Some(funnel_command(port, link_port)),
            hostname: Some(host),
            mounted,
            active_links,
        });
    }
    Ok(FunnelStatus {
        state: FunnelStateKind::Ready,
        funnel_port: Some(port),
        link_port,
        command: Some(funnel_command(port, link_port)),
        hostname: Some(host),
        mounted,
        active_links,
    })
}

fn ensure_object<'a>(root: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    if !matches!(root.get(key), Some(Value::Object(_))) {
        root.insert(key.to_string(), json!({}));
    }
    root.get_mut(key)
        .and_then(Value::as_object_mut)
        .expect("object inserted above")
}

fn apply_mount(config: &mut Value, host: &str, funnel_port: u16, link_port: u16) {
    let root = config
        .as_object_mut()
        .expect("ServeConfig snapshot is an object");
    let tcp = ensure_object(root, "TCP");
    tcp.insert(funnel_port.to_string(), json!({ "HTTPS": true }));
    let web = ensure_object(root, "Web");
    let key = format!("{host}:{funnel_port}");
    web.insert(
        key.clone(),
        json!({
            "Handlers": {
                "/": { "Proxy": format!("http://127.0.0.1:{link_port}") }
            }
        }),
    );
    let allow = ensure_object(root, "AllowFunnel");
    allow.insert(key, Value::Bool(true));
}

fn remove_our_mount(config: &mut Value, host: &str, port: u16, allowed_targets: &[String]) -> bool {
    if classify_port(config, port, host, allowed_targets) != PortClass::TailCloudOwned {
        return false;
    }
    let Some(root) = config.as_object_mut() else {
        return false;
    };
    let key = format!("{host}:{port}");
    {
        let web = ensure_object(root, "Web");
        web.remove(&key);
        if web.is_empty() {
            root.remove("Web");
        }
    }
    {
        let allow = ensure_object(root, "AllowFunnel");
        allow.remove(&key);
        if allow.is_empty() {
            root.remove("AllowFunnel");
        }
    }
    let remaining_web_on_port = map_for(config, "Web")
        .is_some_and(|web| web.keys().any(|entry| port_of_key(entry) == Some(port)));
    let remaining_allow_on_port = map_for(config, "AllowFunnel")
        .is_some_and(|allow| allow.keys().any(|entry| port_of_key(entry) == Some(port)));
    if !remaining_web_on_port && !remaining_allow_on_port {
        let remove_tcp = map_for(config, "TCP")
            .and_then(|tcp| tcp.get(&port.to_string()))
            .is_some_and(|entry| tcp_entry_is_plain_https(Some(entry)) == Some(true));
        if remove_tcp {
            if let Some(root) = config.as_object_mut() {
                let tcp_empty = {
                    let tcp = ensure_object(root, "TCP");
                    tcp.remove(&port.to_string());
                    tcp.is_empty()
                };
                if tcp_empty {
                    root.remove("TCP");
                }
            }
        }
    }
    true
}

fn read_fresh_snapshot(
    tailscale: &dyn TailscaleAdapter,
) -> Result<(TailscaleStatus, crate::tailscale::ServeConfigSnapshot), FunnelError> {
    let status = tailscale.status()?;
    let snapshot = tailscale.get_serve_config()?;
    Ok((status, snapshot))
}

/// Reconciles the Funnel mount with the store's active links:
/// - active link count 0: removes TailCloud's own mount if present;
/// - first/any active link: ensures the mount exists on the remembered/first
///   usable port, writing ServeConfig with ETag/If-Match and retrying a
///   precondition race a bounded number of times;
/// - all ports taken or Funnel capability missing: returns the blocking
///   status without touching other services' config.
pub fn sync_funnel(
    tailscale: &dyn TailscaleAdapter,
    store: &Store,
    clock: &dyn Clock,
    link_port: u16,
) -> Result<FunnelStatus, FunnelError> {
    let now = clock.now_epoch_secs();
    let active_links = store.active_share_link_count(now)?;

    if active_links == 0 {
        for _ in 0..MAX_CONFIG_WRITE_ATTEMPTS {
            let (status, mut snapshot) = read_fresh_snapshot(tailscale)?;
            let Some(host) = host_name(&status) else {
                return Err(FunnelError::NoHostName);
            };
            let targets = allowed_link_targets(store, link_port);
            let candidates = {
                let mut ports = Vec::new();
                if let Some(remembered) = remembered_port(store) {
                    ports.push(remembered);
                }
                for port in FUNNEL_PORTS {
                    if !ports.contains(&port) {
                        ports.push(port);
                    }
                }
                ports
            };
            let mut removed_port = None;
            for port in candidates {
                if remove_our_mount(&mut snapshot.config, &host, port, &targets) {
                    removed_port = Some(port);
                    break;
                }
            }
            let last = FunnelStatus {
                state: FunnelStateKind::Ready,
                funnel_port: removed_port.or_else(|| remembered_port(store)),
                link_port,
                command: None,
                hostname: Some(host.clone()),
                mounted: false,
                active_links: 0,
            };
            let _ = store.set_setting(SETTING_FUNNEL_LINK_PORT, "");
            if removed_port.is_none() {
                return Ok(last);
            }
            match tailscale.set_serve_config(&snapshot.config, snapshot.etag.as_deref()) {
                Ok(()) => return Ok(last),
                Err(TailscaleError::PreconditionFailed(_)) => continue,
                Err(err) => return Err(FunnelError::Tailscale(err)),
            }
        }
        return Err(FunnelError::Tailscale(TailscaleError::PreconditionFailed(
            "ServeConfig kept changing during Funnel cleanup".into(),
        )));
    }

    for _ in 0..MAX_CONFIG_WRITE_ATTEMPTS {
        let (status, mut snapshot) = read_fresh_snapshot(tailscale)?;
        let host = host_name(&status).ok_or(FunnelError::NoHostName)?;
        let targets = allowed_link_targets(store, link_port);
        let Some((port, _class)) = choose_port(store, &snapshot.config, &host, &targets) else {
            return Err(FunnelError::AllPortsTaken { link_port });
        };
        let _ = store.set_setting(SETTING_FUNNEL_HOSTNAME, &host);
        let _ = store.set_setting(SETTING_FUNNEL_PORT, &port.to_string());
        if !funnel_capability_present(&status) {
            return Err(FunnelError::ApprovalRequired {
                funnel_port: port,
                link_port,
                command: funnel_command(port, link_port),
            });
        }
        apply_mount(&mut snapshot.config, &host, port, link_port);
        match tailscale.set_serve_config(&snapshot.config, snapshot.etag.as_deref()) {
            Ok(()) => {
                let _ = store.set_setting(SETTING_FUNNEL_LINK_PORT, &link_port.to_string());
                let _ = store.set_setting(SETTING_FUNNEL_HOSTNAME, &host);
                return Ok(FunnelStatus {
                    state: FunnelStateKind::Ready,
                    funnel_port: Some(port),
                    link_port,
                    command: Some(funnel_command(port, link_port)),
                    hostname: Some(host),
                    mounted: true,
                    active_links,
                });
            }
            Err(TailscaleError::PreconditionFailed(_)) => continue,
            Err(err) => return Err(FunnelError::Tailscale(err)),
        }
    }

    let (status, _) = read_fresh_snapshot(tailscale)?;
    let host = host_name(&status).ok_or(FunnelError::NoHostName)?;
    Err(FunnelError::Tailscale(TailscaleError::PreconditionFailed(
        format!("ServeConfig kept changing for {host}"),
    )))
}
