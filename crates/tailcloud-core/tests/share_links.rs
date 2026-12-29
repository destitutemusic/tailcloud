use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::HeaderMap;
use serde_json::{json, Value};
use tailcloud_core::clock::{Clock, FixedClock};
use tailcloud_core::funnel::{
    funnel_command, funnel_status, sync_funnel, FunnelError, FunnelStateKind, FUNNEL_PORTS,
};
use tailcloud_core::links::{
    create_download_link, format_size, link_status, quit_warning, recipient_ip, recipient_url,
    reconcile_funnel_at_startup, revoke_link, set_link_password, start_link_server,
    DownloadLinkRequest, LinkError, LinkServerConfig, LinkStatus, StoreActiveLinks,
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
    create_link_with_password(fake, store, clock, target, label, expiry_days, None)
}

fn create_link_with_password(
    fake: &FakeFunnel,
    store: &Arc<Mutex<Store>>,
    clock: &FixedClock,
    target: &str,
    label: Option<&str>,
    expiry_days: Option<u32>,
    password: Option<&str>,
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
            password,
        },
    )
}

fn raw_http_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    parse_raw_http_response(&raw)
}

fn parse_raw_http_response(raw: &[u8]) -> HttpResponse {
    let header_end = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("HTTP response header separator");
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .expect("HTTP status code");
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    let mut body = raw[header_end + 4..].to_vec();
    let chunked = headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding")
            && value.to_ascii_lowercase().contains("chunked")
    });
    if chunked {
        body = decode_chunked(&body);
    }
    HttpResponse {
        status,
        headers,
        body,
    }
}

fn decode_chunked(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line_end) = data.windows(2).position(|window| window == b"\r\n") {
        let size_line = String::from_utf8_lossy(&data[..line_end]);
        let size = usize::from_str_radix(size_line.trim(), 16).unwrap_or(0);
        data = &data[line_end + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    out
}

fn form_body(password: &str) -> String {
    let mut encoded = String::new();
    for byte in password.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char)
            }
            b' ' => encoded.push('+'),
            byte => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("password={encoded}")
}

fn set_cookie_value(response: &HttpResponse) -> Option<String> {
    response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, value)| value.clone())
}

