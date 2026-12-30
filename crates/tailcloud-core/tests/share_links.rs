use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use http::HeaderMap;
use serde_json::{json, Value};
use tailcloud_core::clock::{Clock, FixedClock};
use tailcloud_core::funnel::{
    funnel_command, funnel_status, sync_funnel, FunnelError, FunnelStateKind, FUNNEL_PORTS,
};
use tailcloud_core::links::{
    clear_link_log, create_download_link, create_drop_link, delete_link, edit_link, format_size,
    is_upload_part_filename, link_log, link_status, quit_warning, recipient_ip, recipient_url,
    reconcile_funnel_at_startup, required_free_floor, revoke_link, set_link_password,
    start_link_server, DiskSpace, DiskSpaceReader, DownloadLinkRequest, EditLinkRequest,
    ExpiryUpdate, LinkError, LinkNotifier, LinkServerConfig, LinkStatus, NoopNotifier,
    PasswordUpdate, StoreActiveLinks, UPLOAD_PART_PREFIX, UPLOAD_PART_SUFFIX,
};
use tailcloud_core::store::{
    LinkRequestPolicy, ShareLink, SharedFolder, Store, KIND_DOWNLOAD, KIND_DROP, TARGET_KIND_FILE,
    TARGET_KIND_FOLDER,
};
use tailcloud_core::tailscale::{
    ServeConfigSnapshot, TailscaleAdapter, TailscaleError, TailscaleStatus,
};

const LINK_PORT: u16 = 41234;
const HOST_DNS: &str = "host.example.ts.net";

struct TestDiskSpace {
    space: Mutex<DiskSpace>,
}

impl TestDiskSpace {
    fn new(space: DiskSpace) -> Self {
        Self {
            space: Mutex::new(space),
        }
    }

    fn set(&self, space: DiskSpace) {
        *self.space.lock().unwrap() = space;
    }
}

impl DiskSpaceReader for TestDiskSpace {
    fn read(&self, _path: &Path) -> io::Result<DiskSpace> {
        Ok(*self.space.lock().unwrap())
    }
}

fn spacious_disk_space() -> Arc<dyn DiskSpaceReader> {
    Arc::new(TestDiskSpace::new(DiskSpace {
        total_bytes: 1_000_000_000_000,
        available_bytes: 900_000_000_000,
    }))
}

#[derive(Clone, Default)]
struct FakeNotifier {
    alerts: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeNotifier {
    fn new() -> Self {
        Self::default()
    }

    fn alerts(&self) -> Vec<(String, String)> {
        self.alerts.lock().unwrap().clone()
    }
}

impl LinkNotifier for FakeNotifier {
    fn notify(&self, title: &str, body: &str) {
        self.alerts
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }
}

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
    raw_http_request_bytes(addr, method, path, headers, body.as_bytes())
}

fn raw_http_request_bytes(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    stream.flush().unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    parse_raw_http_response(&raw)
}

fn multipart_body(boundary: &str, parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (filename, content) in parts {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

const TEST_BOUNDARY: &str = "----tailcloud-test-boundary";

fn upload_request(
    addr: SocketAddr,
    token: &str,
    filename: &str,
    content: &[u8],
    extra_headers: &[(&str, &str)],
) -> HttpResponse {
    upload_multiple_request(addr, token, &[(filename, content)], extra_headers)
}

fn upload_multiple_request(
    addr: SocketAddr,
    token: &str,
    parts: &[(&str, &[u8])],
    extra_headers: &[(&str, &str)],
) -> HttpResponse {
    let body = multipart_body(TEST_BOUNDARY, parts);
    let content_type = format!("multipart/form-data; boundary={TEST_BOUNDARY}");
    let mut headers = vec![("Content-Type", content_type.as_str())];
    headers.extend_from_slice(extra_headers);
    raw_http_request_bytes(addr, "POST", &format!("/s/{token}/u"), &headers, &body)
}

struct PartialUpload {
    stream: TcpStream,
    remaining: Vec<u8>,
}

impl PartialUpload {
    fn finish(mut self) -> HttpResponse {
        self.stream.write_all(&self.remaining).unwrap();
        self.stream.flush().unwrap();
        let mut raw = Vec::new();
        self.stream.read_to_end(&mut raw).unwrap();
        parse_raw_http_response(&raw)
    }

    fn abort(self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

fn start_partial_upload(
    addr: SocketAddr,
    token: &str,
    filename: &str,
    partial: &[u8],
    rest: &[u8],
    extra_headers: &[(&str, &str)],
) -> PartialUpload {
    let prefix = format!(
        "--{TEST_BOUNDARY}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let mut full_body = Vec::new();
    full_body.extend_from_slice(prefix.as_bytes());
    full_body.extend_from_slice(partial);
    full_body.extend_from_slice(rest);
    full_body.extend_from_slice(format!("\r\n--{TEST_BOUNDARY}--\r\n").as_bytes());
    let split_at = prefix.len() + partial.len();
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let mut request = format!(
        "POST /s/{token}/u HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary={TEST_BOUNDARY}\r\nContent-Length: {}\r\n",
        full_body.len()
    );
    for (name, value) in extra_headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream.write_all(&full_body[..split_at]).unwrap();
    stream.flush().unwrap();
    PartialUpload {
        stream,
        remaining: full_body[split_at..].to_vec(),
    }
}

fn part_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(is_upload_part_filename)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    condition()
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
                requested_by: None,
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
    let outside_dir = temp.path().join("outside-dir");
    fs::create_dir(&outside_dir).unwrap();
    fs::write(outside_dir.join("leak.txt"), b"LEAK").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, inbox.join("escape.txt")).unwrap();
        std::os::unix::fs::symlink(&outside_dir, inbox.join("escape-dir")).unwrap();
    }

    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let file_link = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let folder_link = create_link(&fake, &store, clock.as_ref(), "Inbox", None, Some(7)).unwrap();

    // Symlink targets pointing outside the link's root are refused at link
    // creation, not just hidden from listings/downloads.
    #[cfg(unix)]
    {
        assert!(matches!(
            create_link(
                &fake,
                &store,
                clock.as_ref(),
                "Inbox/escape.txt",
                None,
                Some(7)
            ),
            Err(LinkError::InvalidTarget(_))
        ));
        assert!(matches!(
            create_link(
                &fake,
                &store,
                clock.as_ref(),
                "Inbox/escape-dir/leak.txt",
                None,
                Some(7)
            ),
            Err(LinkError::InvalidTarget(_))
        ));
        assert!(matches!(
            create_drop_link(
                &fake,
                &store.lock().unwrap(),
                clock.as_ref(),
                LINK_PORT,
                DownloadLinkRequest {
                    shared_folder_id: "documents",
                    target: "Inbox/escape-dir",
                    label: None,
                    expiry_days: Some(7),
                    password: None,
                },
            ),
            Err(LinkError::InvalidTarget(_))
        ));
    }

    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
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
        set_link_password(&guard, &clock, &protected.id, Some("new-secret-password")).unwrap()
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
        set_link_password(&guard, &clock, &protected.id, None).unwrap()
    };
    assert_eq!(removed.password_hash, None);
    {
        let guard = store.lock().unwrap();
        assert!(
            guard.link_session("session-two").unwrap().is_none(),
            "removing the password must invalidate existing sessions"
        );
        assert!(matches!(
            set_link_password(&guard, &clock, "missing-link", Some("x")),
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
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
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

    // Correct password: 303 redirect + scoped HttpOnly Secure 1h cookie even
    // when a client-supplied X-Forwarded-Proto tries to claim plain HTTP.
    let correct = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", file_link.token),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("X-Forwarded-Proto", "http"),
        ],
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
    assert!(set_cookie.contains("Secure"));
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

    // Folder auth unlocks zip and sets the same Secure scoped cookie.
    let folder_auth = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}/zip", folder_link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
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
        set_link_password(&guard, clock.as_ref(), &file_link.id, Some("new password")).unwrap();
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
        set_link_password(&guard, clock.as_ref(), &file_link.id, None).unwrap();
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
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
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
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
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

#[test]
fn drop_link_creation_requires_folder_target_and_reuses_password_funnel_model() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    fs::create_dir(folder.join("Inbox")).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = FixedClock::new(1_800_000_000);

    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        &clock,
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: Some("Send files"),
            expiry_days: Some(7),
            password: Some("drop-secret"),
        },
    )
    .unwrap();
    assert_eq!(drop.kind, KIND_DROP);
    assert_eq!(drop.target, "Inbox");
    assert_eq!(drop.target_kind, TARGET_KIND_FOLDER);
    assert_eq!(drop.label.as_deref(), Some("Send files"));
    assert_eq!(drop.expires_at, Some(1_800_000_000 + 7 * 86_400));
    let hash = drop.password_hash.as_deref().unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains("drop-secret"));
    let config = fake.config();
    assert_eq!(
        mount_proxy(&config, 10000),
        Some(format!("http://127.0.0.1:{LINK_PORT}"))
    );
    assert!(!has_allow_funnel(&config, 443));
    assert!(!has_allow_funnel(&config, 8443));

    assert!(matches!(
        create_drop_link(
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
        ),
        Err(LinkError::TargetNotFolder(_))
    ));

    let open_drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        &clock,
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: None,
            password: None,
        },
    )
    .unwrap();
    assert_eq!(open_drop.kind, KIND_DROP);
    assert_eq!(open_drop.password_hash, None);
    assert_eq!(open_drop.expires_at, None);

    let download = create_link(&fake, &store, &clock, "notes.md", None, Some(7)).unwrap();
    assert_eq!(download.kind, KIND_DOWNLOAD);
    let guard = store.lock().unwrap();
    let links = guard.share_links_for("documents").unwrap();
    assert_eq!(links.len(), 3);
    assert_eq!(
        guard
            .active_share_link_count(clock.now_epoch_secs())
            .unwrap(),
        3
    );
}

