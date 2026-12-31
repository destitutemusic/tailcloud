#![cfg(windows)]

//! Windows-side LocalAPI named-pipe seam tests.
//!
//! An in-test named-pipe server speaks Tailscale LocalAPI HTTP/1.1
//! (`GET`/`POST /localapi/v0/serve-config` with `ETag`/`If-Match`) and the real
//! `CliTailscale` transport plus Funnel/Share Link creation/cleanup run
//! against it.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde_json::{json, Value};
use tailcloud_core::clock::{Clock, FixedClock};
use tailcloud_core::funnel::{funnel_status, FunnelStateKind};
use tailcloud_core::links::{
    create_download_link, recipient_url, revoke_link, DownloadLinkRequest,
};
use tailcloud_core::store::{SharedFolder, Store};
use tailcloud_core::tailscale::{
    CliTailscale, ServeConfigSnapshot, TailscaleAdapter, TailscaleError, TailscaleStatus,
    DEFAULT_TAILSCALE_PIPE,
};
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::RevertToSelf;
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, ImpersonateNamedPipeClient, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());
static PIPE_COUNTER: AtomicU64 = AtomicU64::new(0);

struct EnvGuard {
    key: &'static str,
}

impl EnvGuard {
    fn set(key: &'static str, value: &str) -> Self {
        std::env::set_var(key, value);
        Self { key }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        std::env::remove_var(self.key);
    }
}

fn unique_pipe(label: &str) -> String {
    let id = PIPE_COUNTER.fetch_add(1, Ordering::SeqCst);
    format!(
        r"\\.\pipe\tailcloud-test-{label}-{}-{id}",
        std::process::id()
    )
}

#[derive(Clone)]
struct Response {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn json(status: u16, reason: &'static str, body: Value) -> Self {
        Self {
            status,
            reason,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: serde_json::to_vec(&body).expect("serialize response"),
        }
    }

    fn text(status: u16, reason: &'static str, body: &str) -> Self {
        Self {
            status,
            reason,
            headers: vec![(
                "Content-Type".to_string(),
                "text/plain; charset=utf-8".to_string(),
            )],
            body: body.as_bytes().to_vec(),
        }
    }

    fn with_etag(mut self, etag: &str) -> Self {
        self.headers.push(("ETag".to_string(), etag.to_string()));
        self
    }

    fn render(&self) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.status,
            self.reason,
            self.body.len()
        );
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut bytes = head.into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}

#[derive(Debug, Clone)]
struct RequestRecord {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RequestRecord {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

struct PipeServer {
    requests: Arc<Mutex<Vec<RequestRecord>>>,
    threads: Vec<JoinHandle<()>>,
}

impl PipeServer {
    fn start(pipe: &str, responses: Vec<Response>) -> Self {
        Self::start_with_impersonation(pipe, responses, false)
    }

    fn start_requiring_impersonation(pipe: &str, responses: Vec<Response>) -> Self {
        Self::start_with_impersonation(pipe, responses, true)
    }

    fn start_with_impersonation(
        pipe: &str,
        responses: Vec<Response>,
        require_impersonation: bool,
    ) -> Self {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let responses = Arc::new(Mutex::new(VecDeque::from(responses)));
        let count = responses.lock().unwrap().len();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let mut threads = Vec::new();
        for _ in 0..count {
            let pipe = pipe.to_string();
            let tx = ready_tx.clone();
            let requests = requests.clone();
            let responses = responses.clone();
            threads.push(thread::spawn(move || {
                let wide: Vec<u16> = pipe.encode_utf16().chain(std::iter::once(0)).collect();
                let handle = unsafe {
                    CreateNamedPipeW(
                        wide.as_ptr(),
                        PIPE_ACCESS_DUPLEX,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        PIPE_UNLIMITED_INSTANCES,
                        64 * 1024,
                        64 * 1024,
                        0,
                        std::ptr::null(),
                    )
                };
                if handle == INVALID_HANDLE_VALUE {
                    let err = unsafe { GetLastError() };
                    let _ = tx.send(Err(format!("CreateNamedPipeW failed: {err}")));
                    return;
                }
                let _ = tx.send(Ok(()));
                // FromRawHandle takes ownership; dropping `file` closes the pipe instance.
                let mut file = unsafe { File::from_raw_handle(handle) };
                let connected = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
                if connected == 0 {
                    let err = unsafe { GetLastError() };
                    assert_eq!(
                        err, ERROR_PIPE_CONNECTED,
                        "ConnectNamedPipe failed with OS error {err}"
                    );
                }
                // Real tailscaled authenticates on the accepted connection
                // before reading the request, which requires the client to
                // have opened the pipe with an identifiable SQOS level.
                let auth_error = if require_impersonation {
                    impersonate_pipe_client(&file).err()
                } else {
                    None
                };
                let request = read_request(&mut file);
                requests.lock().unwrap().push(request);
                let response = if let Some(message) = auth_error {
                    Response::text(
                        401,
                        "Unauthorized",
                        &format!("authentication failed: {message}"),
                    )
                } else {
                    responses
                        .lock()
                        .unwrap()
                        .pop_front()
                        .expect("a scripted LocalAPI response")
                };
                file.write_all(&response.render()).unwrap();
                file.flush().unwrap();
            }));
        }
        for _ in 0..count {
            match ready_rx.recv().expect("pipe server ready signal") {
                Ok(()) => {}
                Err(message) => panic!("{message}"),
            }
        }
        Self { requests, threads }
    }