fn cookie_pair(set_cookie: &str) -> String {
    set_cookie
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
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
            password: None,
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
                password: None,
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

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

#[test]
fn password_set_change_remove_stores_only_argon2id_hashes_and_invalidates_sessions() {
    let (temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = FixedClock::new(1_800_000_000);

    let protected = create_link_with_password(
        &fake,
        &store,
        &clock,
        "notes.md",
        Some("protected"),
        Some(7),
        Some("hunter2-secret"),
    )
    .unwrap();
    let first_hash = protected.password_hash.clone().expect("hash stored");
    assert!(
        first_hash.starts_with("$argon2id$"),
        "hash was {first_hash}"
    );
    assert!(!first_hash.contains("hunter2-secret"));

    let second_protected = create_link_with_password(
        &fake,
        &store,
        &clock,
        "notes.md",
        None,
        Some(7),
        Some("hunter2-secret"),
    )
    .unwrap();
    let second_hash = second_protected.password_hash.clone().unwrap();
    assert_ne!(
        first_hash, second_hash,
        "each link must get a fresh per-link salt"
    );

    let unprotected = create_link(&fake, &store, &clock, "notes.md", None, Some(7)).unwrap();
    assert_eq!(unprotected.password_hash, None);
    assert_eq!(
        create_link_with_password(&fake, &store, &clock, "notes.md", None, Some(7), Some(""))
            .unwrap()
            .password_hash,
        None
    );

    {
        let guard = store.lock().unwrap();
        guard
            .insert_link_session("session-hash", &protected.id, 1_800_000_000, 1_800_003_600)
            .unwrap();
        assert!(guard.link_session("session-hash").unwrap().is_some());
    }

    let changed = {
        let guard = store.lock().unwrap();
        set_link_password(&guard, &protected.id, Some("new-secret-password")).unwrap()
    };
    let changed_hash = changed.password_hash.clone().unwrap();
    assert!(changed_hash.starts_with("$argon2id$"));
    assert_ne!(changed_hash, first_hash);
    assert!(!changed_hash.contains("new-secret-password"));
    {
        let guard = store.lock().unwrap();
        assert!(
            guard.link_session("session-hash").unwrap().is_none(),
            "changing the password must invalidate existing sessions"
        );
        guard
            .insert_link_session("session-two", &protected.id, 1_800_000_000, 1_800_003_600)
            .unwrap();
    }

    let removed = {
        let guard = store.lock().unwrap();
        set_link_password(&guard, &protected.id, None).unwrap()
    };
    assert_eq!(removed.password_hash, None);
    {
        let guard = store.lock().unwrap();
        assert!(
            guard.link_session("session-two").unwrap().is_none(),
            "removing the password must invalidate existing sessions"
        );
        assert!(matches!(
            set_link_password(&guard, "missing-link", Some("x")),
            Err(LinkError::LinkNotFound(_))
        ));
    }

    let db_bytes = fs::read(temp.path().join("tailcloud.sqlite3")).unwrap();
    assert!(!contains_bytes(&db_bytes, b"hunter2-secret"));
    assert!(!contains_bytes(&db_bytes, b"new-secret-password"));
}

#[test]
fn link_server_password_prompt_cookie_sessions_file_zip_and_invalidation() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"secret content").unwrap();
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    fs::write(inbox.join("a.txt"), b"alpha").unwrap();
    fs::write(inbox.join("Q3 report.pdf"), b"%PDF-1.4 fake").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let now = clock.now_epoch_secs();

    let file_link = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        Some("Protected file"),
        Some(7),
        Some("s3cret pass"),
    )
    .unwrap();
    let folder_link = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "Inbox",
        Some("Protected folder"),
        Some(7),
        Some("folder pass"),
    )
    .unwrap();
    let open_link = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
    })
    .unwrap();
    let addr = server.local_addr();

    // Unprotected link serves content directly and sets no cookie.
    let open_page = raw_http_request(addr, "GET", &format!("/s/{}", open_link.token), &[], "");
    assert_eq!(open_page.status, 200);
    assert!(open_page.body_text().contains("notes.md"));
    assert!(!open_page.body_text().contains("Enter the password"));
    assert!(set_cookie_value(&open_page).is_none());

    // Protected pages/files/zip show the prompt before any content.
    let prompt = raw_http_request(addr, "GET", &format!("/s/{}", file_link.token), &[], "");
    assert_eq!(prompt.status, 200);
    assert_security_headers(&prompt);
    let prompt_text = prompt.body_text();
    assert!(prompt_text.contains("Enter the password"));
    assert!(prompt_text.contains("This link is protected."));
    assert!(prompt_text.contains("type=\"password\""));
    assert!(prompt_text.contains("name=\"password\""));
    assert!(prompt_text.contains("Continue"));
    assert!(!prompt_text.contains("notes.md"));
    assert!(!prompt_text.contains("secret content"));
    assert!(set_cookie_value(&prompt).is_none());

    let protected_file_get = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", file_link.token),
        &[],
        "",
    );
    assert_eq!(protected_file_get.status, 200);
    assert!(protected_file_get
        .body_text()
        .contains("Enter the password"));
    assert!(!protected_file_get.body_text().contains("secret content"));
    assert!(protected_file_get
        .body_text()
        .contains(&format!("action=\"/s/{}/f/notes.md\"", file_link.token)));

    let protected_zip_get = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/zip", folder_link.token),
        &[],
        "",
    );
    assert_eq!(protected_zip_get.status, 200);
    assert!(protected_zip_get.body_text().contains("Enter the password"));
    assert!(!protected_zip_get.body_text().contains("alpha"));

    // Wrong password: prompt with error and no cookie.
    let wrong = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("wrong-password"),
    );
    assert_eq!(wrong.status, 200);
    assert_security_headers(&wrong);
    assert!(wrong.body_text().contains("Incorrect password. Try again."));
    assert!(set_cookie_value(&wrong).is_none());

    // Correct password: 303 redirect + scoped HttpOnly 1h cookie.
    let correct = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("s3cret pass"),
    );
    assert_eq!(correct.status, 303);
    assert_security_headers(&correct);
    assert_eq!(
        correct.header("location"),
        Some(format!("/s/{}", file_link.token).as_str())
    );
    let set_cookie = set_cookie_value(&correct).expect("session cookie set");
    assert!(set_cookie.contains(&format!("Path=/s/{}", file_link.token)));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Max-Age=3600"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(!set_cookie.contains("Secure"));
    let cookie = cookie_pair(&set_cookie);
    let cookie_value = cookie
        .strip_prefix("tc_session=")
        .expect("tc_session cookie");
    assert!(cookie_value.len() >= 40);
    assert!(cookie_value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'));

    // Cookie grants the file page and file download.
    let authed_page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(authed_page.status, 200);
    let authed_text = authed_page.body_text();
    assert!(authed_text.contains("notes.md"));
    assert!(!authed_text.contains("Enter the password"));

    let authed_file = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", file_link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(authed_file.status, 200);
    assert_eq!(authed_file.body, b"secret content");
    assert_eq!(
        authed_file.header("content-disposition"),
        Some("attachment; filename=\"notes.md\"")
    );

    // The session is scoped to this link: another protected link still prompts.
    let cross_link = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", folder_link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(cross_link.status, 200);
    assert!(cross_link.body_text().contains("Enter the password"));
    assert!(!cross_link.body_text().contains("Q3 report.pdf"));

    // HTTPS proxy header adds Secure to the cookie; folder auth unlocks zip.
    let folder_auth = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}/zip", folder_link.token),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("X-Forwarded-Proto", "https"),
        ],
        &form_body("folder pass"),
    );
    assert_eq!(folder_auth.status, 303);
    assert_eq!(
        folder_auth.header("location"),
        Some(format!("/s/{}/zip", folder_link.token).as_str())
    );
    let folder_set_cookie = set_cookie_value(&folder_auth).expect("folder cookie");
    assert!(folder_set_cookie.contains("HttpOnly"));
    assert!(folder_set_cookie.contains("Secure"));
    assert!(folder_set_cookie.contains(&format!("Path=/s/{}", folder_link.token)));
    let folder_cookie = cookie_pair(&folder_set_cookie);

    let folder_page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", folder_link.token),
        &[("Cookie", &folder_cookie)],
        "",
    );
    assert_eq!(folder_page.status, 200);
    assert!(folder_page.body_text().contains("Q3 report.pdf"));
    let folder_zip = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/zip", folder_link.token),
        &[("Cookie", &folder_cookie)],
        "",
    );
    assert_eq!(folder_zip.status, 200);
    assert_eq!(folder_zip.header("content-type"), Some("application/zip"));
    let entries = read_stored_zip(&folder_zip.body);
    let names: Vec<String> = entries.into_iter().map(|(name, _)| name).collect();
    assert!(names.contains(&"a.txt".to_string()));
    assert!(names.contains(&"Q3 report.pdf".to_string()));

    // Random/invalid cookie does not unlock.
    let invalid_cookie = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", "tc_session=not-a-real-session")],
        "",
    );
    assert!(invalid_cookie.body_text().contains("Enter the password"));

    // Session expires after ~1 h.
    clock.set(now + 3599);
    let still_valid = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(still_valid.status, 200);
    assert!(still_valid.body_text().contains("notes.md"));
    assert!(!still_valid.body_text().contains("Enter the password"));

    clock.set(now + 3601);
    let expired_session = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(expired_session.status, 200);
    assert!(expired_session.body_text().contains("Enter the password"));
    assert!(!expired_session.body_text().contains("notes.md"));

    // Changing the password invalidates existing sessions.
    let reauth = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("s3cret pass"),
    );
    assert_eq!(reauth.status, 303);
    let old_cookie = cookie_pair(&set_cookie_value(&reauth).unwrap());
    {
        let guard = store.lock().unwrap();
        set_link_password(&guard, &file_link.id, Some("new password")).unwrap();
    }
    let after_change = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", &old_cookie)],
        "",
    );
    assert_eq!(after_change.status, 200);
    assert!(after_change.body_text().contains("Enter the password"));

    let old_password_post = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("s3cret pass"),
    );
    assert_eq!(old_password_post.status, 200);
    assert!(old_password_post.body_text().contains("Incorrect password"));
    let new_password_post = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("new password"),
    );
    assert_eq!(new_password_post.status, 303);
    let new_cookie = cookie_pair(&set_cookie_value(&new_password_post).unwrap());

    // Removing the password unlocks the link (no cookie needed or set).
    {
        let guard = store.lock().unwrap();
        set_link_password(&guard, &file_link.id, None).unwrap();
    }
    let after_remove = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", file_link.token),
        &[("Cookie", &new_cookie)],
        "",
    );
    assert_eq!(after_remove.status, 200);
    assert!(after_remove.body_text().contains("notes.md"));
    assert!(!after_remove.body_text().contains("Enter the password"));
    assert!(set_cookie_value(&after_remove).is_none());

    // Unknown, revoked and expired protected links keep the unavailable page.
    let revoked_link = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        None,
        Some(7),
        Some("revoked pass"),
    )
    .unwrap();
    {
        let guard = store.lock().unwrap();
        revoke_link(&fake, &guard, clock.as_ref(), LINK_PORT, &revoked_link.id).unwrap();
    }
    let expired_link = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        None,
        Some(1),
        Some("expired pass"),
    )
    .unwrap();
    clock.advance(86_400);
    for token in [
        revoked_link.token.as_str(),
        expired_link.token.as_str(),
        "missing-token",
    ] {
        let response = raw_http_request(addr, "GET", &format!("/s/{token}"), &[], "");
        assert_eq!(response.status, 404);
        assert_security_headers(&response);
        let text = response.body_text();
        assert!(text.contains("This link is no longer available."));
        assert!(!text.contains("Enter the password"));
        assert!(set_cookie_value(&response).is_none());
    }

    server.shutdown();
}