#[test]
fn drop_page_uploads_lands_files_collisions_sanitisation_and_download_links_unaffected() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"download notes").unwrap();
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    fs::write(inbox.join("secret-existing.txt"), b"existing secret").unwrap();
    fs::write(inbox.join("notes.txt"), b"existing notes").unwrap();
    fs::write(inbox.join("README"), b"existing readme").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let download = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();

    let page = raw_http_request(addr, "GET", &format!("/s/{}", drop.token), &[], "");
    assert_eq!(page.status, 200);
    assert_security_headers(&page);
    let csp = page.header("content-security-policy").unwrap();
    assert!(csp.contains("script-src 'self' 'sha256-"), "CSP was {csp}");
    let html = page.body_text();
    assert!(html.contains("Upload files to Inbox"));
    assert!(html.contains("Choose files to send. You cannot see what is already in this folder."));
    assert!(html.contains("Uploads are untrusted and are not antivirus-scanned in v1."));
    assert!(html.contains("Choose files"));
    assert!(html.contains("type=\"file\""));
    assert!(html.contains("multiple"));
    assert!(html.contains(">Done</button>"));
    assert!(html.contains(
        "Files keep their names; an existing name becomes name (1).ext. Uploads are refused if free disk would drop below 1 GB or 5%, and at most 4 uploads run at once."
    ));
    assert!(!html.contains("secret-existing.txt"));
    assert!(!html.contains("existing secret"));
    assert!(!html.contains("notes.txt"));
    assert!(!html.contains("README"));
    assert!(!html.contains(&folder.to_string_lossy().to_string()));

    // Drop links cannot serve folder contents; download links still work.
    for path in [
        format!("/s/{}/f/secret-existing.txt", drop.token),
        format!("/s/{}/zip", drop.token),
        format!("/s/{}/u", drop.token),
    ] {
        let response = raw_http_request(addr, "GET", &path, &[], "");
        assert_eq!(response.status, 404, "path {path}");
    }
    let download_page = raw_http_request(addr, "GET", &format!("/s/{}", download.token), &[], "");
    assert_eq!(download_page.status, 200);
    assert_eq!(
        download_page.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert!(download_page.body_text().contains("notes.md"));
    assert!(!download_page.body_text().contains("Upload files to"));

    // Single upload lands in the target folder.
    let uploaded = upload_request(addr, &drop.token, "hello.txt", b"hello upload", &[]);
    assert_eq!(uploaded.status, 200, "{}", uploaded.body_text());
    assert_security_headers(&uploaded);
    assert_eq!(uploaded.header("content-type"), Some("application/json"));
    let json: Value = serde_json::from_slice(&uploaded.body).unwrap();
    assert_eq!(json["files"][0]["storedAs"], "hello.txt");
    assert_eq!(json["files"][0]["size"], 12);
    assert_eq!(fs::read(inbox.join("hello.txt")).unwrap(), b"hello upload");
    assert!(!folder.join("hello.txt").exists());
    assert!(part_files(&inbox).is_empty());

    // Collisions: name (1).ext, name (2).ext and extension-less name (1).
    let first_collision =
        upload_request(addr, &drop.token, "notes.txt", b"uploaded notes one", &[]);
    assert_eq!(first_collision.status, 200);
    let json: Value = serde_json::from_slice(&first_collision.body).unwrap();
    assert_eq!(json["files"][0]["storedAs"], "notes (1).txt");
    assert_eq!(
        fs::read(inbox.join("notes.txt")).unwrap(),
        b"existing notes"
    );
    assert_eq!(
        fs::read(inbox.join("notes (1).txt")).unwrap(),
        b"uploaded notes one"
    );

    let second_collision =
        upload_request(addr, &drop.token, "notes.txt", b"uploaded notes two", &[]);
    assert_eq!(second_collision.status, 200);
    let json: Value = serde_json::from_slice(&second_collision.body).unwrap();
    assert_eq!(json["files"][0]["storedAs"], "notes (2).txt");
    assert_eq!(
        fs::read(inbox.join("notes (2).txt")).unwrap(),
        b"uploaded notes two"
    );

    let no_ext = upload_request(addr, &drop.token, "README", b"uploaded readme", &[]);
    assert_eq!(no_ext.status, 200);
    let json: Value = serde_json::from_slice(&no_ext.body).unwrap();
    assert_eq!(json["files"][0]["storedAs"], "README (1)");
    assert_eq!(fs::read(inbox.join("README")).unwrap(), b"existing readme");
    assert_eq!(
        fs::read(inbox.join("README (1)")).unwrap(),
        b"uploaded readme"
    );

    let spaced = upload_request(
        addr,
        &drop.token,
        "Q3 report (final).pdf",
        b"pdf bytes",
        &[],
    );
    assert_eq!(spaced.status, 200);
    assert_eq!(
        fs::read(inbox.join("Q3 report (final).pdf")).unwrap(),
        b"pdf bytes"
    );

    // Multiple files in one multipart request.
    let multiple = upload_multiple_request(
        addr,
        &drop.token,
        &[("multi-a.txt", b"AAA"), ("multi-b.txt", b"BBB")],
        &[],
    );
    assert_eq!(multiple.status, 200);
    assert_eq!(fs::read(inbox.join("multi-a.txt")).unwrap(), b"AAA");
    assert_eq!(fs::read(inbox.join("multi-b.txt")).unwrap(), b"BBB");

    // Unsafe names are rejected and never escape the target folder.
    for bad_name in [
        "../evil.txt",
        "dir/evil.txt",
        "dir\\evil.txt",
        ".",
        "..",
        "bad\u{0}name.txt",
        "bad\u{1}name.txt",
    ] {
        let response = upload_request(addr, &drop.token, bad_name, b"bad", &[]);
        assert_eq!(response.status, 400, "bad filename {bad_name:?}");
        assert!(!inbox.join("evil.txt").exists());
        assert!(!folder.join("evil.txt").exists());
        assert!(!folder.join("dir").exists());
        assert!(part_files(&inbox).is_empty());
    }
    let overlong = "a".repeat(256);
    for bad_name in ["   ", overlong.as_str()] {
        let response = upload_request(addr, &drop.token, bad_name, b"bad", &[]);
        assert_eq!(response.status, 400, "bad filename {bad_name:?}");
        assert!(part_files(&inbox).is_empty());
    }

    // Missing/invalid multipart body is refused with no file.
    let invalid = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}/u", drop.token),
        &[("Content-Type", "application/json")],
        "{}",
    );
    assert_eq!(invalid.status, 400);
    assert!(part_files(&inbox).is_empty());

    server.shutdown();
}

