//! Desktop Client host discovery and Host presence announcements on 47800.
//!
//! Desktop Clients enumerate online member-owned peers from `status`, probe
//! `http://<MagicDNSName>:47800/tailcloud/v1/hello` with a configurable
//! timeout, keep a memory-only cache (offline hosts retain last seen) and
//! refresh on an injectable peer-state change and a ~30 s timer. Hosts
//! announce `POST /tailcloud/v1/hello` to a mobile listener on 47800 at
//! startup, on peer-state change and every ~30 s cycle, only to online
//! member-owned peers, best effort with bounded concurrency and no retries.

use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::clock::{epoch_from_rfc3339, Clock};
use crate::hello::{HelloPayload, HELLO_PATH};
use crate::tailscale::{PeerInfo, TailscaleAdapter, TailscaleStatus};

pub const DEFAULT_HOST_PORT: u16 = 47800;
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(800);
pub const DEFAULT_REFRESH_INTERVAL_SECS: i64 = 30;
pub const DEFAULT_ANNOUNCE_CONCURRENCY: usize = 4;

#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    pub port: u16,
    pub probe_timeout: Duration,
    pub refresh_interval_secs: i64,
    /// Test/smoke fixture override: lowercased MagicDNS name (no trailing
    /// dot) -> loopback/proxy address to probe instead of `<name>:<port>`.
    pub endpoint_overrides: BTreeMap<String, SocketAddr>,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_HOST_PORT,
            probe_timeout: DEFAULT_PROBE_TIMEOUT,
            refresh_interval_secs: DEFAULT_REFRESH_INTERVAL_SECS,
            endpoint_overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHost {
    pub node_id: String,
    pub display_name: String,
    pub magic_dns_name: String,
    pub online: bool,
    pub last_seen: Option<i64>,
}

struct DiscoveryCache {
    hosts: BTreeMap<String, DiscoveredHost>,
    last_refresh: Option<i64>,
}

/// Desktop Client discovery cache (memory only).
pub struct Discovery {
    tailscale: Arc<dyn TailscaleAdapter>,
    config: DiscoveryConfig,
    clock: Arc<dyn Clock>,
    cache: Mutex<DiscoveryCache>,
}

impl Discovery {
    pub fn new(
        tailscale: Arc<dyn TailscaleAdapter>,
        config: DiscoveryConfig,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            tailscale,
            config,
            clock,
            cache: Mutex::new(DiscoveryCache {
                hosts: BTreeMap::new(),
                last_refresh: None,
            }),
        }
    }

    pub fn config(&self) -> &DiscoveryConfig {
        &self.config
    }

    /// Current host list (online and offline), sorted by display name.
    pub fn snapshot(&self) -> Vec<DiscoveredHost> {
        let Ok(cache) = self.cache.lock() else {
            return Vec::new();
        };
        sorted_hosts(&cache.hosts)
    }

    /// Refreshes immediately (app start and peer-state change).
    pub fn refresh(&self) -> Vec<DiscoveredHost> {
        let now = self.clock.now_epoch_secs();
        let status = self.tailscale.status();

        if let Ok(mut cache) = self.cache.lock() {
            cache.last_refresh = Some(now);
            for host in cache.hosts.values_mut() {
                host.online = false;
            }
        }

        let Ok(status) = status else {
            return self.snapshot();
        };

        let agent = http_agent(self.config.probe_timeout, true);
        let mut successful = Vec::new();
        let mut peer_last_seen: BTreeMap<String, Option<i64>> = BTreeMap::new();
        for peer in &status.peers {
            let key = dns_key(&peer.dns_name);
            peer_last_seen.insert(
                key.clone(),
                peer.last_seen.as_deref().and_then(epoch_from_rfc3339),
            );
        }

        for peer in status.member_peers() {
            let dns_name = peer.dns_name.trim_end_matches('.');
            let key = dns_key(&peer.dns_name);
            let url = probe_url(&self.config, &key, dns_name);
            let Some(hello) = probe_hello(&agent, &url) else {
                continue;
            };
            // Hello identity must match the peer's MagicDNS name.
            if !hello
                .normalized_magic_dns_name()
                .eq_ignore_ascii_case(dns_name)
            {
                continue;
            }
            let magic_dns_name = hello.normalized_magic_dns_name();
            successful.push((
                key.clone(),
                DiscoveredHost {
                    node_id: hello.node_id,
                    display_name: hello.display_name,
                    magic_dns_name,
                    online: true,
                    last_seen: Some(now),
                },
            ));
        }

        if let Ok(mut cache) = self.cache.lock() {
            for (key, host) in successful {
                cache.hosts.insert(key, host);
            }
            for (key, host) in cache.hosts.iter_mut() {
                if !host.online && host.last_seen.is_none() {
                    if let Some(peer_seen) = peer_last_seen.get(key).copied().flatten() {
                        host.last_seen = Some(peer_seen);
                    }
                }
            }
            return sorted_hosts(&cache.hosts);
        }
        Vec::new()
    }

    /// Injectable Tailscale peer-state change event: refreshes immediately.
    pub fn on_peer_state_change(&self) -> Vec<DiscoveredHost> {
        self.refresh()
    }

    /// Injectable timer tick: refreshes only when the refresh interval has
    /// elapsed since the last refresh.
    pub fn on_timer_tick(&self) -> Option<Vec<DiscoveredHost>> {
        if !self.timer_due() {
            return None;
        }
        Some(self.refresh())
    }

    /// True when the configured refresh interval has elapsed.
    pub fn timer_due(&self) -> bool {
        let now = self.clock.now_epoch_secs();
        let Ok(cache) = self.cache.lock() else {
            return false;
        };
        match cache.last_refresh {
            None => true,
            Some(last) => now - last >= self.config.refresh_interval_secs,
        }
    }
}