#[test]
fn password_lockout_is_per_link_and_xff_ip_and_doubles_to_cap() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let link_a = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        None,
        Some(7),
        Some("right-password"),
    )
    .unwrap();
    let link_b = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        None,
        Some(7),
        Some("right-password"),
    )
    .unwrap();
    let link_c = create_link_with_password(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        None,
        Some(7),
        Some("fallback-password"),
    )
    .unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
    })
    .unwrap();
    let addr = server.local_addr();
    let ip = "203.0.113.10";
    let form_headers = [
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("X-Forwarded-For", ip),
    ];

    let expected_minutes = [1u64, 2, 4, 8, 15];
    let expected_seconds = [60i64, 120, 240, 480, 900];
    for (index, minutes) in expected_minutes.iter().enumerate() {
        for attempt in 1..=5 {
            let response = raw_http_request(
                addr,
                "POST",
                &format!("/s/{}", link_a.token),
                &form_headers,
                &form_body("wrong-password"),
            );
            assert_eq!(response.status, 200);
            let text = response.body_text();
            if attempt < 5 {
                assert!(
                    text.contains("Incorrect password. Try again."),
                    "cycle {index} attempt {attempt}: {text}"
                );
            } else {
                let expected = format!(
                    "Too many incorrect attempts. Try again in {minutes} minute{}.",
                    if *minutes == 1 { "" } else { "s" }
                );
                assert!(text.contains(&expected), "cycle {index}: {text}");
            }
            assert!(set_cookie_value(&response).is_none());
        }

        // While locked, even the correct password and GET prompt stay throttled.
        let locked_correct = raw_http_request(
            addr,
            "POST",
            &format!("/s/{}", link_a.token),
            &form_headers,
            &form_body("right-password"),
        );
        assert_eq!(locked_correct.status, 200);
        assert!(locked_correct
            .body_text()
            .contains("Too many incorrect attempts."));
        assert!(set_cookie_value(&locked_correct).is_none());
        let locked_get = raw_http_request(
            addr,
            "GET",
            &format!("/s/{}", link_a.token),
            &[("X-Forwarded-For", ip)],
            "",
        );
        assert_eq!(locked_get.status, 200);
        assert!(locked_get
            .body_text()
            .contains("Too many incorrect attempts."));

        if index == 0 {
            // Another XFF IP is not locked for the same link.
            let other_ip = raw_http_request(
                addr,
                "POST",
                &format!("/s/{}", link_a.token),
                &[
                    ("Content-Type", "application/x-www-form-urlencoded"),
                    ("X-Forwarded-For", "198.51.100.7"),
                ],
                &form_body("right-password"),
            );
            assert_eq!(other_ip.status, 303);
            assert!(set_cookie_value(&other_ip).is_some());

            // The same locked IP is not locked on another link.
            let other_link = raw_http_request(
                addr,
                "POST",
                &format!("/s/{}", link_b.token),
                &form_headers,
                &form_body("right-password"),
            );
            assert_eq!(other_link.status, 303);
            assert!(set_cookie_value(&other_link).is_some());
        }

        clock.advance(expected_seconds[index]);
    }

    // After the cap cycle and expiry, a successful auth resets the key state.
    clock.advance(900);
    let success = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", link_a.token),
        &form_headers,
        &form_body("right-password"),
    );
    assert_eq!(success.status, 303);
    assert!(set_cookie_value(&success).is_some());
    for attempt in 1..=5 {
        let response = raw_http_request(
            addr,
            "POST",
            &format!("/s/{}", link_a.token),
            &form_headers,
            &form_body("wrong-password"),
        );
        let text = response.body_text();
        if attempt < 5 {
            assert!(text.contains("Incorrect password. Try again."));
        } else {
            assert!(
                text.contains("Too many incorrect attempts. Try again in 1 minute."),
                "{text}"
            );
        }
    }

    // XFF absent falls back to 127.0.0.1; spoofed X-Real-IP is ignored.
    let mut last = None;
    for attempt in 1..=5 {
        let spoof = format!("198.51.100.{}", 30 + attempt);
        let response = raw_http_request(
            addr,
            "POST",
            &format!("/s/{}", link_c.token),
            &[
                ("Content-Type", "application/x-www-form-urlencoded"),
                ("X-Real-IP", &spoof),
            ],
            &form_body("wrong-password"),
        );
        all_assert_200(&response);
        if attempt == 5 {
            assert!(response
                .body_text()
                .contains("Too many incorrect attempts. Try again in 1 minute."));
        }
        last = Some(response);
    }
    assert!(last.is_some());
    let different_xff = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", link_c.token),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("X-Forwarded-For", "198.51.100.88"),
        ],
        &form_body("fallback-password"),
    );
    assert_eq!(different_xff.status, 303);
    let still_locked_with_spoof = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", link_c.token),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("X-Real-IP", "198.51.100.200"),
        ],
        &form_body("fallback-password"),
    );
    assert_eq!(still_locked_with_spoof.status, 200);
    assert!(still_locked_with_spoof
        .body_text()
        .contains("Too many incorrect attempts."));

    server.shutdown();
}