    fn finish(self) -> Vec<RequestRecord> {
        for thread in self.threads {
            thread.join().expect("pipe server thread");
        }
        let guard = self.requests.lock().unwrap();
        guard.clone()
    }
}

fn impersonate_pipe_client(file: &File) -> Result<(), String> {
    let handle: HANDLE = file.as_raw_handle();
    let impersonated = unsafe { ImpersonateNamedPipeClient(handle) };
    if impersonated == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!(
            "ImpersonateNamedPipeClient failed with OS error {err}"
        ));
    }
    let reverted = unsafe { RevertToSelf() };
    if reverted == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!("RevertToSelf failed with OS error {err}"));
    }
    Ok(())
}

fn read_request(file: &mut File) -> RequestRecord {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = file.read(&mut chunk).expect("read LocalAPI request");
        assert!(read > 0, "client closed before finishing request headers");
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().expect("request line");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().expect("method").to_string();
    let path = parts.next().expect("path").to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_string();
            let value = value.trim().to_string();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().unwrap_or(0);
            }
            headers.push((name, value));
        }
    }
    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        let read = file.read(&mut chunk).expect("read LocalAPI request body");
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body_end = (body_start + content_length).min(buffer.len());
    RequestRecord {
        method,
        path,
        headers,
        body: buffer[body_start..body_end].to_vec(),
    }
}

struct WindowsSeam {
    status: TailscaleStatus,
    localapi: CliTailscale,
}

impl TailscaleAdapter for WindowsSeam {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        Ok(self.status.clone())
    }

    fn drive_share(&self, _name: &str, _path: &std::path::Path) -> Result<(), TailscaleError> {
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
        TailscaleAdapter::get_serve_config(&self.localapi)
    }

    fn set_serve_config(
        &self,
        config: &Value,
        if_match: Option<&str>,
    ) -> Result<(), TailscaleError> {
        TailscaleAdapter::set_serve_config(&self.localapi, config, if_match)
    }
}

fn test_status() -> TailscaleStatus {
    let mut cap_map = BTreeMap::new();
    cap_map.insert("funnel".to_string(), Value::Bool(true));
    TailscaleStatus {
        version: "1.104.7".to_string(),
        tailnet_name: "example.com".to_string(),
        magic_dns_suffix: Some("tail123.ts.net".to_string()),
        self_id: Some("n-self".to_string()),
        host_name: "host1".to_string(),
        dns_name: "host1.tail123.ts.net.".to_string(),
        tailscale_ips: vec!["100.64.0.1".to_string()],
        self_user_id: Some("1".to_string()),
        cap_map,
        peers: Vec::new(),
        users: BTreeMap::new(),
    }
}

#[test]
fn windows_localapi_pipe_path_default_and_error_mapping() {
    assert_eq!(
        DEFAULT_TAILSCALE_PIPE,
        r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled"
    );
}

#[test]
fn windows_localapi_missing_pipe_is_tailscale_not_running() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let missing = unique_pipe("missing");
    let _guard = EnvGuard::set("TAILCLOUD_TAILSCALE_PIPE", &missing);
    let adapter = CliTailscale::new();
    let error = TailscaleAdapter::get_serve_config(&adapter).unwrap_err();
    assert!(
        matches!(error, TailscaleError::NotRunning),
        "missing pipe should map to NotRunning, got {error:?}"
    );
}