#[test]
fn drop_upload_password_gate_lockout_and_cookie_scope() {
    let (_temp, store, folder) = setup_store("Documents");
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: Some("drop-pass"),
        },
    )
    .unwrap();
    let other = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: Some("other-pass"),
        },
    )
    .unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();
    let ip = "203.0.113.33";

    let prompt = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", drop.token),
        &[("X-Forwarded-For", ip)],
        "",
    );
    assert_eq!(prompt.status, 200);
    assert_security_headers(&prompt);
    assert!(prompt.body_text().contains("Enter the password"));
    assert!(!prompt.body_text().contains("Upload files to"));

    // 5 wrong passwords lock out the Drop Link prompt.
    for attempt in 1..=5 {
        let response = raw_http_request(
            addr,
            "POST",
            &format!("/s/{}", drop.token),
            &[
                ("Content-Type", "application/x-www-form-urlencoded"),
                ("X-Forwarded-For", ip),
            ],
            &form_body("wrong"),
        );
        assert_eq!(response.status, 200);
        if attempt == 5 {
            assert!(response
                .body_text()
                .contains("Too many incorrect attempts. Try again in 1 minute."));
        }
    }
    clock.advance(60);

    let auth = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", drop.token),
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("X-Forwarded-For", ip),
            ("X-Forwarded-Proto", "https"),
        ],
        &form_body("drop-pass"),
    );
    assert_eq!(auth.status, 303);
    assert_eq!(
        auth.header("location"),
        Some(format!("/s/{}", drop.token).as_str())
    );
    let set_cookie = set_cookie_value(&auth).expect("drop session cookie");
    assert!(set_cookie.contains(&format!("Path=/s/{}", drop.token)));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Max-Age=3600"));
    assert!(set_cookie.contains("Secure"));
    let cookie = cookie_pair(&set_cookie);

    let page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", drop.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(page.status, 200);
    assert!(page.body_text().contains("Upload files to Inbox"));

    // Upload without a cookie is rejected and leaves no file.
    let no_cookie = upload_request(addr, &drop.token, "nocookie.txt", b"nope", &[]);
    assert_eq!(no_cookie.status, 401);
    assert_security_headers(&no_cookie);
    assert!(!inbox.join("nocookie.txt").exists());
    assert!(part_files(&inbox).is_empty());

    // Cookie scoped to /s/<token> does not unlock another Drop Link.
    let other_page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", other.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(other_page.status, 200);
    assert!(other_page.body_text().contains("Enter the password"));
    let other_upload = upload_request(
        addr,
        &other.token,
        "wrong-link.txt",
        b"nope",
        &[("Cookie", &cookie)],
    );
    assert_eq!(other_upload.status, 401);
    assert!(!inbox.join("wrong-link.txt").exists());

    // Cookie allows upload through /u.
    let uploaded = upload_request(
        addr,
        &drop.token,
        "cookie.txt",
        b"with cookie",
        &[("Cookie", &cookie)],
    );
    assert_eq!(uploaded.status, 200, "{}", uploaded.body_text());
    assert_eq!(fs::read(inbox.join("cookie.txt")).unwrap(), b"with cookie");

    // Session expires after ~1 h.
    clock.advance(3601);
    let expired_page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", drop.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(expired_page.status, 200);
    assert!(expired_page.body_text().contains("Enter the password"));
    let expired_upload = upload_request(
        addr,
        &drop.token,
        "expired.txt",
        b"nope",
        &[("Cookie", &cookie)],
    );
    assert_eq!(expired_upload.status, 401);
    assert!(!inbox.join("expired.txt").exists());

    server.shutdown();
}

