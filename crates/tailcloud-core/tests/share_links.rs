use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use http::HeaderMap;
use serde_json::{json, Value};
use tailcloud_core::clock::{Clock, FixedClock};
use tailcloud_core::funnel::{
    funnel_command, funnel_status, sync_funnel, FunnelError, FunnelStateKind, FUNNEL_PORTS,
};
use tailcloud_core::links::{
    create_download_link, format_size, link_status, quit_warning, recipient_ip, recipient_url,
    reconcile_funnel_at_startup, revoke_link, start_link_server, DownloadLinkRequest, LinkError,
    LinkServerConfig, LinkStatus, StoreActiveLinks,
};
use tailcloud_core::store::{
    ShareLink, SharedFolder, Store, KIND_DOWNLOAD, TARGET_KIND_FILE, TARGET_KIND_FOLDER,
};
use tailcloud_core::tailscale::{
    ServeConfigSnapshot, TailscaleAdapter, TailscaleError, TailscaleStatus,
};

const LINK_PORT: u16 = 41234;
const HOST_DNS: &str = "host.example.ts.net";

struct FakeFunnel {
    status: Mutex<Option<TailscaleStatus>>,
    config: Mutex<Value>,
    etag: Mutex<String>,
    etag_counter: AtomicUsize,
    set_calls: Mutex<Vec<(Option<String>, Value)>>,
    conflict_before_set: AtomicUsize,
}

impl FakeFunnel {
    fn new(config: Value, with_funnel_cap: bool) -> Self {
        Self {
            status: Mutex::new(Some(status_fixture(with_funnel_cap))),
            config: Mutex::new(config),
            etag: Mutex::new("etag-1".to_string()),
            etag_counter: AtomicUsize::new(1),
            set_calls: Mutex::new(Vec::new()),
            conflict_before_set: AtomicUsize::new(0),
        }
    }

    fn set_funnel_cap(&self, present: bool) {
        *self.status.lock().unwrap() = Some(status_fixture(present));
    }

    fn set_status_error(&self) {
        *self.status.lock().unwrap() = None;
    }

    fn config(&self) -> Value {
        self.config.lock().unwrap().clone()
    }

    fn set_config_external(&self, config: Value) {
        *self.config.lock().unwrap() = config;
        let next = self.etag_counter.fetch_add(1, Ordering::SeqCst) + 2;
        *self.etag.lock().unwrap() = format!("etag-{next}");
    }

    fn set_calls(&self) -> Vec<(Option<String>, Value)> {
        self.set_calls.lock().unwrap().clone()
    }

    fn force_precondition_conflict(&self, times: usize) {
        self.conflict_before_set.store(times, Ordering::SeqCst);
    }
}

impl TailscaleAdapter for FakeFunnel {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        self.status
            .lock()
            .unwrap()
            .clone()
            .ok_or(TailscaleError::NotRunning)
    }

    fn drive_share(&self, _name: &str, _path: &Path) -> Result<(), TailscaleError> {
        Ok(())
    }

    fn drive_unshare(&self, _name: &str) -> Result<(), TailscaleError> {
        Ok(())
    }

    fn drive_list(&self) -> Result<Vec<tailcloud_core::tailscale::DriveShare>, TailscaleError> {
        Ok(Vec::new())
    }

    fn whois(
        &self,
        _addr: &str,
    ) -> Result<tailcloud_core::tailscale::WhoisIdentity, TailscaleError> {
        Err(TailscaleError::WhoIsNoUser("not used".into()))
    }

    fn get_serve_config(&self) -> Result<ServeConfigSnapshot, TailscaleError> {
        Ok(ServeConfigSnapshot {
            config: self.config.lock().unwrap().clone(),
            etag: Some(self.etag.lock().unwrap().clone()),
        })
    }

    fn set_serve_config(
        &self,
        config: &Value,
        if_match: Option<&str>,
    ) -> Result<(), TailscaleError> {
        let conflict = loop {
            let remaining = self.conflict_before_set.load(Ordering::SeqCst);
            if remaining == 0 {
                break false;
            }
            if self
                .conflict_before_set
                .compare_exchange(remaining, remaining - 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                break true;
            }
        };
        if conflict {
            let mut cfg = self.config.lock().unwrap();
            cfg["ConcurrentMarker"] = json!(true);
            let next = self.etag_counter.fetch_add(1, Ordering::SeqCst) + 2;
            *self.etag.lock().unwrap() = format!("etag-{next}");
            self.set_calls
                .lock()
                .unwrap()
                .push((if_match.map(str::to_string), config.clone()));
            return Err(TailscaleError::PreconditionFailed(
                "simulated concurrent change".into(),
            ));
        }
        let current_etag = self.etag.lock().unwrap().clone();
        if if_match != Some(current_etag.as_str()) {
            self.set_calls
                .lock()
                .unwrap()
                .push((if_match.map(str::to_string), config.clone()));
            return Err(TailscaleError::PreconditionFailed(
                "If-Match mismatch".into(),
            ));
        }
        self.set_calls
            .lock()
            .unwrap()
            .push((if_match.map(str::to_string), config.clone()));
        *self.config.lock().unwrap() = config.clone();
        let next = self.etag_counter.fetch_add(1, Ordering::SeqCst) + 2;
        let etag = format!("etag-{next}");
        *self.etag.lock().unwrap() = etag;
        Ok(())
    }
}