fn sorted_hosts(hosts: &BTreeMap<String, DiscoveredHost>) -> Vec<DiscoveredHost> {
    let mut list: Vec<DiscoveredHost> = hosts.values().cloned().collect();
    list.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
            .then_with(|| a.magic_dns_name.cmp(&b.magic_dns_name))
    });
    list
}

fn dns_key(dns_name: &str) -> String {
    dns_name.trim_end_matches('.').to_ascii_lowercase()
}

fn probe_url(config: &DiscoveryConfig, key: &str, dns_name: &str) -> String {
    if let Some(addr) = config.endpoint_overrides.get(key) {
        format!("http://{addr}{HELLO_PATH}")
    } else {
        format!("http://{dns_name}:{}{HELLO_PATH}", config.port)
    }
}

fn http_agent(timeout: Duration, status_as_error: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(status_as_error)
        .proxy(None)
        .build()
        .into()
}

fn probe_hello(agent: &ureq::Agent, url: &str) -> Option<HelloPayload> {
    let mut response = agent.get(url).call().ok()?;
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content_type.starts_with("application/json") {
        return None;
    }
    let body = response.body_mut().read_to_string().ok()?;
    HelloPayload::from_json(&body).ok()
}

// ---- Host announcer ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AnnouncerConfig {
    pub port: u16,
    pub timeout: Duration,
    pub interval_secs: i64,
    pub concurrency: usize,
}