#[test]
fn drop_upload_rate_limit_applies_to_page_and_u_using_xff() {
    let (_temp, store, folder) = setup_store("Documents");
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();
    let ip = "203.0.113.44";

    for index in 0..30 {
        let response = raw_http_request(
            addr,
            "GET",
            &format!("/s/{}", drop.token),
            &[("X-Forwarded-For", ip)],
            "",
        );
        assert_eq!(response.status, 200, "drop page request {index}");
    }
    let limited_upload = upload_request(
        addr,
        &drop.token,
        "limited.txt",
        b"no",
        &[("X-Forwarded-For", ip)],
    );
    assert_eq!(limited_upload.status, 429);
    assert_security_headers(&limited_upload);
    assert_eq!(limited_upload.body_text(), "Too Many Requests\n");
    assert!(!inbox.join("limited.txt").exists());

    // Other XFF IP has its own bucket and can upload.
    let other_ip_upload = upload_request(
        addr,
        &drop.token,
        "allowed.txt",
        b"yes",
        &[("X-Forwarded-For", "203.0.113.45")],
    );
    assert_eq!(other_ip_upload.status, 200);
    assert_eq!(fs::read(inbox.join("allowed.txt")).unwrap(), b"yes");

    // XFF absent falls back to 127.0.0.1 and ignores spoofed X-Real-IP.
    for index in 0..30 {
        let spoof = format!("198.51.100.{}", index + 1);
        let response = raw_http_request(
            addr,
            "GET",
            &format!("/s/{}", drop.token),
            &[("X-Real-IP", &spoof)],
            "",
        );
        assert_eq!(response.status, 200, "fallback drop page {index}");
    }
    let fallback_limited = upload_request(
        addr,
        &drop.token,
        "fallback-limited.txt",
        b"no",
        &[("X-Real-IP", "198.51.100.200")],
    );
    assert_eq!(fallback_limited.status, 429);
    assert!(!inbox.join("fallback-limited.txt").exists());

    server.shutdown();
}

#[test]
fn drop_upload_streams_large_file_cleans_aborted_and_startup_orphans() {
    let (_temp, store, folder) = setup_store("Documents");
    let inbox = folder.join("Inbox");
    let nested = inbox.join("nested");
    fs::create_dir_all(&nested).unwrap();
    let orphan_inbox = inbox.join(format!("{UPLOAD_PART_PREFIX}orphan1{UPLOAD_PART_SUFFIX}"));
    let orphan_nested = nested.join(format!("{UPLOAD_PART_PREFIX}orphan2{UPLOAD_PART_SUFFIX}"));
    let orphan_root = folder.join(format!("{UPLOAD_PART_PREFIX}root{UPLOAD_PART_SUFFIX}"));
    let user_part = inbox.join("notes.part");
    let user_tailcloud_named = inbox.join(".tailcloud-upload-keep.txt");
    let user_nested_part = nested.join("user-upload.part");
    fs::write(&orphan_inbox, b"orphan").unwrap();
    fs::write(&orphan_nested, b"orphan").unwrap();
    fs::write(&orphan_root, b"orphan").unwrap();
    fs::write(&user_part, b"keep me").unwrap();
    fs::write(&user_tailcloud_named, b"keep me too").unwrap();
    fs::write(&user_nested_part, b"keep nested").unwrap();

    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    // Starting the link server runs orphan cleanup for TailCloud .part files only.
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();
    assert!(!orphan_inbox.exists());
    assert!(!orphan_nested.exists());
    assert!(!orphan_root.exists());
    assert!(user_part.exists());
    assert!(user_tailcloud_named.exists());
    assert!(user_nested_part.exists());

    // Multi-megabyte streaming upload arrives intact.
    let big: Vec<u8> = (0..3 * 1024 * 1024)
        .map(|index| (index % 251) as u8)
        .collect();
    let big_response = upload_request(addr, &drop.token, "big.bin", &big, &[]);
    assert_eq!(big_response.status, 200, "{}", big_response.body_text());
    let stored = fs::read(inbox.join("big.bin")).unwrap();
    assert_eq!(stored.len(), big.len());
    assert_eq!(stored, big);
    assert!(part_files(&inbox).is_empty());

    // Interrupted upload leaves no partial final file and no .part file.
    let aborted = start_partial_upload(
        addr,
        &drop.token,
        "aborted.txt",
        b"partial payload",
        b"rest of payload",
        &[],
    );
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox).len() == 1
    }));
    aborted.abort();
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox).is_empty() && !inbox.join("aborted.txt").exists()
    }));
    assert!(!inbox.join("aborted.txt").exists());
    assert!(part_files(&inbox).is_empty());

    server.shutdown();
}