fn status_fixture(with_funnel: bool) -> TailscaleStatus {
    let mut cap_map = BTreeMap::new();
    cap_map.insert("drive:access".to_string(), Value::Null);
    cap_map.insert("drive:share".to_string(), Value::Null);
    if with_funnel {
        cap_map.insert("funnel".to_string(), Value::Null);
        cap_map.insert(
            "https://tailscale.com/cap/funnel-ports?ports=443,8443,10000".to_string(),
            Value::Null,
        );
    }
    TailscaleStatus {
        version: "1.104.7".to_string(),
        tailnet_name: "example.com".to_string(),
        magic_dns_suffix: Some("example.ts.net".to_string()),
        self_id: Some("n-host".to_string()),
        host_name: "host".to_string(),
        dns_name: format!("{HOST_DNS}."),
        tailscale_ips: vec!["127.0.0.1".to_string()],
        self_user_id: Some("1".to_string()),
        cap_map,
        peers: Vec::new(),
        users: BTreeMap::new(),
    }
}

fn serve_private_config() -> Value {
    json!({
        "TCP": {
            "443": { "HTTPS": true },
            "8443": { "HTTPS": true }
        },
        "Web": {
            "host.example.ts.net:443": {
                "Handlers": { "/": { "Proxy": "http://127.0.0.1:9120" } }
            },
            "host.example.ts.net:8443": {
                "Handlers": { "/": { "Proxy": "http://127.0.0.1:20056" } }
            }
        }
    })
}

fn config_443_private() -> Value {
    json!({
        "TCP": { "443": { "HTTPS": true } },
        "Web": {
            "host.example.ts.net:443": {
                "Handlers": { "/": { "Proxy": "http://127.0.0.1:9120" } }
            }
        }
    })
}

fn empty_config() -> Value {
    json!({})
}

fn mount_proxy(config: &Value, port: u16) -> Option<String> {
    let key = format!("{HOST_DNS}:{port}");
    config
        .get("Web")?
        .get(&key)?
        .get("Handlers")?
        .get("/")?
        .get("Proxy")?
        .as_str()
        .map(str::to_string)
}