impl Default for AnnouncerConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_HOST_PORT,
            timeout: DEFAULT_PROBE_TIMEOUT,
            interval_secs: DEFAULT_REFRESH_INTERVAL_SECS,
            concurrency: DEFAULT_ANNOUNCE_CONCURRENCY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnounceTrigger {
    Startup,
    PeerStateChange,
    Cycle,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AnnounceReport {
    pub targeted: usize,
    pub delivered: usize,
    pub failed: usize,
}

/// Host-side presence announcer for mobile Clients listening on 47800.
pub struct HostAnnouncer {
    tailscale: Arc<dyn TailscaleAdapter>,
    hello: HelloPayload,
    config: AnnouncerConfig,
    clock: Arc<dyn Clock>,
    last_sent: Mutex<BTreeMap<String, i64>>,
    last_peer_fingerprint: Mutex<Option<String>>,
}

impl HostAnnouncer {
    pub fn new(
        tailscale: Arc<dyn TailscaleAdapter>,
        hello: HelloPayload,
        config: AnnouncerConfig,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            tailscale,
            hello,
            config,
            clock,
            last_sent: Mutex::new(BTreeMap::new()),
            last_peer_fingerprint: Mutex::new(None),
        }
    }

    /// Sends one best-effort announcement pass to eligible peers.
    ///
    /// `Cycle` is throttled to at most one announcement per peer per
    /// interval; `Startup` and `PeerStateChange` always send to every
    /// eligible peer.
    pub fn announce(&self, trigger: AnnounceTrigger) -> AnnounceReport {
        match self.tailscale.status() {
            Ok(status) => self.announce_with_status(trigger, &status),
            Err(_) => AnnounceReport::default(),
        }
    }

    fn announce_with_status(
        &self,
        trigger: AnnounceTrigger,
        status: &TailscaleStatus,
    ) -> AnnounceReport {
        let now = self.clock.now_epoch_secs();
        let body = match self.hello.to_json() {
            Ok(body) => body,
            Err(_) => return AnnounceReport::default(),
        };

        let mut targets: Vec<(String, String)> = Vec::new();
        if let Ok(mut last_sent) = self.last_sent.lock() {
            for peer in status.member_peers() {
                let key = announce_peer_key(peer);
                if trigger == AnnounceTrigger::Cycle
                    && last_sent
                        .get(&key)
                        .is_some_and(|sent| now - *sent < self.config.interval_secs)
                {
                    continue;
                }
                let Some(ip) = preferred_ip(peer) else {
                    continue;
                };
                let addr = SocketAddr::new(ip, self.config.port);
                targets.push((key.clone(), format!("http://{addr}{HELLO_PATH}")));
                last_sent.insert(key, now);
            }
        }

        let targeted = targets.len();
        if targeted == 0 {
            return AnnounceReport::default();
        }

        let queue = Arc::new(Mutex::new(targets.into_iter().collect::<VecDeque<_>>()));
        let delivered = AtomicUsize::new(0);
        let failed = AtomicUsize::new(0);
        let workers = self.config.concurrency.max(1).min(targeted);
        let timeout = self.config.timeout;
        let body_ref = &body;

        std::thread::scope(|scope| {
            for _ in 0..workers {
                let queue = Arc::clone(&queue);
                let delivered = &delivered;
                let failed = &failed;
                scope.spawn(move || {
                    let agent = http_agent(timeout, false);
                    loop {
                        let next = queue.lock().ok().and_then(|mut queue| queue.pop_front());
                        let Some((_key, url)) = next else {
                            break;
                        };
                        let result = agent
                            .post(&url)
                            .header("Content-Type", "application/json")
                            .send(body_ref.as_str());
                        match result {
                            Ok(response) if response.status().is_success() => {
                                delivered.fetch_add(1, Ordering::SeqCst);
                            }
                            _ => {
                                failed.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                });
            }
        });

        AnnounceReport {
            targeted,
            delivered: delivered.load(Ordering::SeqCst),
            failed: failed.load(Ordering::SeqCst),
        }
    }

    /// Compares the current eligible online peer set with the previous one
    /// and announces on a change. The first call only records the baseline
    /// (startup announcements are fired explicitly with `Startup`).
    pub fn check_peer_state_change(&self) -> Option<AnnounceReport> {
        let status = self.tailscale.status().ok()?;
        let mut keys: Vec<String> = status
            .member_peers()
            .into_iter()
            .map(announce_peer_key)
            .collect();
        keys.sort();
        let fingerprint = keys.join(",");
        let mut last = self.last_peer_fingerprint.lock().ok()?;
        if last.as_deref() == Some(fingerprint.as_str()) {
            return None;
        }
        let first = last.is_none();
        *last = Some(fingerprint);
        drop(last);
        if first {
            return None;
        }
        Some(self.announce_with_status(AnnounceTrigger::PeerStateChange, &status))
    }
}

fn announce_peer_key(peer: &PeerInfo) -> String {
    let key = dns_key(&peer.dns_name);
    if key.is_empty() {
        peer.id.clone().unwrap_or_default()
    } else {
        key
    }
}

fn preferred_ip(peer: &PeerInfo) -> Option<IpAddr> {
    let parsed: Vec<IpAddr> = peer
        .tailscale_ips
        .iter()
        .filter_map(|ip| ip.parse::<IpAddr>().ok())
        .collect();
    parsed
        .iter()
        .find(|ip| ip.is_ipv4())
        .copied()
        .or_else(|| parsed.first().copied())
}