#[test]
fn drop_upload_disk_floor_uses_larger_of_one_gib_or_five_percent() {
    const GIB: u64 = 1024 * 1024 * 1024;
    assert_eq!(
        required_free_floor(DiskSpace {
            total_bytes: 10 * GIB,
            available_bytes: 0,
        }),
        GIB
    );
    assert_eq!(
        required_free_floor(DiskSpace {
            total_bytes: 20 * GIB,
            available_bytes: 0,
        }),
        GIB
    );
    assert_eq!(
        required_free_floor(DiskSpace {
            total_bytes: 100 * GIB,
            available_bytes: 0,
        }),
        5 * GIB
    );

    let (_temp, store, folder) = setup_store("Documents");
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let disk = Arc::new(TestDiskSpace::new(DiskSpace {
        total_bytes: 10 * GIB,
        available_bytes: GIB - 1,
    }));
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: disk.clone(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();

    // Below floor before starting: refused with no temp or final file.
    let refused_before = upload_request(addr, &drop.token, "before.txt", b"hello", &[]);
    assert_eq!(refused_before.status, 507);
    assert_security_headers(&refused_before);
    assert!(!inbox.join("before.txt").exists());
    assert!(part_files(&inbox).is_empty());

    // Enough at preflight but the file size crosses the floor during upload.
    disk.set(DiskSpace {
        total_bytes: 10 * GIB,
        available_bytes: GIB + 10,
    });
    let payload = vec![b'x'; 100];
    let refused_during = upload_request(addr, &drop.token, "during.txt", &payload, &[]);
    assert_eq!(refused_during.status, 507);
    assert!(refused_during.body_text().contains("disk_full"));
    assert!(!inbox.join("during.txt").exists());
    assert!(part_files(&inbox).is_empty());

    // Plenty of space: upload succeeds.
    disk.set(DiskSpace {
        total_bytes: 10 * GIB,
        available_bytes: 2 * GIB,
    });
    let allowed = upload_request(addr, &drop.token, "allowed.txt", &payload, &[]);
    assert_eq!(allowed.status, 200);
    assert_eq!(fs::read(inbox.join("allowed.txt")).unwrap(), payload);

    server.shutdown();
}

#[test]
fn drop_upload_concurrency_is_four_per_link_and_same_name_uploads_are_atomic() {
    let (_temp, store, folder) = setup_store("Documents");
    let inbox_a = folder.join("InboxA");
    let inbox_b = folder.join("InboxB");
    fs::create_dir(&inbox_a).unwrap();
    fs::create_dir(&inbox_b).unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let drop_a = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "InboxA",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let drop_b = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "InboxB",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();

    // Two concurrent same-name uploads never clobber each other.
    let same_one = start_partial_upload(addr, &drop_b.token, "same.txt", b"first", b"-upload", &[]);
    let same_two =
        start_partial_upload(addr, &drop_b.token, "same.txt", b"second", b"-upload", &[]);
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox_b).len() == 2
    }));
    let first = std::thread::spawn(move || same_one.finish());
    let second = std::thread::spawn(move || same_two.finish());
    let first_response = first.join().unwrap();
    let second_response = second.join().unwrap();
    assert_eq!(first_response.status, 200, "{}", first_response.body_text());
    assert_eq!(
        second_response.status,
        200,
        "{}",
        second_response.body_text()
    );
    assert!(part_files(&inbox_b).is_empty());
    let first_contents = fs::read(inbox_b.join("same.txt")).unwrap();
    let second_contents = fs::read(inbox_b.join("same (1).txt")).unwrap();
    let mut contents = vec![first_contents, second_contents];
    contents.sort();
    let mut expected = vec![b"first-upload".to_vec(), b"second-upload".to_vec()];
    expected.sort();
    assert_eq!(contents, expected);

    // Four concurrent uploads for link A are held open.
    let mut held = Vec::new();
    for name in ["hold-1.txt", "hold-2.txt", "hold-3.txt", "hold-4.txt"] {
        held.push(start_partial_upload(
            addr,
            &drop_a.token,
            name,
            b"part",
            b"-rest",
            &[],
        ));
    }
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox_a).len() == 4
    }));

    // 5th upload for link A is refused cleanly; link B remains independent.
    let fifth = upload_request(addr, &drop_a.token, "blocked.txt", b"no", &[]);
    assert_eq!(fifth.status, 429);
    assert_security_headers(&fifth);
    assert!(fifth.body_text().contains("too_many_uploads"));
    assert!(!inbox_a.join("blocked.txt").exists());
    assert_eq!(part_files(&inbox_a).len(), 4);

    let other_link = upload_request(addr, &drop_b.token, "other-link.txt", b"yes", &[]);
    assert_eq!(other_link.status, 200, "{}", other_link.body_text());
    assert_eq!(fs::read(inbox_b.join("other-link.txt")).unwrap(), b"yes");

    // Finishing one held upload releases the permit for link A.
    let finished = held.pop().unwrap().finish();
    assert_eq!(finished.status, 200, "{}", finished.body_text());
    assert_eq!(fs::read(inbox_a.join("hold-4.txt")).unwrap(), b"part-rest");
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox_a).len() == 3
    }));
    let after_release = upload_request(addr, &drop_a.token, "after-release.txt", b"ok", &[]);
    assert_eq!(after_release.status, 200, "{}", after_release.body_text());
    assert_eq!(fs::read(inbox_a.join("after-release.txt")).unwrap(), b"ok");

    // Aborting the remaining held uploads releases permits and removes temp files.
    for upload in held {
        upload.abort();
    }
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox_a).is_empty()
    }));
    for name in ["hold-1.txt", "hold-2.txt", "hold-3.txt"] {
        assert!(!inbox_a.join(name).exists());
    }

    server.shutdown();
}