fn has_allow_funnel(config: &Value, port: u16) -> bool {
    let key = format!("{HOST_DNS}:{port}");
    config
        .get("AllowFunnel")
        .and_then(|allow| allow.get(&key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn setup_store(prefix: &str) -> (tempfile::TempDir, Arc<Mutex<Store>>, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let store_path = temp.path().join("tailcloud.sqlite3");
    let store = Store::open(&store_path).unwrap();
    let folder_path = temp.path().join(prefix);
    fs::create_dir_all(&folder_path).unwrap();
    store
        .insert_shared_folder(&SharedFolder {
            share_name: "documents".to_string(),
            name: "Documents".to_string(),
            path: folder_path.to_string_lossy().into_owned(),
        })
        .unwrap();
    (temp, Arc::new(Mutex::new(store)), folder_path)
}

fn create_link(
    fake: &FakeFunnel,
    store: &Arc<Mutex<Store>>,
    clock: &FixedClock,
    target: &str,
    label: Option<&str>,
    expiry_days: Option<u32>,
) -> Result<ShareLink, LinkError> {
    let guard = store.lock().unwrap();
    create_download_link(
        fake,
        &guard,
        clock,
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target,
            label,
            expiry_days,
        },
    )
}

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn http_get(addr: SocketAddr, path: &str) -> HttpResponse {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("http://{addr}{path}");
    let mut response = agent.get(&url).call().unwrap();
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                value.to_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let body = response.body_mut().read_to_vec().unwrap();
    HttpResponse {
        status,
        headers,
        body,
    }
}

fn assert_security_headers(response: &HttpResponse) {
    let csp = response.header("content-security-policy").unwrap();
    assert!(csp.contains("default-src 'self'"), "CSP was {csp}");
    assert!(!csp.contains('*'), "CSP wildcard in {csp}");
    assert!(!csp.contains("unsafe-inline"), "CSP was {csp}");
    assert!(csp.contains("style-src 'self' 'sha256-"), "CSP was {csp}");
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("x-frame-options"), Some("DENY"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    let hsts = response.header("strict-transport-security").unwrap();
    assert!(hsts.contains("max-age=31536000"), "HSTS was {hsts}");
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn read_stored_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let eocd_pos = bytes
        .windows(4)
        .rposition(|window| window == [0x50, 0x4b, 0x05, 0x06])
        .expect("zip end of central directory");
    let total = u16::from_le_bytes([bytes[eocd_pos + 10], bytes[eocd_pos + 11]]) as usize;
    let cd_size = u32::from_le_bytes([
        bytes[eocd_pos + 12],
        bytes[eocd_pos + 13],
        bytes[eocd_pos + 14],
        bytes[eocd_pos + 15],
    ]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd_pos + 16],
        bytes[eocd_pos + 17],
        bytes[eocd_pos + 18],
        bytes[eocd_pos + 19],
    ]) as usize;
    assert!(cd_offset + cd_size <= bytes.len());
    let mut cursor = cd_offset;
    let mut entries = Vec::new();
    for _ in 0..total {
        assert_eq!(&bytes[cursor..cursor + 4], &[0x50, 0x4b, 0x01, 0x02]);
        let method = u16::from_le_bytes([bytes[cursor + 10], bytes[cursor + 11]]);
        assert_eq!(method, 0, "stored zip method expected");
        let crc = u32::from_le_bytes([
            bytes[cursor + 16],
            bytes[cursor + 17],
            bytes[cursor + 18],
            bytes[cursor + 19],
        ]);
        let compressed = u32::from_le_bytes([
            bytes[cursor + 20],
            bytes[cursor + 21],
            bytes[cursor + 22],
            bytes[cursor + 23],
        ]) as usize;
        let uncompressed = u32::from_le_bytes([
            bytes[cursor + 24],
            bytes[cursor + 25],
            bytes[cursor + 26],
            bytes[cursor + 27],
        ]) as usize;
        assert_eq!(compressed, uncompressed);
        let name_len = u16::from_le_bytes([bytes[cursor + 28], bytes[cursor + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[cursor + 30], bytes[cursor + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[cursor + 32], bytes[cursor + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            bytes[cursor + 42],
            bytes[cursor + 43],
            bytes[cursor + 44],
            bytes[cursor + 45],
        ]) as usize;
        let name = String::from_utf8(bytes[cursor + 46..cursor + 46 + name_len].to_vec()).unwrap();
        cursor += 46 + name_len + extra_len + comment_len;

        assert_eq!(
            &bytes[local_offset..local_offset + 4],
            &[0x50, 0x4b, 0x03, 0x04]
        );
        let local_name_len =
            u16::from_le_bytes([bytes[local_offset + 26], bytes[local_offset + 27]]) as usize;
        let local_extra_len =
            u16::from_le_bytes([bytes[local_offset + 28], bytes[local_offset + 29]]) as usize;
        let data_start = local_offset + 30 + local_name_len + local_extra_len;
        let data = bytes[data_start..data_start + compressed].to_vec();
        assert_eq!(crc32(&data), crc, "crc mismatch for {name}");
        entries.push((name, data));
    }
    entries
}

#[test]
fn link_creation_listing_revoke_and_expiry_use_real_store() {
    let (temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    fs::create_dir(folder.join("Inbox")).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = FixedClock::new(1_800_000_000);

    let file_link = create_link(
        &fake,
        &store,
        &clock,
        "notes.md",
        Some("  Q3 report  "),
        Some(7),
    )
    .unwrap();
    assert_eq!(file_link.token.len(), 22);
    assert!(file_link
        .token
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'));
    assert_eq!(file_link.kind, KIND_DOWNLOAD);
    assert_eq!(file_link.target_kind, TARGET_KIND_FILE);
    assert_eq!(file_link.target, "notes.md");
    assert_eq!(file_link.label.as_deref(), Some("Q3 report"));
    assert_eq!(file_link.expiry_days, Some(7));
    assert_eq!(file_link.expires_at, Some(1_800_000_000 + 7 * 86_400));
    assert_eq!(file_link.password_hash, None);
    assert_eq!(
        recipient_url(HOST_DNS, 443, &file_link.token),
        format!("https://{HOST_DNS}/s/{}", file_link.token)
    );
    assert_eq!(
        recipient_url(&format!("{HOST_DNS}."), 10000, &file_link.token),
        format!("https://{HOST_DNS}:10000/s/{}", file_link.token)
    );

    // Mounted on the only free port (10000) because 443/8443 are Serve-private.
    let config = fake.config();
    assert_eq!(
        mount_proxy(&config, 10000),
        Some(format!("http://127.0.0.1:{LINK_PORT}"))
    );
    assert!(has_allow_funnel(&config, 10000));
    assert_eq!(
        config.pointer("/Web/host.example.ts.net:443/Handlers/~1/Proxy"),
        Some(&json!("http://127.0.0.1:9120"))
    );
    assert!(!has_allow_funnel(&config, 443));
    assert!(!has_allow_funnel(&config, 8443));

    let folder_link = create_link(&fake, &store, &clock, "Inbox", None, None).unwrap();
    assert_eq!(folder_link.target_kind, TARGET_KIND_FOLDER);
    assert_eq!(folder_link.expires_at, None);
    assert_eq!(folder_link.label, None);

    {
        let guard = store.lock().unwrap();
        let links = guard.share_links_for("documents").unwrap();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].id, folder_link.id);
        assert_eq!(links[1].id, file_link.id);
        assert_eq!(guard.share_links().unwrap().len(), 2);
        assert_eq!(
            guard
                .active_share_link_count(clock.now_epoch_secs())
                .unwrap(),
            2
        );
        let by_token = guard
            .find_share_link_by_token_constant_time(&file_link.token)
            .unwrap()
            .unwrap();
        assert_eq!(by_token.id, file_link.id);
        assert!(guard
            .find_share_link_by_token_constant_time("missing-token")
            .unwrap()
            .is_none());
    }

    let active_links =
        StoreActiveLinks::new(store.clone(), Arc::new(FixedClock::new(1_800_000_000)));
    let warning = quit_warning(&active_links).unwrap();
    assert_eq!(warning.count, 2);
    assert!(warning.title.contains("2 Share Links are active"));

    // Invalid expiry and bad targets leave no stored link behind.
    assert!(matches!(
        create_link(&fake, &store, &clock, "notes.md", None, Some(2)),
        Err(LinkError::InvalidExpiry(2))
    ));
    assert!(matches!(
        create_link(&fake, &store, &clock, "missing.txt", None, Some(7)),
        Err(LinkError::TargetNotFound(_))
    ));
    assert!(matches!(
        create_link(&fake, &store, &clock, "../outside", None, Some(7)),
        Err(LinkError::InvalidTarget(_))
    ));
    assert_eq!(
        store
            .lock()
            .unwrap()
            .share_links_for("documents")
            .unwrap()
            .len(),
        2
    );

    // Add a short-lived link, then let it expire unrevoked after revoking the
    // long-lived ones: expired-but-unrevoked is not active and releases mount.
    let expiring =
        create_link(&fake, &store, &clock, "notes.md", Some("expiring"), Some(1)).unwrap();

    // Revoking one link keeps the others active and the mount in place.
    let revoked = revoke_link(
        &fake,
        &store.lock().unwrap(),
        &clock,
        LINK_PORT,
        &file_link.id,
    )
    .unwrap();
    assert!(revoked.revoked);
    assert_eq!(
        link_status(&revoked, clock.now_epoch_secs()),
        LinkStatus::Revoked
    );
    assert!(mount_proxy(&fake.config(), 10000).is_some());
    {
        let guard = store.lock().unwrap();
        assert_eq!(
            guard
                .active_share_link_count(clock.now_epoch_secs())
                .unwrap(),
            2
        );
    }
    assert!(matches!(
        revoke_link(&fake, &store.lock().unwrap(), &clock, LINK_PORT, "nope"),
        Err(LinkError::LinkNotFound(_))
    ));
    // Revoke the never-expiring folder link too; only `expiring` stays active.
    revoke_link(
        &fake,
        &store.lock().unwrap(),
        &clock,
        LINK_PORT,
        &folder_link.id,
    )
    .unwrap();
    assert!(has_allow_funnel(&fake.config(), 10000));

    // Expiry transition: expired-but-unrevoked is not active and releases mount.
    clock.advance(86_400);
    let guard = store.lock().unwrap();
    let expired = guard.share_link_by_id(&expiring.id).unwrap().unwrap();
    assert!(!expired.revoked);
    assert_eq!(
        link_status(&expired, clock.now_epoch_secs()),
        LinkStatus::Expired
    );
    assert_eq!(
        guard
            .active_share_link_count(clock.now_epoch_secs())
            .unwrap(),
        0
    );
    drop(guard);
    let active_links_at_expiry = StoreActiveLinks::new(
        store.clone(),
        Arc::new(FixedClock::new(clock.now_epoch_secs())),
    );
    assert!(quit_warning(&active_links_at_expiry).is_none());
    let synced = sync_funnel(&fake, &store.lock().unwrap(), &clock, LINK_PORT).unwrap();
    assert_eq!(synced.active_links, 0);
    assert!(!has_allow_funnel(&fake.config(), 10000));
    let _ = temp;
}

#[test]
fn funnel_port_choice_skips_occupied_ports_and_remembers_choice() {
    // 443 Serve-private, 8443 free => 8443.
    let (_temp, store, _folder) = setup_store("Documents");
    let fake = FakeFunnel::new(config_443_private(), true);
    let status = funnel_status(&fake, &store.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(status.state, FunnelStateKind::Ready);
    assert_eq!(status.funnel_port, Some(8443));
    assert_eq!(
        status.command.as_deref(),
        Some(funnel_command(8443, LINK_PORT).as_str())
    );

    // 443/8443 Serve-private, 10000 free => 10000, with command shape.
    let (_temp2, store2, _folder2) = setup_store("Documents");
    let fake2 = FakeFunnel::new(serve_private_config(), true);
    let status2 = funnel_status(&fake2, &store2.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(status2.funnel_port, Some(10000));
    let command = status2.command.unwrap();
    assert_eq!(
        command,
        format!("tailscale funnel --bg --https=10000 http://127.0.0.1:{LINK_PORT}")
    );
    assert!(!command.contains("reset"));
    assert!(command.contains("--https=10000"));
    assert!(command.contains(&format!("http://127.0.0.1:{LINK_PORT}")));

    // Empty config => 443 first.
    let (_temp3, store3, _folder3) = setup_store("Documents");
    let fake3 = FakeFunnel::new(empty_config(), true);
    let status3 = funnel_status(&fake3, &store3.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(status3.funnel_port, Some(443));

    // Remembered choice: 8443 chosen while 443 private; later 443 free, still 8443.
    let (_temp4, store4, _folder4) = setup_store("Documents");
    let fake4 = FakeFunnel::new(config_443_private(), true);
    assert_eq!(
        funnel_status(&fake4, &store4.lock().unwrap(), LINK_PORT, 1_800_000_000)
            .unwrap()
            .funnel_port,
        Some(8443)
    );
    {
        let guard = store4.lock().unwrap();
        let mut cfg = fake4.config();
        cfg["TCP"].as_object_mut().unwrap().remove("443");
        cfg["Web"]
            .as_object_mut()
            .unwrap()
            .remove(&format!("{HOST_DNS}:443"));
        drop(guard);
        fake4.set_config_external(cfg);
        let status =
            funnel_status(&fake4, &store4.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
        assert_eq!(status.funnel_port, Some(8443));
    }

    // All three occupied (including another app's Funnel) => PortsTaken.
    let (_temp5, store5, folder5) = setup_store("Documents");
    fs::write(folder5.join("notes.md"), b"hello").unwrap();
    let occupied = json!({
        "TCP": {
            "443": { "HTTPS": true },
            "8443": { "HTTPS": true },
            "10000": { "HTTPS": true }
        },
        "Web": {
            "host.example.ts.net:443": { "Handlers": { "/": { "Proxy": "http://127.0.0.1:9000" } } },
            "host.example.ts.net:8443": { "Handlers": { "/": { "Proxy": "http://127.0.0.1:9999" } } },
            "host.example.ts.net:10000": { "Handlers": { "/": { "Proxy": "http://127.0.0.1:9121" } } }
        },
        "AllowFunnel": {
            "host.example.ts.net:8443": true
        }
    });
    let fake5 = FakeFunnel::new(occupied.clone(), true);
    let status5 = funnel_status(&fake5, &store5.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(status5.state, FunnelStateKind::PortsTaken);
    assert_eq!(status5.funnel_port, None);
    assert_eq!(status5.command, None);
    let clock5 = FixedClock::new(1_800_000_000);
    assert!(matches!(
        create_link(&fake5, &store5, &clock5, "notes.md", None, Some(7)),
        Err(LinkError::Funnel(FunnelError::AllPortsTaken { .. }))
    ));
    assert_eq!(fake5.config(), occupied);
    assert!(fake5.set_calls().is_empty());
    assert!(store5.lock().unwrap().share_links().unwrap().is_empty());
    assert_eq!(FUNNEL_PORTS, [443, 8443, 10000]);
}

#[test]
fn mount_add_remove_startup_reassert_and_expired_links() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    fs::write(folder.join("other.txt"), b"other").unwrap();
    let initial = serve_private_config();
    // Simulate a concurrent writer on the first attempt: sync must retry with fresh ETag.
    let fake = FakeFunnel::new(initial.clone(), true);
    fake.force_precondition_conflict(1);
    let clock = FixedClock::new(1_800_000_000);

    let first = create_link(&fake, &store, &clock, "notes.md", Some("first"), Some(7)).unwrap();
    let calls = fake.set_calls();
    assert!(
        calls.len() >= 2,
        "expected retry after conflict, got {calls:?}"
    );
    for (if_match, _) in &calls {
        assert!(
            if_match.is_some(),
            "every ServeConfig write must send If-Match"
        );
    }
    let config = fake.config();
    assert_eq!(
        mount_proxy(&config, 10000),
        Some(format!("http://127.0.0.1:{LINK_PORT}"))
    );
    assert_eq!(
        config.get("Web").unwrap().get("host.example.ts.net:443"),
        initial.get("Web").unwrap().get("host.example.ts.net:443")
    );
    assert_eq!(
        config.get("Web").unwrap().get("host.example.ts.net:8443"),
        initial.get("Web").unwrap().get("host.example.ts.net:8443")
    );
    assert!(!has_allow_funnel(&config, 443));
    assert!(!has_allow_funnel(&config, 8443));

    let second = create_link(&fake, &store, &clock, "other.txt", Some("second"), Some(1)).unwrap();
    assert!(has_allow_funnel(&fake.config(), 10000));

    // Revoking one of two active links leaves the mount.
    revoke_link(&fake, &store.lock().unwrap(), &clock, LINK_PORT, &first.id).unwrap();
    assert!(has_allow_funnel(&fake.config(), 10000));

    // Startup re-assert: remove the mount externally; active link remains.
    let without_mount = serve_private_config();
    fake.set_config_external(without_mount.clone());
    let reasserted =
        reconcile_funnel_at_startup(&fake, &store.lock().unwrap(), &clock, LINK_PORT).unwrap();
    assert_eq!(reasserted.state, FunnelStateKind::Ready);
    assert_eq!(reasserted.funnel_port, Some(10000));
    assert_eq!(
        mount_proxy(&fake.config(), 10000),
        Some(format!("http://127.0.0.1:{LINK_PORT}"))
    );
    let last_call = fake.set_calls().last().unwrap().clone();
    assert!(last_call.0.is_some());
    assert_eq!(
        fake.config()
            .pointer("/Web/host.example.ts.net:443/Handlers/~1/Proxy"),
        Some(&json!("http://127.0.0.1:9120"))
    );

    // Revoking the last active link removes the mount and leaves 443/8443 untouched.
    revoke_link(&fake, &store.lock().unwrap(), &clock, LINK_PORT, &second.id).unwrap();
    let config_after_last = fake.config();
    assert!(!has_allow_funnel(&config_after_last, 10000));
    assert!(config_after_last
        .get("Web")
        .unwrap()
        .get("host.example.ts.net:10000")
        .is_none());
    assert_eq!(
        config_after_last
            .get("Web")
            .unwrap()
            .get("host.example.ts.net:443"),
        without_mount
            .get("Web")
            .unwrap()
            .get("host.example.ts.net:443")
    );
    assert_eq!(
        config_after_last
            .get("Web")
            .unwrap()
            .get("host.example.ts.net:8443"),
        without_mount
            .get("Web")
            .unwrap()
            .get("host.example.ts.net:8443")
    );
    assert!(!has_allow_funnel(&config_after_last, 443));
    assert!(!has_allow_funnel(&config_after_last, 8443));

    // Expired-but-unrevoked does not keep the mount.
    let expiring = create_link(&fake, &store, &clock, "notes.md", None, Some(1)).unwrap();
    assert!(has_allow_funnel(&fake.config(), 10000));
    clock.advance(86_400);
    let status = sync_funnel(&fake, &store.lock().unwrap(), &clock, LINK_PORT).unwrap();
    assert_eq!(status.active_links, 0);
    assert!(!has_allow_funnel(&fake.config(), 10000));
    {
        let guard = store.lock().unwrap();
        let link = guard.share_link_by_id(&expiring.id).unwrap().unwrap();
        assert!(!link.revoked);
        assert_eq!(
            link_status(&link, clock.now_epoch_secs()),
            LinkStatus::Expired
        );
    }
}

#[test]
fn funnel_approval_step_and_recheck_preserve_serve_private_handlers() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let initial = serve_private_config();
    let fake = FakeFunnel::new(initial.clone(), false);
    let clock = FixedClock::new(1_800_000_000);

    let status = funnel_status(&fake, &store.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(status.state, FunnelStateKind::ApprovalRequired);
    assert_eq!(status.funnel_port, Some(10000));
    assert_eq!(
        status.command.as_deref(),
        Some(format!("tailscale funnel --bg --https=10000 http://127.0.0.1:{LINK_PORT}").as_str())
    );
    assert_eq!(fake.config(), initial);
    assert!(fake.set_calls().is_empty());

    // With an active link in the store, reconciliation cannot mount until
    // Funnel approval is granted.
    {
        let guard = store.lock().unwrap();
        guard
            .insert_share_link(&ShareLink {
                id: "manual".to_string(),
                token: "manual-token".to_string(),
                kind: KIND_DOWNLOAD.to_string(),
                shared_folder_id: "documents".to_string(),
                target: "notes.md".to_string(),
                target_kind: TARGET_KIND_FILE.to_string(),
                label: None,
                expiry_days: Some(7),
                password_hash: None,
                created_at: 1_800_000_000,
                expires_at: Some(1_800_000_000 + 7 * 86_400),
                revoked: false,
                revoked_at: None,
            })
            .unwrap();
    }
    let sync = sync_funnel(&fake, &store.lock().unwrap(), &clock, LINK_PORT);
    assert!(matches!(
        sync,
        Err(FunnelError::ApprovalRequired {
            funnel_port: 10000,
            ..
        })
    ));
    assert!(fake.set_calls().is_empty());

    let create = create_download_link(
        &fake,
        &store.lock().unwrap(),
        &clock,
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "notes.md",
            label: None,
            expiry_days: Some(7),
        },
    );
    assert!(matches!(
        create,
        Err(LinkError::Funnel(FunnelError::ApprovalRequired { .. }))
    ));
    assert_eq!(store.lock().unwrap().share_links().unwrap().len(), 1);
    assert_eq!(fake.config(), initial);

    // Recheck after the user approves Funnel: capability appears, port 10000 is
    // chosen and the existing 443/8443 Serve-private handlers stay private.
    fake.set_funnel_cap(true);
    let recheck = funnel_status(&fake, &store.lock().unwrap(), LINK_PORT, 1_800_000_000).unwrap();
    assert_eq!(recheck.state, FunnelStateKind::Ready);
    assert_eq!(recheck.funnel_port, Some(10000));
    let link = create_link(&fake, &store, &clock, "notes.md", None, Some(7)).unwrap();
    assert_eq!(link.target, "notes.md");
    let config = fake.config();
    assert_eq!(
        config.get("Web").unwrap().get("host.example.ts.net:443"),
        initial.get("Web").unwrap().get("host.example.ts.net:443")
    );
    assert_eq!(
        config.get("Web").unwrap().get("host.example.ts.net:8443"),
        initial.get("Web").unwrap().get("host.example.ts.net:8443")
    );
    assert!(!has_allow_funnel(&config, 443));
    assert!(!has_allow_funnel(&config, 8443));
    assert!(has_allow_funnel(&config, 10000));

    // Tailscale unavailable is reported, not silently treated as ready.
    fake.set_status_error();
    let unavailable = funnel_status(&fake, &store.lock().unwrap(), LINK_PORT, 1_800_000_000);
    assert!(matches!(
        unavailable,
        Err(FunnelError::Tailscale(TailscaleError::NotRunning))
    ));
}

#[test]
fn link_server_routes_pages_streaming_zip_headers_and_confinement() {
    let (temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello world").unwrap();
    let inbox = folder.join("Inbox");
    fs::create_dir_all(inbox.join("nested")).unwrap();
    fs::write(inbox.join("Q3 report.pdf"), b"%PDF-1.4 fake").unwrap();
    fs::write(inbox.join("notes.md"), b"folder notes").unwrap();
    fs::write(inbox.join("nested").join("inner.txt"), b"inner content").unwrap();
    let outside = temp.path().join("secret.txt");
    fs::write(&outside, b"TOP SECRET").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, inbox.join("escape.txt")).unwrap();

    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let file_link = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let folder_link = create_link(&fake, &store, clock.as_ref(), "Inbox", None, Some(7)).unwrap();

    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
    })
    .unwrap();
    let addr = server.local_addr();
    assert!(addr.ip().is_loopback());

    // File Recipient page.
    let page = http_get(addr, &format!("/s/{}", file_link.token));
    assert_eq!(page.status, 200);
    assert_security_headers(&page);
    assert!(page
        .header("content-type")
        .unwrap()
        .starts_with("text/html"));
    let page_text = page.body_text();
    assert!(page_text.contains("<h1 id=\"page-title\">notes.md</h1>"));
    assert!(page_text.contains("11 B"));
    assert!(page_text.contains("11 B · Shared with you"));
    assert!(page_text.contains(&format!("href=\"/s/{}/f/notes.md\"", file_link.token)));
    assert!(page_text.contains("This link works only while the Host is online."));
    assert!(!page_text.contains("<script"));
    assert!(!page_text.contains("fonts.googleapis"));

    // Folder Recipient page.
    let folder_page = http_get(addr, &format!("/s/{}", folder_link.token));
    assert_eq!(folder_page.status, 200);
    assert_security_headers(&folder_page);
    let folder_text = folder_page.body_text();
    assert!(folder_text.contains("<h1 id=\"page-title\">Inbox</h1>"));
    assert!(folder_text.contains("2 files"));
    assert!(folder_text.contains("Q3 report.pdf"));
    assert!(folder_text.contains("13 B"));
    assert!(!folder_text.contains("folder notes"));
    assert!(folder_text.contains(&format!(
        "href=\"/s/{}/f/Q3%20report.pdf\"",
        folder_link.token
    )));
    assert!(folder_text.contains("Download all (.zip)"));
    assert!(folder_text.contains(&format!("href=\"/s/{}/zip\"", folder_link.token)));
    assert!(folder_text.contains("Download all streams one .zip of this folder."));
    assert!(!folder_text.contains("escape.txt"));

    // Single file streaming (file link and folder-link file path).
    let file = http_get(addr, &format!("/s/{}/f/notes.md", file_link.token));
    assert_eq!(file.status, 200);
    assert_security_headers(&file);
    assert_eq!(file.body, b"hello world");
    assert_eq!(
        file.header("content-disposition"),
        Some("attachment; filename=\"notes.md\"")
    );
    assert_eq!(file.header("content-length"), Some("11"));

    let folder_file = http_get(addr, &format!("/s/{}/f/Q3%20report.pdf", folder_link.token));
    assert_eq!(folder_file.status, 200);
    assert_eq!(folder_file.body, b"%PDF-1.4 fake");
    let nested = http_get(
        addr,
        &format!("/s/{}/f/nested/inner.txt", folder_link.token),
    );
    assert_eq!(nested.status, 200);
    assert_eq!(nested.body, b"inner content");

    // Confinement and plain 404s.
    let traversal = http_get(addr, &format!("/s/{}/f/..%2Fsecret.txt", folder_link.token));
    assert_eq!(traversal.status, 404);
    assert_eq!(
        traversal.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(traversal.body_text(), "Not Found\n");
    assert_security_headers(&traversal);
    #[cfg(unix)]
    {
        let escaped = http_get(addr, &format!("/s/{}/f/escape.txt", folder_link.token));
        assert_eq!(escaped.status, 404);
        assert!(!escaped.body_text().contains("TOP SECRET"));
    }
    let dir = http_get(addr, &format!("/s/{}/f/nested", folder_link.token));
    assert_eq!(dir.status, 404);
    let missing = http_get(addr, &format!("/s/{}/f/nope.txt", folder_link.token));
    assert_eq!(missing.status, 404);
    let wrong_file_link_path = http_get(addr, &format!("/s/{}/f/other.md", file_link.token));
    assert_eq!(wrong_file_link_path.status, 404);
    for path in ["/", "/s", "/s/", "/s/abc/unknown", "/unknown"] {
        let response = http_get(addr, path);
        assert_eq!(response.status, 404, "path {path}");
        assert_eq!(
            response.header("content-type"),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(response.body_text(), "Not Found\n");
    }

    // Folder zip streaming: one stored zip with both files and nested file,
    // symlink outside excluded.
    let zip = http_get(addr, &format!("/s/{}/zip", folder_link.token));
    assert_eq!(zip.status, 200);
    assert_security_headers(&zip);
    assert_eq!(zip.header("content-type"), Some("application/zip"));
    assert_eq!(
        zip.header("content-disposition"),
        Some("attachment; filename=\"Inbox.zip\"")
    );
    let entries = read_stored_zip(&zip.body);
    let map: BTreeMap<String, Vec<u8>> = entries.into_iter().collect();
    assert_eq!(
        map.get("Q3 report.pdf").map(Vec::as_slice),
        Some(b"%PDF-1.4 fake".as_slice())
    );
    assert_eq!(
        map.get("notes.md").map(Vec::as_slice),
        Some(b"folder notes".as_slice())
    );
    assert_eq!(
        map.get("nested/inner.txt").map(Vec::as_slice),
        Some(b"inner content".as_slice())
    );
    assert!(!map.contains_key("escape.txt"));

    // Zip route on a file link is plain 404.
    let file_zip = http_get(addr, &format!("/s/{}/zip", file_link.token));
    assert_eq!(file_zip.status, 404);

    // Unavailable page identity: unknown, expired and revoked tokens all
    // return the same page and status.
    let unknown = http_get(addr, "/s/unknown-token");
    assert_eq!(unknown.status, 404);
    assert_security_headers(&unknown);
    assert!(unknown
        .body_text()
        .contains("This link is no longer available."));

    let expired_link = {
        let guard = store.lock().unwrap();
        create_download_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            DownloadLinkRequest {
                shared_folder_id: "documents",
                target: "notes.md",
                label: None,
                expiry_days: Some(1),
            },
        )
        .unwrap()
    };
    clock.advance(86_400);
    let expired = http_get(addr, &format!("/s/{}", expired_link.token));
    assert_eq!(expired.status, unknown.status);
    assert_eq!(expired.body, unknown.body);
    let expired_file = http_get(addr, &format!("/s/{}/f/notes.md", expired_link.token));
    assert_eq!(expired_file.status, unknown.status);
    assert_eq!(expired_file.body, unknown.body);

    let revoked = revoke_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        &file_link.id,
    )
    .unwrap();
    assert!(revoked.revoked);
    let revoked_page = http_get(addr, &format!("/s/{}", file_link.token));
    assert_eq!(revoked_page.status, unknown.status);
    assert_eq!(revoked_page.body, unknown.body);
    let revoked_file = http_get(addr, &format!("/s/{}/f/notes.md", file_link.token));
    assert_eq!(revoked_file.status, unknown.status);
    assert_eq!(revoked_file.body, unknown.body);

    server.shutdown();
}

#[test]
fn recipient_ip_uses_only_the_trusted_forwarded_for_header() {
    let mut headers = HeaderMap::new();
    assert_eq!(recipient_ip(&headers), "127.0.0.1");
    headers.insert("x-forwarded-for", "203.0.113.9, 10.0.0.1".parse().unwrap());
    headers.insert("x-real-ip", "198.51.100.7".parse().unwrap());
    assert_eq!(recipient_ip(&headers), "203.0.113.9");

    let mut absent = HeaderMap::new();
    absent.insert("x-real-ip", "198.51.100.7".parse().unwrap());
    absent.insert("forwarded", "for=198.51.100.8".parse().unwrap());
    assert_eq!(recipient_ip(&absent), "127.0.0.1");

    let mut invalid = HeaderMap::new();
    invalid.insert("x-forwarded-for", "not-an-ip".parse().unwrap());
    assert_eq!(recipient_ip(&invalid), "127.0.0.1");
}

#[test]
fn size_format_and_token_url_helpers() {
    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(11), "11 B");
    assert_eq!(format_size(1024), "1.0 KB");
    assert_eq!(format_size(14 * 1024), "14 KB");
    assert_eq!(format_size(2_516_582), "2.4 MB");
    assert_eq!(
        recipient_url("host.example.ts.net", 443, "abc"),
        "https://host.example.ts.net/s/abc"
    );
    assert_eq!(
        recipient_url("host.example.ts.net", 8443, "abc"),
        "https://host.example.ts.net:8443/s/abc"
    );
}