fn all_assert_200(response: &HttpResponse) {
    assert_eq!(response.status, 200);
}

#[test]
fn rate_limit_is_token_bucket_60_per_minute_burst_30_per_xff_ip() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let link = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
    })
    .unwrap();
    let addr = server.local_addr();
    let ip = "203.0.113.20";

    for index in 0..30 {
        let path = if index % 2 == 0 {
            format!("/s/{}", link.token)
        } else {
            format!("/s/{}/f/notes.md", link.token)
        };
        let response = raw_http_request(addr, "GET", &path, &[("X-Forwarded-For", ip)], "");
        assert_eq!(response.status, 200, "burst request {index}");
    }
    let limited = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", link.token),
        &[("X-Forwarded-For", ip)],
        "",
    );
    assert_eq!(limited.status, 429);
    assert_security_headers(&limited);
    assert_eq!(limited.body_text(), "Too Many Requests\n");
    assert_eq!(
        limited.header("content-type"),
        Some("text/plain; charset=utf-8")
    );

    // Different IP has its own bucket.
    let other_ip = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Forwarded-For", "203.0.113.21")],
        "",
    );
    assert_eq!(other_ip.status, 200);

    // First XFF entry is the trusted IP (comma-separated list keeps same bucket).
    let list_ip = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Forwarded-For", "203.0.113.20, 10.0.0.1")],
        "",
    );
    assert_eq!(list_ip.status, 429);

    // 1 token refills per second: one request after 1 s, then empty again.
    clock.advance(1);
    let refilled = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Forwarded-For", ip)],
        "",
    );
    assert_eq!(refilled.status, 200);
    let empty_again = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Forwarded-For", ip)],
        "",
    );
    assert_eq!(empty_again.status, 429);

    // After a minute the burst refills to 30 (not 60 instantly).
    clock.advance(60);
    for index in 0..30 {
        let response = raw_http_request(
            addr,
            "GET",
            &format!("/s/{}", link.token),
            &[("X-Forwarded-For", ip)],
            "",
        );
        assert_eq!(response.status, 200, "refilled request {index}");
    }
    let limited_after_refill = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Forwarded-For", ip)],
        "",
    );
    assert_eq!(limited_after_refill.status, 429);

    // XFF absent falls back to 127.0.0.1 and ignores spoofed X-Real-IP.
    for index in 0..30 {
        let spoof = format!("198.51.100.{}", index + 1);
        let response = raw_http_request(
            addr,
            "GET",
            &format!("/s/{}", link.token),
            &[("X-Real-IP", &spoof)],
            "",
        );
        assert_eq!(response.status, 200, "fallback request {index}");
    }
    let fallback_limited = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("X-Real-IP", "198.51.100.200")],
        "",
    );
    assert_eq!(fallback_limited.status, 429);
    assert_security_headers(&fallback_limited);

    server.shutdown();
}