#[test]
fn host_management_edits_expiry_password_logs_and_funnel_across_restart() {
    let (temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let link = create_link(
        &fake,
        &store,
        clock.as_ref(),
        "notes.md",
        Some("Original"),
        Some(1),
    )
    .unwrap();
    assert_eq!(
        mount_proxy(&fake.config(), 10000).as_deref(),
        Some("http://127.0.0.1:41234")
    );

    // Creation logs `created` with the target name.
    {
        let guard = store.lock().unwrap();
        let events = link_log(&guard, &link.id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "created");
        assert_eq!(events[0].name.as_deref(), Some("notes.md"));
        assert_eq!(events[0].timestamp, 1_800_000_000);
        assert_eq!(events[0].completed, None);
    }

    // A label-only edit keeps expiry, does not touch the Funnel mount and
    // does not add a lifecycle event.
    let sets_before = fake.set_calls().len();
    {
        let guard = store.lock().unwrap();
        let edited = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Renamed"),
                expiry: ExpiryUpdate::Keep,
                password: PasswordUpdate::Keep,
            },
        )
        .unwrap();
        assert_eq!(edited.label.as_deref(), Some("Renamed"));
        assert_eq!(edited.expires_at, link.expires_at);
        assert_eq!(link_log(&guard, &link.id).unwrap().len(), 1);
    }
    assert_eq!(fake.set_calls().len(), sets_before);

    // Setting a password stores only an Argon2id hash, logs `password_set`
    // with no secret material, and enforces the existing password gate.
    let protected = {
        let guard = store.lock().unwrap();
        let updated = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Renamed"),
                expiry: ExpiryUpdate::Keep,
                password: PasswordUpdate::Set("edit-secret"),
            },
        )
        .unwrap();
        let hash = updated.password_hash.clone().unwrap();
        assert!(hash.starts_with("$argon2id$"), "hash was {hash}");
        assert!(!hash.contains("edit-secret"));
        let events = link_log(&guard, &link.id).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event, "password_set");
        assert_eq!(events[0].name, None);
        assert!(!format!("{events:?}").contains("edit-secret"));
        updated
    };
    assert_eq!(protected.label.as_deref(), Some("Renamed"));
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();
    let prompt = raw_http_request(addr, "GET", &format!("/s/{}", link.token), &[], "");
    assert_eq!(prompt.status, 200);
    assert!(prompt.body_text().contains("Enter the password"));
    let unlocked = raw_http_request(
        addr,
        "POST",
        &format!("/s/{}", link.token),
        &[("Content-Type", "application/x-www-form-urlencoded")],
        &form_body("edit-secret"),
    );
    assert_eq!(unlocked.status, 303);
    let cookie = cookie_pair(&set_cookie_value(&unlocked).unwrap());
    let page = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}", link.token),
        &[("Cookie", &cookie)],
        "",
    );
    assert_eq!(page.status, 200);
    assert!(page.body_text().contains("notes.md"));
    server.shutdown();

    // Extending expiry updates from the current clock, logs expense change,
    // and reconciles the Funnel mount.
    let sets_before_expiry = fake.set_calls().len();
    let extended = {
        let guard = store.lock().unwrap();
        let updated = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Renamed"),
                expiry: ExpiryUpdate::Days(7),
                password: PasswordUpdate::Keep,
            },
        )
        .unwrap();
        assert_eq!(updated.expiry_days, Some(7));
        assert_eq!(updated.expires_at, Some(1_800_000_000 + 7 * 86_400));
        let events = link_log(&guard, &link.id).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event, "expiry_changed");
        updated
    };
    assert!(fake.set_calls().len() > sets_before_expiry);

    // Expiry passes: live status turns Expired with the injected clock, the
    // log remains readable, and reconciling removes the last active mount.
    clock.advance(8 * 86_400);
    assert_eq!(
        link_status(&extended, clock.now_epoch_secs()),
        LinkStatus::Expired
    );
    {
        let guard = store.lock().unwrap();
        assert_eq!(link_log(&guard, &link.id).unwrap().len(), 3);
        sync_funnel(&fake, &guard, clock.as_ref(), LINK_PORT).unwrap();
    }
    assert_eq!(mount_proxy(&fake.config(), 10000), None);

    // Extending an expired link re-activates it and restores the mount.
    let reactivated = {
        let guard = store.lock().unwrap();
        let updated = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Renamed"),
                expiry: ExpiryUpdate::Days(1),
                password: PasswordUpdate::Keep,
            },
        )
        .unwrap();
        assert_eq!(
            link_status(&updated, clock.now_epoch_secs()),
            LinkStatus::Active
        );
        updated
    };
    assert_eq!(
        mount_proxy(&fake.config(), 10000).as_deref(),
        Some("http://127.0.0.1:41234")
    );
    assert_eq!(reactivated.expiry_days, Some(1));

    // Revoking logs `revoked`; repeating revoke does not duplicate it.
    {
        let guard = store.lock().unwrap();
        let revoked = revoke_link(&fake, &guard, clock.as_ref(), LINK_PORT, &link.id).unwrap();
        assert!(revoked.revoked);
        assert_eq!(
            link_status(&revoked, clock.now_epoch_secs()),
            LinkStatus::Revoked
        );
        let last_event = link_log(&guard, &link.id).unwrap()[0].event.clone();
        assert_eq!(last_event, "revoked");
        revoke_link(&fake, &guard, clock.as_ref(), LINK_PORT, &link.id).unwrap();
        assert_eq!(
            link_log(&guard, &link.id)
                .unwrap()
                .iter()
                .filter(|event| event.event == "revoked")
                .count(),
            1
        );
    }

    // Editing a revoked link changes its fields and logs them but never
    // un-revokes it.
    {
        let guard = store.lock().unwrap();
        let still_revoked = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Revoked rename"),
                expiry: ExpiryUpdate::Days(7),
                password: PasswordUpdate::Remove,
            },
        )
        .unwrap();
        assert!(still_revoked.revoked);
        assert_eq!(
            link_status(&still_revoked, clock.now_epoch_secs()),
            LinkStatus::Revoked
        );
        assert_eq!(still_revoked.label.as_deref(), Some("Revoked rename"));
        assert_eq!(still_revoked.password_hash, None);
        let events = link_log(&guard, &link.id).unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|event| event.event == "expiry_changed")
                .count(),
            3
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| event.event == "password_set")
                .count(),
            2
        );
    }

    // Clearing removes the link's log; later events log normally.
    {
        let guard = store.lock().unwrap();
        clear_link_log(&guard, &link.id).unwrap();
        assert!(link_log(&guard, &link.id).unwrap().is_empty());
        edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            LINK_PORT,
            &link.id,
            EditLinkRequest {
                label: Some("Revoked rename"),
                expiry: ExpiryUpdate::Keep,
                password: PasswordUpdate::Set("again"),
            },
        )
        .unwrap();
        let events = link_log(&guard, &link.id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "password_set");
    }

    // Log and link state survive closing and reopening the SQLite store.
    drop(store);
    let reopened = Store::open(&temp.path().join("tailcloud.sqlite3")).unwrap();
    let events = link_log(&reopened, &link.id).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "password_set");
    let stored = reopened.share_link_by_id(&link.id).unwrap().unwrap();
    assert!(stored.revoked);
    assert_eq!(stored.label.as_deref(), Some("Revoked rename"));
}

#[test]
fn host_management_delete_removes_link_log_sessions_and_funnel_mount() {
    let (_temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("a.txt"), b"alpha").unwrap();
    fs::write(folder.join("b.txt"), b"beta").unwrap();
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let link_a = create_link(&fake, &store, clock.as_ref(), "a.txt", Some("A"), Some(7)).unwrap();
    let link_b = create_link(&fake, &store, clock.as_ref(), "b.txt", Some("B"), Some(7)).unwrap();
    {
        let guard = store.lock().unwrap();
        guard
            .insert_link_session("session-hash", &link_a.id, 1_800_000_000, 1_800_003_600)
            .unwrap();
    }
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = server.local_addr();
    assert_eq!(
        raw_http_request(addr, "GET", &format!("/s/{}", link_a.token), &[], "").status,
        200
    );

    {
        let guard = store.lock().unwrap();
        delete_link(&fake, &guard, clock.as_ref(), LINK_PORT, &link_a.id).unwrap();
        assert!(guard.share_link_by_id(&link_a.id).unwrap().is_none());
        assert!(guard.link_session("session-hash").unwrap().is_none());
        assert!(guard.link_events_for(&link_a.id).unwrap().is_empty());
        assert!(matches!(
            link_log(&guard, &link_a.id),
            Err(LinkError::LinkNotFound(_))
        ));
    }
    let gone = raw_http_request(addr, "GET", &format!("/s/{}", link_a.token), &[], "");
    assert_eq!(gone.status, 404);
    assert!(gone
        .body_text()
        .contains("This link is no longer available."));

    // Deleting the last active link removes the Funnel mount.
    assert_eq!(
        mount_proxy(&fake.config(), 10000).as_deref(),
        Some("http://127.0.0.1:41234")
    );
    let active_before = raw_http_request(addr, "GET", &format!("/s/{}", link_b.token), &[], "");
    assert_eq!(active_before.status, 200);
    {
        let guard = store.lock().unwrap();
        delete_link(&fake, &guard, clock.as_ref(), LINK_PORT, &link_b.id).unwrap();
    }
    assert_eq!(mount_proxy(&fake.config(), 10000), None);
    assert_eq!(
        raw_http_request(addr, "GET", &format!("/s/{}", link_b.token), &[], "").status,
        404
    );

    // Deleting a revoked link removes its retained log too.
    let _server_still_running = &server;
    let link_c = {
        let created =
            create_link(&fake, &store, clock.as_ref(), "a.txt", Some("C"), Some(7)).unwrap();
        let guard = store.lock().unwrap();
        revoke_link(&fake, &guard, clock.as_ref(), LINK_PORT, &created.id).unwrap();
        assert_eq!(link_log(&guard, &created.id).unwrap()[0].event, "revoked");
        created
    };
    {
        let guard = store.lock().unwrap();
        delete_link(&fake, &guard, clock.as_ref(), LINK_PORT, &link_c.id).unwrap();
        assert!(guard.link_events_for(&link_c.id).unwrap().is_empty());
        assert!(matches!(
            link_log(&guard, &link_c.id),
            Err(LinkError::LinkNotFound(_))
        ));
    }
    server.shutdown();
}