#[test]
fn windows_localapi_get_post_etag_if_match_and_precondition_failed() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let pipe = unique_pipe("transport");
    let _guard = EnvGuard::set("TAILCLOUD_TAILSCALE_PIPE", &pipe);
    let adapter = CliTailscale::new();
    let updated = json!({
        "TCP": {"443": {"HTTPS": true}},
        "Web": {"host1.tail123.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:41234"}}}},
    });
    let server = PipeServer::start(
        &pipe,
        vec![
            Response::json(200, "OK", json!({"TCP": {}})).with_etag("\"etag-1\""),
            Response::json(200, "OK", json!({})),
            Response::json(200, "OK", json!({})).with_etag("\"etag-2\""),
            Response::text(412, "Precondition Failed", "If-Match mismatch"),
        ],
    );

    let snapshot = TailscaleAdapter::get_serve_config(&adapter).unwrap();
    assert_eq!(snapshot.config, json!({"TCP": {}}));
    assert_eq!(snapshot.etag.as_deref(), Some("\"etag-1\""));

    TailscaleAdapter::set_serve_config(&adapter, &updated, Some("\"etag-1\"")).unwrap();

    let second = TailscaleAdapter::get_serve_config(&adapter).unwrap();
    assert_eq!(second.config, json!({}));
    assert_eq!(second.etag.as_deref(), Some("\"etag-2\""));

    let error =
        TailscaleAdapter::set_serve_config(&adapter, &updated, Some("\"etag-2\"")).unwrap_err();
    assert!(
        matches!(error, TailscaleError::PreconditionFailed(_)),
        "412 should map to PreconditionFailed, got {error:?}"
    );

    let requests = server.finish();
    assert_eq!(requests.len(), 4);
    for request in &requests {
        assert_eq!(request.path, "/localapi/v0/serve-config");
        assert_eq!(request.header("host"), Some("local-tailscaled.sock"));
        assert_eq!(request.header("connection"), Some("close"));
    }
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].header("if-match"), None);
    assert!(requests[0].body.is_empty());

    assert_eq!(requests[1].method, "POST");
    assert_eq!(requests[1].header("if-match"), Some("\"etag-1\""));
    assert_eq!(requests[1].header("content-type"), Some("application/json"));
    let expected_body = serde_json::to_string(&updated).unwrap();
    let expected_length = expected_body.len().to_string();
    assert_eq!(
        requests[1].header("content-length"),
        Some(expected_length.as_str())
    );
    let posted: Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(posted, updated);

    assert_eq!(requests[2].method, "GET");
    assert_eq!(requests[2].header("if-match"), None);

    assert_eq!(requests[3].method, "POST");
    assert_eq!(requests[3].header("if-match"), Some("\"etag-2\""));
}