#[test]
fn link_request_policy_persists_defaults_and_roundtrips_across_restart() {
    let temp = tempfile::tempdir().unwrap();
    let store_path = temp.path().join("tailcloud.sqlite3");
    let store = Store::open(&store_path).unwrap();
    let default = store.link_request_policy("documents").unwrap();
    assert_eq!(default.shared_folder_id, "documents");
    assert!(!default.requests_enabled);
    assert_eq!(default.allowed_kinds, vec!["download".to_string()]);
    assert_eq!(default.max_expiry_days, Some(7));
    assert!(!default.password_required);

    let custom = LinkRequestPolicy {
        shared_folder_id: "documents".to_string(),
        requests_enabled: true,
        allowed_kinds: vec!["download".into(), "drop".into()],
        max_expiry_days: None,
        password_required: true,
    };
    store.set_link_request_policy(&custom).unwrap();
    drop(store);
    let reopened = Store::open(&store_path).unwrap();
    assert_eq!(reopened.link_request_policy("documents").unwrap(), custom);
    assert_eq!(
        reopened.link_request_policy("other folder").unwrap(),
        LinkRequestPolicy::default_for("other folder")
    );
}

#[test]
fn migration_from_v4_store_migrates_link_requests_without_resurrecting_deleted_links() {
    let temp = tempfile::tempdir().unwrap();
    let store_path = temp.path().join("tailcloud.sqlite3");
    {
        let conn = rusqlite::Connection::open(&store_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE link_requests (
                 id TEXT PRIMARY KEY,
                 shared_folder_id TEXT NOT NULL,
                 target TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 expiry_days INTEGER,
                 password_set INTEGER NOT NULL DEFAULT 0,
                 requested_by TEXT NOT NULL,
                 token TEXT NOT NULL UNIQUE,
                 created_at INTEGER NOT NULL,
                 expires_at INTEGER,
                 revoked INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE share_links (
                 id TEXT PRIMARY KEY,
                 token TEXT NOT NULL UNIQUE,
                 kind TEXT NOT NULL,
                 shared_folder_id TEXT NOT NULL,
                 target TEXT NOT NULL,
                 target_kind TEXT NOT NULL,
                 label TEXT,
                 expiry_days INTEGER,
                 password_hash TEXT,
                 created_at INTEGER NOT NULL,
                 expires_at INTEGER,
                 revoked INTEGER NOT NULL DEFAULT 0,
                 revoked_at INTEGER
             );
             CREATE TABLE shared_folders (
                 share_name TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 path TEXT NOT NULL
             );
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE link_request_policies (
                 shared_folder_id TEXT PRIMARY KEY,
                 requests_enabled INTEGER NOT NULL DEFAULT 0,
                 allowed_kinds TEXT NOT NULL DEFAULT 'download',
                 max_expiry_days INTEGER,
                 password_required INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE link_sessions (
                 token_hash TEXT PRIMARY KEY,
                 link_id TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 expires_at INTEGER NOT NULL
             );
             PRAGMA user_version = 4;",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO link_requests
                 (id, shared_folder_id, target, kind, expiry_days, password_set,
                  requested_by, token, created_at, expires_at, revoked)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![
                "lr_legacy1",
                "documents",
                "Inbox",
                "drop",
                7,
                1,
                "alice@example.com",
                "legacy-token-1234567890",
                1_700_000_000_i64,
                1_700_604_800_i64,
                0,
            ],
        )
        .unwrap();
    }

    let store = Store::open(&store_path).unwrap();
    let links = store.share_links_for("documents").unwrap();
    assert_eq!(links.len(), 1);
    let migrated = &links[0];
    assert_eq!(migrated.id, "lr_legacy1");
    assert_eq!(migrated.kind, KIND_DROP);
    assert_eq!(migrated.target_kind, TARGET_KIND_FOLDER);
    assert_eq!(migrated.requested_by.as_deref(), Some("alice@example.com"));
    assert_eq!(
        migrated.password_hash.as_deref(),
        Some(tailcloud_core::store::LEGACY_PASSWORD_SENTINEL)
    );
    let events = link_log(&store, "lr_legacy1").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "created");
    assert_eq!(events[0].name.as_deref(), Some("Inbox"));
    assert_eq!(events[0].login_name.as_deref(), Some("alice@example.com"));
    let requests = store.link_requests_for("alice@example.com").unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].password_set);

    // Deleting the migrated link must not resurrect it on the next open.
    store.delete_share_link("lr_legacy1").unwrap();
    drop(store);
    let reopened = Store::open(&store_path).unwrap();
    assert!(reopened.share_links_for("documents").unwrap().is_empty());
    assert!(reopened.link_events_for("lr_legacy1").unwrap().is_empty());
}

#[test]
fn link_server_logs_downloads_zip_uploads_xff_interruptions_and_alerts() {
    let (temp, store, folder) = setup_store("Documents");
    fs::write(folder.join("notes.md"), b"hello world").unwrap();
    let inbox = folder.join("Inbox");
    fs::create_dir(&inbox).unwrap();
    fs::write(inbox.join("a.txt"), b"alpha").unwrap();
    fs::write(inbox.join("b.txt"), b"beta").unwrap();
    #[cfg(unix)]
    let big_path = folder.join("big.bin");
    #[cfg(unix)]
    {
        let big = fs::File::create(&big_path).unwrap();
        big.set_len(32 * 1024 * 1024).unwrap();
    }
    let fake = FakeFunnel::new(serve_private_config(), true);
    let clock = Arc::new(FixedClock::new(1_800_000_000));
    let file_link = create_link(&fake, &store, clock.as_ref(), "notes.md", None, Some(7)).unwrap();
    let zip_link = create_link(&fake, &store, clock.as_ref(), "Inbox", None, Some(7)).unwrap();
    #[cfg(unix)]
    let big_link = create_link(&fake, &store, clock.as_ref(), "big.bin", None, Some(7)).unwrap();
    let drop_link = create_drop_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        LINK_PORT,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "Inbox",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    let notifier = FakeNotifier::new();
    let server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: spacious_disk_space(),
        notifier: Arc::new(notifier.clone()),
    })
    .unwrap();
    let addr = server.local_addr();

    // File download with multi-hop XFF and an ignored X-Real-IP.
    let file_response = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", file_link.token),
        &[
            ("X-Forwarded-For", "203.0.113.9, 10.0.0.1"),
            ("X-Real-IP", "198.51.100.7"),
        ],
        "",
    );
    assert_eq!(file_response.status, 200);
    assert_eq!(file_response.body, b"hello world");
    assert!(wait_until(Duration::from_secs(5), || {
        store
            .lock()
            .unwrap()
            .link_events_for(&file_link.id)
            .unwrap()
            .iter()
            .any(|event| event.event == "download")
    }));
    {
        let guard = store.lock().unwrap();
        let download = guard
            .link_events_for(&file_link.id)
            .unwrap()
            .into_iter()
            .find(|event| event.event == "download")
            .unwrap();
        assert_eq!(download.name.as_deref(), Some("notes.md"));
        assert_eq!(download.size_bytes, Some(11));
        assert_eq!(download.completed, Some(true));
        assert_eq!(download.recipient_ip.as_deref(), Some("203.0.113.9"));
        assert_eq!(download.login_name, None);
    }
    assert!(wait_until(Duration::from_secs(5), || {
        notifier.alerts().len() == 1
    }));
    assert_eq!(notifier.alerts()[0].0, "Share Link downloaded");

    // Folder zip download without XFF falls back to loopback.
    let zip_response =
        raw_http_request(addr, "GET", &format!("/s/{}/zip", zip_link.token), &[], "");
    assert_eq!(zip_response.status, 200);
    assert_eq!(read_stored_zip(&zip_response.body).len(), 2);
    assert!(wait_until(Duration::from_secs(5), || {
        store
            .lock()
            .unwrap()
            .link_events_for(&zip_link.id)
            .unwrap()
            .iter()
            .any(|event| event.event == "download")
    }));
    {
        let guard = store.lock().unwrap();
        let download = guard
            .link_events_for(&zip_link.id)
            .unwrap()
            .into_iter()
            .find(|event| event.event == "download")
            .unwrap();
        assert_eq!(download.name.as_deref(), Some("Inbox"));
        assert_eq!(download.size_bytes, Some(9));
        assert_eq!(download.completed, Some(true));
        assert_eq!(download.recipient_ip.as_deref(), Some("127.0.0.1"));
    }

    // Successful upload logs the sanitised name, size, recipient IP and true.
    let upload = upload_request(
        addr,
        &drop_link.token,
        "upload.txt",
        b"12345",
        &[("X-Forwarded-For", "203.0.113.20")],
    );
    assert_eq!(upload.status, 200, "{}", upload.body_text());
    let events = store
        .lock()
        .unwrap()
        .link_events_for(&drop_link.id)
        .unwrap();
    let upload_event = events
        .iter()
        .find(|event| event.event == "upload" && event.name.as_deref() == Some("upload.txt"))
        .expect("upload event");
    assert_eq!(upload_event.size_bytes, Some(5));
    assert_eq!(upload_event.completed, Some(true));
    assert_eq!(upload_event.recipient_ip.as_deref(), Some("203.0.113.20"));

    // Interrupted upload logs completed=false with no final or temp file.
    let partial = start_partial_upload(
        addr,
        &drop_link.token,
        "partial.txt",
        b"part",
        b"-rest",
        &[("X-Forwarded-For", "203.0.113.21")],
    );
    assert!(wait_until(Duration::from_secs(5), || {
        part_files(&inbox).len() == 1
    }));
    partial.abort();
    assert!(wait_until(Duration::from_secs(10), || {
        store
            .lock()
            .unwrap()
            .link_events_for(&drop_link.id)
            .unwrap()
            .iter()
            .any(|event| {
                event.event == "upload"
                    && event.name.as_deref() == Some("partial.txt")
                    && event.completed == Some(false)
            })
    }));
    let interrupted = store
        .lock()
        .unwrap()
        .link_events_for(&drop_link.id)
        .unwrap()
        .into_iter()
        .find(|event| event.event == "upload" && event.name.as_deref() == Some("partial.txt"))
        .unwrap();
    assert_eq!(interrupted.completed, Some(false));
    assert_eq!(interrupted.recipient_ip.as_deref(), Some("203.0.113.21"));
    assert!(interrupted.size_bytes.unwrap_or(0) <= 4);
    assert!(!inbox.join("partial.txt").exists());
    assert!(wait_until(Duration::from_secs(10), || {
        part_files(&inbox).is_empty()
    }));

    // Interrupted download logs completed=false on client disconnect.
    // The immediate-RST helper is Unix-only; Windows CI skips this sub-case.
    #[cfg(unix)]
    {
        let before_big_events = store
            .lock()
            .unwrap()
            .link_events_for(&big_link.id)
            .unwrap()
            .len();
        abort_download(addr, &big_link.token);
        assert!(wait_until(Duration::from_secs(15), || {
            store
                .lock()
                .unwrap()
                .link_events_for(&big_link.id)
                .unwrap()
                .iter()
                .any(|event| event.event == "download" && event.completed == Some(false))
        }));
        let big_events = store.lock().unwrap().link_events_for(&big_link.id).unwrap();
        assert_eq!(big_events.len(), before_big_events + 1);
        let interrupted_download = &big_events[0];
        assert_eq!(interrupted_download.name.as_deref(), Some("big.bin"));
        assert_eq!(interrupted_download.size_bytes, Some(32 * 1024 * 1024));
        assert_eq!(interrupted_download.completed, Some(false));
    }

    // Alerts enabled at notification time: turning desktop alerts off
    // silences new notifications while the activity is still logged.
    let alerts_before = notifier.alerts().len();
    assert!(alerts_before >= 2);
    store.lock().unwrap().set_alerts_enabled(false).unwrap();
    let quiet_download = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", file_link.token),
        &[],
        "",
    );
    assert_eq!(quiet_download.status, 200);
    assert!(wait_until(Duration::from_secs(5), || {
        store
            .lock()
            .unwrap()
            .link_events_for(&file_link.id)
            .unwrap()
            .iter()
            .filter(|event| event.event == "download")
            .count()
            >= 2
    }));
    assert_eq!(notifier.alerts().len(), alerts_before);
    store.lock().unwrap().set_alerts_enabled(true).unwrap();
    let loud_download = raw_http_request(
        addr,
        "GET",
        &format!("/s/{}/f/notes.md", file_link.token),
        &[],
        "",
    );
    assert_eq!(loud_download.status, 200);
    assert!(wait_until(Duration::from_secs(5), || {
        notifier.alerts().len() == alerts_before + 1
    }));
    let _ = temp;
    server.shutdown();
}

#[cfg(unix)]
fn abort_download(addr: SocketAddr, token: &str) {
    use std::os::unix::io::AsRawFd;
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let request =
        format!("GET /s/{token}/f/big.bin HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut buffer = [0u8; 512];
    let read = stream.read(&mut buffer).unwrap();
    assert!(read > 0);
    // Force an immediate TCP reset so the server sees the disconnect while
    // the large response is still streaming.
    let linger = libc::linger {
        l_onoff: 1,
        l_linger: 0,
    };
    unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_LINGER,
            &linger as *const libc::linger as *const libc::c_void,
            std::mem::size_of::<libc::linger>() as libc::socklen_t,
        );
    }
    drop(stream);
}