#[test]
fn windows_localapi_funnel_status_share_link_creation_and_cleanup() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let pipe = unique_pipe("funnel");
    let _guard = EnvGuard::set("TAILCLOUD_TAILSCALE_PIPE", &pipe);
    let link_port = 41234u16;
    let host = "host1.tail123.ts.net";
    let site_key = format!("{host}:443");
    let mut handlers = serde_json::Map::new();
    handlers.insert(
        "/".to_string(),
        json!({"Proxy": format!("http://127.0.0.1:{link_port}")}),
    );
    let mut site = serde_json::Map::new();
    site.insert("Handlers".to_string(), Value::Object(handlers));
    let mut web = serde_json::Map::new();
    web.insert(site_key.clone(), Value::Object(site));
    let mut allow = serde_json::Map::new();
    allow.insert(site_key, Value::Bool(true));
    let mut tcp = serde_json::Map::new();
    tcp.insert("443".to_string(), json!({"HTTPS": true}));
    let mounted = Value::Object(
        [
            ("TCP".to_string(), Value::Object(tcp)),
            ("Web".to_string(), Value::Object(web)),
            ("AllowFunnel".to_string(), Value::Object(allow)),
        ]
        .into_iter()
        .collect(),
    );
    let server = PipeServer::start_requiring_impersonation(
        &pipe,
        vec![
            Response::json(200, "OK", json!({})).with_etag("\"etag-status\""),
            Response::json(200, "OK", json!({})).with_etag("\"etag-preflight\""),
            Response::json(200, "OK", json!({})).with_etag("\"etag-create\""),
            Response::json(200, "OK", json!({})),
            Response::json(200, "OK", mounted.clone()).with_etag("\"etag-mounted\""),
            Response::json(200, "OK", json!({})),
        ],
    );
    let adapter = WindowsSeam {
        status: test_status(),
        localapi: CliTailscale::new(),
    };

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Documents");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("notes.md"), b"hello").unwrap();
    let store = Store::open(&dir.path().join("tailcloud.sqlite3")).unwrap();
    store
        .insert_shared_folder(&SharedFolder {
            share_name: "documents".to_string(),
            name: "Documents".to_string(),
            path: folder.to_string_lossy().into_owned(),
        })
        .unwrap();
    let clock = FixedClock::new(1_800_000_000);

    let status = funnel_status(&adapter, &store, link_port, clock.now_epoch_secs()).unwrap();
    assert_eq!(status.state, FunnelStateKind::Ready);
    assert_eq!(status.funnel_port, Some(443));
    assert_eq!(status.hostname.as_deref(), Some(host));
    assert_eq!(status.link_port, link_port);
    assert_eq!(
        status.command.as_deref(),
        Some("tailscale funnel --bg --https=443 http://127.0.0.1:41234")
    );

    let link = create_download_link(
        &adapter,
        &store,
        &clock,
        link_port,
        DownloadLinkRequest {
            shared_folder_id: "documents",
            target: "notes.md",
            label: None,
            expiry_days: Some(7),
            password: None,
        },
    )
    .unwrap();
    assert_eq!(
        recipient_url(host, 443, &link.token),
        format!("https://{host}/s/{}", link.token)
    );

    // Revocation with no remaining active links cleans up TailCloud's mount.
    let revoked = revoke_link(&adapter, &store, &clock, link_port, &link.id).unwrap();
    assert!(revoked.revoked);

    let requests = server.finish();
    assert_eq!(
        requests
            .iter()
            .map(|r| r.method.as_str())
            .collect::<Vec<_>>(),
        vec!["GET", "GET", "GET", "POST", "GET", "POST"]
    );
    for request in &requests {
        assert_eq!(request.path, "/localapi/v0/serve-config");
    }
    assert_eq!(requests[3].header("if-match"), Some("\"etag-create\""));
    let created: Value = serde_json::from_slice(&requests[3].body).unwrap();
    assert_eq!(created, mounted);
    assert_eq!(requests[5].header("if-match"), Some("\"etag-mounted\""));
    let cleaned: Value = serde_json::from_slice(&requests[5].body).unwrap();
    assert_eq!(cleaned, json!({}));
}

#[test]
fn windows_localapi_serve_config_requires_sqos_identification() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let pipe = unique_pipe("sqos-serve-config");
    let _guard = EnvGuard::set("TAILCLOUD_TAILSCALE_PIPE", &pipe);
    let adapter = CliTailscale::new();
    let updated = json!({"TCP": {"443": {"HTTPS": true}}});
    let server = PipeServer::start_requiring_impersonation(
        &pipe,
        vec![
            Response::json(200, "OK", json!({})).with_etag("\"etag-sqos\""),
            Response::json(200, "OK", json!({})),
        ],
    );

    let snapshot = TailscaleAdapter::get_serve_config(&adapter)
        .expect("SQOS identification must let an impersonating server identify the client");
    assert_eq!(snapshot.config, json!({}));
    assert_eq!(snapshot.etag.as_deref(), Some("\"etag-sqos\""));

    TailscaleAdapter::set_serve_config(&adapter, &updated, Some("\"etag-sqos\""))
        .expect("SQOS identification must let a ServeConfig POST succeed");

    let requests = server.finish();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/localapi/v0/serve-config");
    assert_eq!(requests[1].method, "POST");
    assert_eq!(requests[1].path, "/localapi/v0/serve-config");
    assert_eq!(requests[1].header("if-match"), Some("\"etag-sqos\""));
    let posted: Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(posted, updated);
}

#[test]
fn windows_localapi_without_sqos_flags_gets_401_from_impersonating_server() {
    let pipe = unique_pipe("sqos-missing");
    let server = PipeServer::start_requiring_impersonation(
        &pipe,
        vec![Response::json(200, "OK", json!({}))],
    );
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe)
        .expect("open fake LocalAPI pipe without SQOS flags");
    file.write_all(
        b"GET /localapi/v0/serve-config HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\n\r\n",
    )
    .unwrap();
    file.flush().unwrap();
    let mut response = Vec::new();
    file.read_to_end(&mut response).unwrap();
    let text = String::from_utf8_lossy(&response);
    assert!(
        text.starts_with("HTTP/1.1 401 Unauthorized\r\n"),
        "expected 401 without SQOS flags, got: {text}"
    );
    assert!(
        text.contains("authentication failed"),
        "expected auth failure body, got: {text}"
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/localapi/v0/serve-config");
}
