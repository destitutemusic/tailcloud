use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tailcloud_core::clock::{Clock, FixedClock, SystemClock};
use tailcloud_core::discovery::{
    AnnounceTrigger, AnnouncerConfig, Discovery, DiscoveryConfig, HostAnnouncer,
};
use tailcloud_core::hello::{HelloPayload, APP_ID, HELLO_PATH, HELLO_PROTOCOL_VERSION, ROLE_HOST};
use tailcloud_core::host::{attach_folder, remove_folder};
use tailcloud_core::link_client::{
    shared_folder_id_from_taildrive_path, validate_link_request_target, LinkRequestClient,
    LinkRequestClientConfig, LinkRequestClientError, LinkRequestSubmission,
};
use tailcloud_core::links::{
    delete_link, edit_link, link_log, recipient_url, remembered_funnel_hostname,
    remembered_funnel_port, revoke_link, start_link_server, EditLinkRequest, ExpiryUpdate,
    LinkNotifier, LinkServerConfig, NoopNotifier, PasswordUpdate, RunningLinkServer,
    SystemDiskSpace,
};
use tailcloud_core::service::{
    start_host_service, FileHostPinStore, HostServiceConfig, HostServiceStartError,
    MemoryHostPinStore, MobileListener, MobileListenerConfig, RunningHostService,
    DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
};
use tailcloud_core::store::{LinkRequestPolicy, SharedFolder, Store};
use tailcloud_core::tailscale::{
    parse_status_json, parse_whois_json, DriveShare, PeerInfo, ServeConfigSnapshot,
    TailscaleAdapter, TailscaleError, TailscaleStatus, UserProfile, WhoisIdentity,
};

// ---- fake Tailscale adapter -------------------------------------------------------------------

#[derive(Clone)]
struct FakeTailscale {
    inner: Arc<FakeInner>,
}

struct FakeInner {
    status: Mutex<Result<TailscaleStatus, TailscaleError>>,
    whois_by_ip: Mutex<HashMap<String, Result<WhoisIdentity, TailscaleError>>>,
    shares: Mutex<Vec<DriveShare>>,
    calls: Mutex<Vec<String>>,
    serve_config: Mutex<Value>,
}

impl FakeTailscale {
    fn new(status: Result<TailscaleStatus, TailscaleError>) -> Self {
        Self {
            inner: Arc::new(FakeInner {
                status: Mutex::new(status),
                whois_by_ip: Mutex::new(HashMap::new()),
                shares: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                serve_config: Mutex::new(json!({})),
            }),
        }
    }

    fn serve_config(&self) -> Value {
        self.inner.serve_config.lock().unwrap().clone()
    }

    fn set_status(&self, status: Result<TailscaleStatus, TailscaleError>) {
        *self.inner.status.lock().unwrap() = status;
    }

    fn set_whois(&self, ip: &str, result: Result<WhoisIdentity, TailscaleError>) {
        self.inner
            .whois_by_ip
            .lock()
            .unwrap()
            .insert(ip.to_string(), result);
    }

    fn set_share_names(&self, names: &[&str]) {
        *self.inner.shares.lock().unwrap() = names
            .iter()
            .map(|name| DriveShare {
                name: (*name).to_string(),
                path: std::path::PathBuf::from(format!("/remote/{name}")),
                as_user: "alice".to_string(),
            })
            .collect();
    }

    fn set_whois_loopback(&self, result: Result<WhoisIdentity, TailscaleError>) {
        self.set_whois("127.0.0.1", result);
    }

    fn calls(&self) -> Vec<String> {
        self.inner.calls.lock().unwrap().clone()
    }
}

impl TailscaleAdapter for FakeTailscale {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        self.inner.calls.lock().unwrap().push("status".into());
        self.inner.status.lock().unwrap().clone()
    }

    fn drive_share(&self, name: &str, path: &Path) -> Result<(), TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(format!("drive share {name} {}", path.display()));
        self.inner.shares.lock().unwrap().push(DriveShare {
            name: name.to_string(),
            path: path.to_path_buf(),
            as_user: "alice".to_string(),
        });
        Ok(())
    }

    fn drive_unshare(&self, name: &str) -> Result<(), TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(format!("drive unshare {name}"));
        self.inner
            .shares
            .lock()
            .unwrap()
            .retain(|share| share.name != name);
        Ok(())
    }

    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError> {
        self.inner.calls.lock().unwrap().push("drive list".into());
        Ok(self.inner.shares.lock().unwrap().clone())
    }

    fn whois(&self, addr: &str) -> Result<WhoisIdentity, TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(format!("whois {addr}"));
        self.inner
            .whois_by_ip
            .lock()
            .unwrap()
            .get(addr)
            .cloned()
            .unwrap_or_else(|| Err(TailscaleError::WhoIsNoUser(addr.to_string())))
    }

    fn get_serve_config(&self) -> Result<ServeConfigSnapshot, TailscaleError> {
        Ok(ServeConfigSnapshot {
            config: self.inner.serve_config.lock().unwrap().clone(),
            etag: Some("etag-1".to_string()),
        })
    }

    fn set_serve_config(
        &self,
        config: &Value,
        if_match: Option<&str>,
    ) -> Result<(), TailscaleError> {
        if if_match != Some("etag-1") {
            return Err(TailscaleError::PreconditionFailed(
                "If-Match mismatch".into(),
            ));
        }
        *self.inner.serve_config.lock().unwrap() = config.clone();
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeNotifier {
    alerts: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeNotifier {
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

fn user(id: &str, login: &str, display: &str) -> UserProfile {
    UserProfile {
        id: id.to_string(),
        login_name: login.to_string(),
        display_name: Some(display.to_string()),
    }
}

fn base_status() -> TailscaleStatus {
    let mut users = BTreeMap::new();
    users.insert("1".to_string(), user("1", "alice@example.com", "Alice"));
    users.insert("2".to_string(), user("2", "bob@example.com", "Bob"));
    let mut cap_map = BTreeMap::new();
    cap_map.insert("drive:share".to_string(), Value::Null);
    cap_map.insert("drive:access".to_string(), Value::Null);
    TailscaleStatus {
        version: "1.104.7".to_string(),
        tailnet_name: "example.com".to_string(),
        magic_dns_suffix: Some("tail123.ts.net".to_string()),
        self_id: Some("n-host".to_string()),
        host_name: "host1".to_string(),
        dns_name: "host1.tail123.ts.net.".to_string(),
        tailscale_ips: vec!["100.64.0.1".to_string()],
        self_user_id: Some("1".to_string()),
        cap_map,
        peers: Vec::new(),
        users,
    }
}

fn status_with_funnel() -> TailscaleStatus {
    let mut status = base_status();
    status.cap_map.insert("funnel".to_string(), Value::Null);
    status.cap_map.insert(
        "https://tailscale.com/cap/funnel-ports?ports=443,8443,10000".to_string(),
        Value::Null,
    );
    status
}

fn peer(id: &str, name: &str, ip: &str, online: bool, user_id: &str) -> PeerInfo {
    PeerInfo {
        id: Some(id.to_string()),
        host_name: name.to_string(),
        dns_name: format!("{name}.tail123.ts.net."),
        tailscale_ips: vec![ip.to_string()],
        online,
        last_seen: Some("2026-12-28T11:10:00.1Z".to_string()),
        user_id: Some(user_id.to_string()),
        tags: Vec::new(),
    }
}

fn member(login: &str, user_id: &str) -> WhoisIdentity {
    WhoisIdentity {
        login_name: login.to_string(),
        display_name: Some(login.to_string()),
        node_name: Some("node".to_string()),
        node_id: Some("n-node".to_string()),
        node_tags: Vec::new(),
        user_id: Some(user_id.to_string()),
    }
}

// ---- raw HTTP test server ---------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RawRequest {
    method: String,
    path: String,
    content_type: String,
    body: String,
}

#[derive(Debug, Clone)]
struct RawResponse {
    status: u16,
    content_type: String,
    body: String,
}

impl RawResponse {
    fn json(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            content_type: "application/json".to_string(),
            body: body.into(),
        }
    }

    fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

struct RawServer {
    addr: SocketAddr,
    hits: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    bodies: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl RawServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(RawRequest) -> RawResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let hits = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let handler = Arc::new(handler);
        let thread_stop = stop.clone();
        let thread_hits = hits.clone();
        let thread_max = max_active.clone();
        let thread_bodies = bodies.clone();
        let active = Arc::new(AtomicUsize::new(0));

        let thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // On Windows a socket accepted from a nonblocking
                        // listener inherits nonblocking mode; make the
                        // connection blocking so reads/writes behave like the
                        // Unix test seam.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let handler = handler.clone();
                        let hits = thread_hits.clone();
                        let max_active = thread_max.clone();
                        let bodies = thread_bodies.clone();
                        let active = active.clone();
                        std::thread::spawn(move || {
                            let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                            max_active.fetch_max(current, Ordering::SeqCst);
                            hits.fetch_add(1, Ordering::SeqCst);
                            if let Some(request) = read_http_request(&mut stream) {
                                bodies.lock().unwrap().push(request.body.clone());
                                let response = handler(request);
                                write_http_response(&mut stream, &response);
                            }
                            active.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            addr,
            hits,
            max_active,
            bodies,
            stop,
            thread: Some(thread),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for RawServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<RawRequest> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut buffer = Vec::new();
    let mut temp = [0u8; 2048];
    let header_end = loop {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&temp[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > 128 * 1024 {
            return None;
        }
    };
    let header_text = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_length = 0usize;
    let mut content_type = String::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name == "content-length" {
                content_length = value.parse().unwrap_or(0);
            } else if name == "content-type" {
                content_type = value.to_string();
            }
        }
    }
    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&temp[..read]);
    }
    let body_end = buffer.len().min(body_start + content_length);
    let body = String::from_utf8_lossy(&buffer[body_start..body_end]).to_string();
    Some(RawRequest {
        method,
        path,
        content_type,
        body,
    })
}

fn write_http_response(stream: &mut TcpStream, response: &RawResponse) {
    let bytes = response.body.as_bytes();
    let head = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        response.content_type,
        bytes.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(bytes);
    let _ = stream.flush();
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

fn http_get(url: &str) -> (u16, String) {
    let mut response = http_agent().get(url).call().unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    (status, body)
}

fn http_post_json(url: &str, body: &Value) -> (u16, String) {
    let mut response = http_agent()
        .post(url)
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    (status, body)
}

fn host_service(
    fake: &FakeTailscale,
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
) -> (tailcloud_core::service::RunningHostService, SocketAddr) {
    let service = start_host_service(HostServiceConfig {
        bind_addrs: vec!["127.0.0.1:0".parse().unwrap()],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake.clone()),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addr = service.local_addrs()[0];
    (service, addr)
}

fn temp_store() -> (tempfile::TempDir, Arc<Mutex<Store>>) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("app.tailcloud").join("store.sqlite3")).unwrap();
    (dir, Arc::new(Mutex::new(store)))
}

fn add_folder(store: &Arc<Mutex<Store>>, share_name: &str) {
    store
        .lock()
        .unwrap()
        .insert_shared_folder(&SharedFolder {
            share_name: share_name.to_string(),
            name: "Documents".to_string(),
            path: "/tmp/Documents".to_string(),
        })
        .unwrap();
}

// ---- hello + Tailscale parsing ----------------------------------------------------------------

#[test]
fn hello_payload_is_exactly_six_fields_and_validates_host() {
    let hello = HelloPayload::for_host("Host One", "n-1", "host1.tail123.ts.net.");
    let value: Value = serde_json::from_str(&hello.to_json().unwrap()).unwrap();
    let object = value.as_object().unwrap();
    assert_eq!(object.len(), 6);
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "appId",
            "displayName",
            "magicDnsName",
            "nodeId",
            "protocolVersion",
            "role"
        ]
    );
    assert_eq!(value["appId"], APP_ID);
    assert_eq!(value["protocolVersion"], HELLO_PROTOCOL_VERSION);
    assert_eq!(value["role"], ROLE_HOST);
    assert_eq!(value["magicDnsName"], "host1.tail123.ts.net");

    let parsed = HelloPayload::from_json(&hello.to_json().unwrap()).unwrap();
    assert_eq!(parsed, hello);

    // Wrong role, extra field, missing field, wrong app id/protocol rejected.
    let client_role = json!({
        "appId": APP_ID, "protocolVersion": 1, "role": "client",
        "displayName": "x", "nodeId": "n", "magicDnsName": "x.ts.net"
    });
    assert!(HelloPayload::from_json(&client_role.to_string()).is_err());
    let mut extra = serde_json::to_value(&hello).unwrap();
    extra["sharedFolders"] = json!(2);
    assert!(HelloPayload::from_json(&extra.to_string()).is_err());
    let mut wrong_app = serde_json::to_value(&hello).unwrap();
    wrong_app["appId"] = json!("other.app");
    assert!(HelloPayload::from_json(&wrong_app.to_string()).is_err());
    let mut wrong_protocol = serde_json::to_value(&hello).unwrap();
    wrong_protocol["protocolVersion"] = json!(2);
    assert!(HelloPayload::from_json(&wrong_protocol.to_string()).is_err());
    assert!(HelloPayload::from_json("not json").is_err());
}

#[test]
fn hello_from_status_uses_self_identity() {
    let mut status = base_status();
    status.host_name = "laptop".into();
    status.dns_name = "laptop.tail123.ts.net.".into();
    status.self_id = Some("n-laptop".into());
    let hello = HelloPayload::from_status(&status).unwrap();
    assert_eq!(hello.display_name, "laptop");
    assert_eq!(hello.node_id, "n-laptop");
    assert_eq!(hello.magic_dns_name, "laptop.tail123.ts.net");
}

#[test]
fn parses_status_peers_users_and_self_identity() {
    let json = r#"{
      "Version": "1.104.7",
      "BackendState": "Running",
      "CurrentTailnet": { "Name": "example.com", "MagicDNSSuffix": "tail123.ts.net" },
      "Self": {
        "ID": "n-self",
        "HostName": "laptop",
        "DNSName": "laptop.tail123.ts.net.",
        "TailscaleIPs": ["100.64.0.1"],
        "UserID": 101,
        "CapMap": { "drive:share": null, "drive:access": null }
      },
      "User": {
        "101": { "ID": 101, "LoginName": "alice@example.com", "DisplayName": "Alice" }
      },
      "Peer": {
        "key-a": {
          "ID": "n-peer-a",
          "HostName": "peer-a",
          "DNSName": "peer-a.tail123.ts.net.",
          "TailscaleIPs": ["100.64.0.2", "fd7a::2"],
          "Online": true,
          "LastSeen": "2026-12-28T11:10:00.1Z",
          "UserID": 101
        },
        "key-tagged": {
          "ID": "n-tagged",
          "HostName": "tagged",
          "DNSName": "tagged.tail123.ts.net.",
          "TailscaleIPs": ["100.64.0.3"],
          "Online": true,
          "UserID": 101,
          "Tags": ["tag:server"]
        },
        "key-guest": {
          "ID": "n-guest",
          "HostName": "guest",
          "DNSName": "guest.other.ts.net.",
          "TailscaleIPs": ["100.64.0.4"],
          "Online": true,
          "UserID": 999
        },
        "key-no-dns": {
          "ID": "n-nodns",
          "HostName": "nodns",
          "DNSName": "",
          "TailscaleIPs": ["100.64.0.5"],
          "Online": true,
          "UserID": 101
        },
        "key-no-ip": {
          "ID": "n-noip",
          "HostName": "noip",
          "DNSName": "noip.tail123.ts.net.",
          "TailscaleIPs": [],
          "Online": true,
          "UserID": 101
        }
      }
    }"#;
    let status = parse_status_json(json).unwrap();
    assert_eq!(status.magic_dns_suffix.as_deref(), Some("tail123.ts.net"));
    assert_eq!(status.self_id.as_deref(), Some("n-self"));
    assert_eq!(status.host_name, "laptop");
    assert_eq!(status.self_user_id.as_deref(), Some("101"));
    assert_eq!(status.users.len(), 1);
    assert_eq!(
        status.users.get("101").unwrap().login_name,
        "alice@example.com"
    );
    // Peers without a usable MagicDNS name/IP are ignored.
    assert_eq!(status.peers.len(), 3);
    let members: Vec<&str> = status
        .member_peers()
        .iter()
        .map(|peer| peer.host_name.as_str())
        .collect();
    assert_eq!(members, vec!["peer-a"]);
}

#[test]
fn parses_whois_node_tags_and_user_id() {
    let json = r#"{
      "Node": {
        "ID": 42, "StableID": "n-caller", "ComputedName": "laptop",
        "Tags": ["tag:server"], "User": 101
      },
      "UserProfile": { "ID": 101, "LoginName": "alice@example.com", "DisplayName": "Alice" }
    }"#;
    let identity = parse_whois_json(json).unwrap();
    assert_eq!(identity.node_id.as_deref(), Some("n-caller"));
    assert_eq!(identity.node_tags, vec!["tag:server".to_string()]);
    assert_eq!(identity.user_id.as_deref(), Some("101"));
    assert_eq!(identity.login_name, "alice@example.com");
}

// ---- Host app service: hello + whois gate -----------------------------------------------------

#[test]
fn host_service_hello_is_six_field_and_shares_payload_with_mobile_listener() {
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    let clock = Arc::new(FixedClock::new(1_700_000_000));
    let (service, addr) = host_service(&fake, store, clock.clone());

    let (status, body) = http_get(&format!("http://{addr}{HELLO_PATH}"));
    assert_eq!(status, 200);
    let value: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 6);
    assert_eq!(value["appId"], APP_ID);
    assert_eq!(value["role"], ROLE_HOST);
    assert_eq!(value["displayName"], "host1");
    assert_eq!(value["nodeId"], "n-host");
    assert_eq!(value["magicDnsName"], "host1.tail123.ts.net");

    // GET is unauthenticated: even with whois failing, it still answers.
    fake.set_whois_loopback(Err(TailscaleError::WhoIsNoUser("127.0.0.1".into())));
    let (status, body_again) = http_get(&format!("http://{addr}{HELLO_PATH}"));
    assert_eq!(status, 200);
    assert_eq!(body, body_again);

    // POST the exact same Host hello JSON to the mobile listener.
    let listener = MobileListener::start(MobileListenerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        clock: clock.clone(),
        pin_store: Arc::new(MemoryHostPinStore::new()),
        offline_after_secs: DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
    })
    .unwrap();
    let listener_addr = listener.local_addrs()[0];
    let (status, post_body) = http_post_json(
        &format!("http://{listener_addr}{HELLO_PATH}"),
        &serde_json::from_str(&body).unwrap(),
    );
    assert_eq!(status, 200, "{post_body}");
    let received = listener.announced_hosts();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].node_id, "n-host");
    assert_eq!(received[0].display_name, "host1");
    assert_eq!(received[0].magic_dns_name, "host1.tail123.ts.net");
    assert_eq!(received[0].pinned_node_id, "n-host");
    assert_eq!(received[0].pending_node_id, None);

    // Mobile listener rejects non-host roles, malformed and extra-field JSON.
    let client_role = json!({
        "appId": APP_ID, "protocolVersion": 1, "role": "client",
        "displayName": "x", "nodeId": "n", "magicDnsName": "x.ts.net"
    });
    let (status, _) = http_post_json(&format!("http://{listener_addr}{HELLO_PATH}"), &client_role);
    assert_eq!(status, 400);
    let mut extra: Value = serde_json::from_str(&body).unwrap();
    extra["extra"] = json!(true);
    let (status, _) = http_post_json(&format!("http://{listener_addr}{HELLO_PATH}"), &extra);
    assert_eq!(status, 400);
    let mut wrong_app: Value = serde_json::from_str(&body).unwrap();
    wrong_app["appId"] = json!("other");
    let (status, _) = http_post_json(&format!("http://{listener_addr}{HELLO_PATH}"), &wrong_app);
    assert_eq!(status, 400);
    let (status, _) = http_get(&format!("http://{listener_addr}{HELLO_PATH}"));
    assert_eq!(status, 405);
    let (status, _) = http_post_json(&format!("http://{listener_addr}/other"), &json!({}));
    assert_eq!(status, 404);

    drop(service);
    listener.shutdown();
}

#[test]
fn host_service_gate_allows_member_and_rejects_guest_tagged_and_unknown_callers() {
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    add_folder(&store, "documents");
    let clock = Arc::new(FixedClock::new(1_700_000_000));
    let (service, addr) = host_service(&fake, store, clock);
    let policy_url = format!("http://{addr}/tailcloud/v1/link-requests/policy/documents");

    // Same-tailnet member device allowed, attributed by LoginName.
    let mut alice = member("alice@example.com", "1");
    alice.node_id = Some("n-alice".into());
    fake.set_whois_loopback(Ok(alice));
    let (status, body) = http_get(&policy_url);
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        fake.calls()
            .iter()
            .filter(|call| *call == "whois 127.0.0.1")
            .count(),
        1
    );
    assert!(!fake.calls().iter().any(|call| call.contains("127.0.0.1:")));

    // Shared-in guest: user id not in this tailnet's User map.
    let guest = member("guest@example.com", "999");
    fake.set_whois_loopback(Ok(guest));
    assert_eq!(http_get(&policy_url).0, 403);

    // Tagged device rejected even if its user id is a member.
    let mut tagged = member("alice@example.com", "1");
    tagged.node_tags = vec!["tag:server".into()];
    fake.set_whois_loopback(Ok(tagged));
    assert_eq!(http_get(&policy_url).0, 403);

    // Whois failure (non-tailnet / loopback in production) fails closed.
    fake.set_whois_loopback(Err(TailscaleError::WhoIsNoUser("127.0.0.1".into())));
    assert_eq!(http_get(&policy_url).0, 403);
    assert_eq!(
        http_get(&format!("http://{addr}/tailcloud/v1/files")).0,
        403
    );

    // Client-supplied identity/forwarding headers never grant identity; only
    // the TCP source address goes to whois.
    let spoofed = http_agent()
        .get(&policy_url)
        .header("X-Forwarded-For", "100.64.0.1")
        .header("X-Real-IP", "100.64.0.1")
        .header("Forwarded", "for=100.64.0.1")
        .header("Tailscale-User-Login", "alice@example.com")
        .call()
        .unwrap();
    assert_eq!(spoofed.status().as_u16(), 403);
    let whois_calls = fake
        .calls()
        .iter()
        .filter(|call| call.starts_with("whois "))
        .count();
    fake.set_whois_loopback(Ok(member("alice@example.com", "1")));
    assert_eq!(http_get(&policy_url).0, 200);
    assert_eq!(
        fake.calls()
            .iter()
            .filter(|call| call.starts_with("whois "))
            .count(),
        whois_calls + 1
    );
    assert!(!fake.calls().iter().any(|call| call.contains("100.64.0.1:")));

    // Status failure while a member tries fails closed too.
    fake.set_whois_loopback(Ok(member("alice@example.com", "1")));
    fake.set_status(Err(TailscaleError::NotRunning));
    assert_eq!(http_get(&policy_url).0, 403);

    // Hello remains readable without identity even when Tailscale is down.
    assert_eq!(http_get(&format!("http://{addr}{HELLO_PATH}")).0, 200);
    drop(service);
}

// ---- Link Request routes ----------------------------------------------------------------------

#[test]
fn link_request_routes_use_real_shared_folder_id_and_enforce_policy_and_ownership() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(
        Store::open(&dir.path().join("app.tailcloud").join("store.sqlite3")).unwrap(),
    ));
    let fake = FakeTailscale::new(Ok(base_status()));
    // Existing Tailscale share forces the real attach collision path.
    fake.set_share_names(&["my folder"]);
    let folder_path = dir.path().join("My Folder");
    std::fs::create_dir_all(&folder_path).unwrap();
    let folder = {
        let guard = store.lock().unwrap();
        attach_folder(&fake, &guard, &folder_path).unwrap()
    };
    assert_eq!(folder.share_name, "my folder (1)");
    let folder_id = folder.share_name.clone();

    let clock = Arc::new(FixedClock::new(1_700_000_000));
    let (service, addr) = host_service(&fake, store.clone(), clock.clone());
    let base = format!("http://{addr}/tailcloud/v1/link-requests");
    let encoded_id = "my%20folder%20%281%29";
    let policy_url = format!("{base}/policy/{encoded_id}");

    let alice = member("alice@example.com", "1");
    let bob = member("bob@example.com", "2");
    fake.set_whois_loopback(Ok(alice.clone()));

    // Default policy for the real folder id: requests off, Download only,
    // max 7 days, password not required.
    let (status, body) = http_get(&policy_url);
    assert_eq!(status, 200, "{body}");
    let policy: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(policy["sharedFolderId"], "my folder (1)");
    assert_eq!(policy["requestsEnabled"], false);
    assert_eq!(policy["allowedKinds"], json!(["download"]));
    assert_eq!(policy["maxExpiryDays"], 7);
    assert_eq!(policy["passwordRequired"], false);

    // Requests off -> refused with reason.
    let fit_request = json!({
        "sharedFolderId": "my folder (1)",
        "target": "reports/q3.pdf",
        "kind": "download",
        "expiryDays": 7
    });
    let (status, body) = http_post_json(&base, &fit_request);
    assert_eq!(status, 200, "{body}");
    let denied: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(denied["granted"], false);
    assert_eq!(denied["reason"], "requests_disabled");

    // Enable policy via the store (Host settings UI lands in #26).
    store
        .lock()
        .unwrap()
        .set_link_request_policy(&LinkRequestPolicy {
            shared_folder_id: folder_id.clone(),
            requests_enabled: true,
            allowed_kinds: vec!["download".into()],
            max_expiry_days: Some(7),
            password_required: false,
        })
        .unwrap();

    // Auto-granted immediately with the usable link fields.
    let (status, body) = http_post_json(&base, &fit_request);
    assert_eq!(status, 200, "{body}");
    let granted: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(granted["granted"], true);
    let request = &granted["request"];
    assert_eq!(request["sharedFolderId"], "my folder (1)");
    assert_eq!(request["target"], "reports/q3.pdf");
    assert_eq!(request["kind"], "download");
    assert_eq!(request["expiryDays"], 7);
    assert_eq!(request["status"], "active");
    assert_eq!(request["requestedBy"], "alice@example.com");
    assert_eq!(request["createdAt"], "2023-11-14T22:13:20Z");
    assert_eq!(request["expiresAt"], "2023-11-21T22:13:20Z");
    let token = request["shareLink"]["token"].as_str().unwrap();
    assert!(token.len() >= 22);
    assert!(token
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'));
    assert_eq!(request["shareLink"]["path"], format!("/s/{token}"));
    assert_eq!(request["shareLink"]["kind"], "download");
    assert_eq!(request["shareLink"]["sharedFolderId"], "my folder (1)");
    assert_eq!(request["shareLink"]["target"], "reports/q3.pdf");
    assert_eq!(request["shareLink"]["status"], "active");
    let first_request_id = request["id"].as_str().unwrap().to_string();
    let first_token = token.to_string();

    // Deny kind not allowed.
    let drop_request = json!({
        "sharedFolderId": "my folder (1)",
        "target": "inbox",
        "kind": "drop",
        "expiryDays": 7
    });
    let (_, body) = http_post_json(&base, &drop_request);
    let denied: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(denied["granted"], false);
    assert_eq!(denied["reason"], "kind_not_allowed");

    // Deny expiry over the maximum (including never).
    let mut too_long = fit_request.clone();
    too_long["expiryDays"] = json!(8);
    let (_, body) = http_post_json(&base, &too_long);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["reason"],
        "expiry_exceeds_max"
    );
    let mut never = fit_request.clone();
    never["expiryDays"] = Value::Null;
    let (_, body) = http_post_json(&base, &never);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["reason"],
        "expiry_exceeds_max"
    );

    // Password required denial and grant.
    store
        .lock()
        .unwrap()
        .set_link_request_policy(&LinkRequestPolicy {
            shared_folder_id: folder_id.clone(),
            requests_enabled: true,
            allowed_kinds: vec!["download".into(), "drop".into()],
            max_expiry_days: Some(30),
            password_required: true,
        })
        .unwrap();
    let no_password = json!({
        "sharedFolderId": "my folder (1)",
        "target": "reports/q3.pdf",
        "kind": "download",
        "expiryDays": 7
    });
    let (_, body) = http_post_json(&base, &no_password);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["reason"],
        "password_required"
    );
    let with_password = json!({
        "sharedFolderId": "my folder (1)",
        "target": "inbox",
        "kind": "drop",
        "expiryDays": 30,
        "password": "secret"
    });
    let (_, body) = http_post_json(&base, &with_password);
    let granted: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(granted["granted"], true);
    assert_eq!(granted["request"]["passwordSet"], true);
    assert_eq!(granted["request"]["kind"], "drop");

    // Another member sees only their own requests.
    fake.set_whois_loopback(Ok(bob.clone()));
    let (status, body) = http_get(&base);
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["requests"],
        json!([])
    );
    let bob_request = json!({
        "sharedFolderId": "my folder (1)",
        "target": "bob.pdf",
        "kind": "download",
        "expiryDays": 1,
        "password": "pw"
    });
    let (_, body) = http_post_json(&base, &bob_request);
    let bob_granted: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(bob_granted["granted"], true);
    assert_eq!(bob_granted["request"]["requestedBy"], "bob@example.com");

    fake.set_whois_loopback(Ok(alice.clone()));
    let (_, body) = http_get(&base);
    let alice_list: Value = serde_json::from_str(&body).unwrap();
    let alice_requests = alice_list["requests"].as_array().unwrap();
    assert_eq!(alice_requests.len(), 2);
    assert!(alice_requests
        .iter()
        .all(|request| request["requestedBy"] == "alice@example.com"));
    assert!(alice_requests
        .iter()
        .any(|request| request["id"] == first_request_id.as_str()));
    assert!(!alice_requests
        .iter()
        .any(|request| request["requestedBy"] == "bob@example.com"));

    // Expired status after the clock passes expiresAt (first grant was 7 days).
    clock.advance(8 * 86_400);
    let (_, body) = http_get(&base);
    let statuses: HashMap<String, String> = serde_json::from_str::<Value>(&body).unwrap()
        ["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|request| {
            (
                request["id"].as_str().unwrap().to_string(),
                request["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(statuses[&first_request_id], "expired");

    // Revoked status.
    let second_id = alice_list["requests"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    store
        .lock()
        .unwrap()
        .revoke_link_request(&second_id)
        .unwrap();
    let (_, body) = http_get(&base);
    let statuses: HashMap<String, String> = serde_json::from_str::<Value>(&body).unwrap()
        ["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|request| {
            (
                request["id"].as_str().unwrap().to_string(),
                request["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(statuses[&second_id], "revoked");
    // The token in the earlier grant is the stored stub token.
    assert!(first_token.len() >= 22);

    // Unknown id rejected with not-found on policy read and POST.
    assert_eq!(http_get(&format!("{base}/policy/unknown%20share")).0, 404);
    let unknown_post = json!({
        "sharedFolderId": "unknown share",
        "target": "a.txt",
        "kind": "download",
        "expiryDays": 1
    });
    assert_eq!(http_post_json(&base, &unknown_post).0, 404);
    assert_eq!(http_post_json(&base, &json!({"bad": true})).0, 400);
    let bad_target = json!({
        "sharedFolderId": "my folder (1)",
        "target": "../secret",
        "kind": "download",
        "expiryDays": 1
    });
    assert_eq!(http_post_json(&base, &bad_target).0, 400);

    // Removed id rejected with not-found on policy read and POST.
    {
        let guard = store.lock().unwrap();
        remove_folder(&fake, &guard, &folder_id).unwrap();
    }
    assert_eq!(http_get(&policy_url).0, 404);
    assert_eq!(http_post_json(&base, &fit_request).0, 404);

    // No file-operation routes on 47800.
    for path in [
        "/tailcloud/v1/files",
        "/tailcloud/v1/browse",
        "/tailcloud/v1/download",
        "/tailcloud/v1/upload",
        "/tailcloud/v1/folders/rename",
    ] {
        assert_eq!(http_get(&format!("http://{addr}{path}")).0, 404, "{path}");
    }
    drop(service);
}

#[test]
fn granted_link_request_is_a_unified_live_link_managed_by_the_host_and_alerts() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(
        Store::open(&dir.path().join("app.tailcloud").join("store.sqlite3")).unwrap(),
    ));
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(folder_path.join("inbox")).unwrap();
    std::fs::write(folder_path.join("report.pdf"), b"%PDF-1.4 report").unwrap();
    {
        let guard = store.lock().unwrap();
        guard
            .insert_shared_folder(&SharedFolder {
                share_name: "documents".to_string(),
                name: "Documents".to_string(),
                path: folder_path.to_string_lossy().into_owned(),
            })
            .unwrap();
        guard
            .set_link_request_policy(&LinkRequestPolicy {
                shared_folder_id: "documents".to_string(),
                requests_enabled: true,
                allowed_kinds: vec!["download".into(), "drop".into()],
                max_expiry_days: Some(7),
                password_required: false,
            })
            .unwrap();
    }

    let fake = FakeTailscale::new(Ok(status_with_funnel()));
    fake.set_whois_loopback(Ok(member("alice@example.com", "1")));
    let clock = Arc::new(FixedClock::new(1_700_000_000));
    let notifier = FakeNotifier::default();
    let link_server = start_link_server(LinkServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: Arc::new(SystemDiskSpace),
        notifier: Arc::new(notifier.clone()),
    })
    .unwrap();
    let link_port = link_server.local_addr().port();
    let (service, addr) = {
        let service = start_host_service(HostServiceConfig {
            bind_addrs: vec!["127.0.0.1:0".parse().unwrap()],
            hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
            tailscale: Arc::new(fake.clone()),
            store: store.clone(),
            clock: clock.clone(),
            link_port: Some(link_port),
            notifier: Arc::new(notifier.clone()),
        })
        .unwrap();
        let addr = service.local_addrs()[0];
        (service, addr)
    };
    let base = format!("http://{addr}/tailcloud/v1/link-requests");

    // Auto-granted download request creates a real Share Link and mounts Funnel.
    let (status, body) = http_post_json(
        &base,
        &json!({
            "sharedFolderId": "documents",
            "target": "report.pdf",
            "kind": "download",
            "expiryDays": 7
        }),
    );
    assert_eq!(status, 200, "{body}");
    let granted: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(granted["granted"], true);
    let first_id = granted["request"]["id"].as_str().unwrap().to_string();
    let first_token = granted["request"]["shareLink"]["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        granted["request"]["shareLink"]["path"],
        format!("/s/{first_token}")
    );
    assert_eq!(
        granted["request"]["shareLink"]["url"],
        format!("https://host1.tail123.ts.net/s/{first_token}")
    );
    assert_eq!(granted["request"]["requestedBy"], "alice@example.com");
    assert_eq!(granted["request"]["passwordSet"], false);

    let config = fake.serve_config();
    let expected_proxy = format!("http://127.0.0.1:{link_port}");
    assert_eq!(
        config["Web"]["host1.tail123.ts.net:443"]["Handlers"]["/"]["Proxy"].as_str(),
        Some(expected_proxy.as_str())
    );
    assert_eq!(
        config["AllowFunnel"]["host1.tail123.ts.net:443"],
        json!(true)
    );
    let host = remembered_funnel_hostname(&store.lock().unwrap()).unwrap();
    let port = remembered_funnel_port(&store.lock().unwrap()).unwrap();
    assert_eq!(
        recipient_url(&host, port, &first_token),
        format!("https://host1.tail123.ts.net/s/{first_token}")
    );

    // Copy URL is served by the loopback link server and is a first-class
    // Share Link with the caller's LoginName in the created log entry.
    let (status, page) = http_get(&format!("http://127.0.0.1:{link_port}/s/{first_token}"));
    assert_eq!(status, 200);
    assert!(page.contains("report.pdf"));
    {
        let guard = store.lock().unwrap();
        let links = guard.share_links_for("documents").unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].id, first_id);
        assert_eq!(links[0].target_kind, "file");
        assert_eq!(links[0].requested_by.as_deref(), Some("alice@example.com"));
        let events = link_log(&guard, &first_id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "created");
        assert_eq!(events[0].name.as_deref(), Some("report.pdf"));
        assert_eq!(events[0].login_name.as_deref(), Some("alice@example.com"));
    }
    let alerts = notifier.alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].0, "Link Request granted");
    assert!(alerts[0].1.contains("alice@example.com"));
    assert!(alerts[0].1.contains("report.pdf"));

    // Host Edit changes label and sets an Argon2id password that the link
    // server's existing password gate enforces.
    {
        let guard = store.lock().unwrap();
        let edited = edit_link(
            &fake,
            &guard,
            clock.as_ref(),
            link_port,
            &first_id,
            EditLinkRequest {
                label: Some("Client report"),
                expiry: ExpiryUpdate::Keep,
                password: PasswordUpdate::Set("edited pass"),
            },
        )
        .unwrap();
        assert_eq!(edited.label.as_deref(), Some("Client report"));
        let hash = edited.password_hash.clone().unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("edited pass"));
    }
    let (status, prompt) = http_get(&format!("http://127.0.0.1:{link_port}/s/{first_token}"));
    assert_eq!(status, 200);
    assert!(prompt.contains("Enter the password"));

    // Alerts off silences the grant notification; a submitted password is
    // hashed with Argon2id and enforced, and a drop grant lands in the unified
    // store with folder target kind.
    store.lock().unwrap().set_alerts_enabled(false).unwrap();
    let alerts_before = notifier.alerts().len();
    let (status, body) = http_post_json(
        &base,
        &json!({
            "sharedFolderId": "documents",
            "target": "inbox",
            "kind": "drop",
            "expiryDays": 7,
            "password": "client-pass"
        }),
    );
    assert_eq!(status, 200, "{body}");
    let granted: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(granted["granted"], true);
    assert_eq!(granted["request"]["passwordSet"], true);
    let second_id = granted["request"]["id"].as_str().unwrap().to_string();
    let second_token = granted["request"]["shareLink"]["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(notifier.alerts().len(), alerts_before);
    {
        let guard = store.lock().unwrap();
        let links = guard.share_links_for("documents").unwrap();
        assert_eq!(links.len(), 2);
        let second = links.iter().find(|link| link.id == second_id).unwrap();
        assert_eq!(second.kind, "drop");
        assert_eq!(second.target_kind, "folder");
        assert_eq!(second.requested_by.as_deref(), Some("alice@example.com"));
        let hash = second.password_hash.clone().unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("client-pass"));
        let events = link_log(&guard, &second_id).unwrap();
        assert_eq!(events[0].event, "created");
        assert_eq!(events[0].login_name.as_deref(), Some("alice@example.com"));
    }
    let (status, prompt) = http_get(&format!("http://127.0.0.1:{link_port}/s/{second_token}"));
    assert_eq!(status, 200);
    assert!(prompt.contains("Enter the password"));

    // Host Revoke stops the granted URL immediately and is reflected back in
    // the Client's own request list.
    revoke_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        link_port,
        &first_id,
    )
    .unwrap();
    let (status, gone) = http_get(&format!("http://127.0.0.1:{link_port}/s/{first_token}"));
    assert_eq!(status, 404);
    assert!(gone.contains("This link is no longer available."));
    let (_, list_body) = http_get(&base);
    let list: Value = serde_json::from_str(&list_body).unwrap();
    let requests = list["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["id"], second_id);
    assert_eq!(requests[1]["id"], first_id);
    assert_eq!(requests[1]["status"], "revoked");
    assert_eq!(requests[0]["status"], "active");

    // Host Delete removes the link, its log and stops its URL immediately.
    delete_link(
        &fake,
        &store.lock().unwrap(),
        clock.as_ref(),
        link_port,
        &second_id,
    )
    .unwrap();
    let (status, gone) = http_get(&format!("http://127.0.0.1:{link_port}/s/{second_token}"));
    assert_eq!(status, 404);
    assert!(gone.contains("This link is no longer available."));
    {
        let guard = store.lock().unwrap();
        assert!(guard.share_link_by_id(&second_id).unwrap().is_none());
        assert!(guard.link_events_for(&second_id).unwrap().is_empty());
    }
    let (_, list_body) = http_get(&base);
    let list: Value = serde_json::from_str(&list_body).unwrap();
    let requests = list["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["id"], first_id);

    service.shutdown();
    link_server.shutdown();
}

struct ClientRequestHarness {
    _temp: tempfile::TempDir,
    share_name: String,
    store: Arc<Mutex<Store>>,
    fake: FakeTailscale,
    clock: Arc<FixedClock>,
    notifier: FakeNotifier,
    link_port: u16,
    client: LinkRequestClient,
    service: RunningHostService,
    link_server: RunningLinkServer,
}

impl ClientRequestHarness {
    fn new(share_name: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let store = Arc::new(Mutex::new(
            Store::open(&temp.path().join("app.tailcloud").join("store.sqlite3")).unwrap(),
        ));
        let folder_path = temp.path().join("Documents");
        std::fs::create_dir_all(folder_path.join("Inbox")).unwrap();
        std::fs::write(folder_path.join("report.pdf"), b"%PDF-1.4 report").unwrap();
        {
            let guard = store.lock().unwrap();
            guard
                .insert_shared_folder(&SharedFolder {
                    share_name: share_name.to_string(),
                    name: "Documents".to_string(),
                    path: folder_path.to_string_lossy().into_owned(),
                })
                .unwrap();
        }
        let fake = FakeTailscale::new(Ok(status_with_funnel()));
        fake.set_whois_loopback(Ok(member("alice@example.com", "1")));
        let clock = Arc::new(FixedClock::new(1_700_000_000));
        let notifier = FakeNotifier::default();
        let link_server = start_link_server(LinkServerConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            store: store.clone(),
            clock: clock.clone(),
            disk_space: Arc::new(SystemDiskSpace),
            notifier: Arc::new(notifier.clone()),
        })
        .unwrap();
        let link_port = link_server.local_addr().port();
        let service = start_host_service(HostServiceConfig {
            bind_addrs: vec!["127.0.0.1:0".parse().unwrap()],
            hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
            tailscale: Arc::new(fake.clone()),
            store: store.clone(),
            clock: clock.clone(),
            link_port: Some(link_port),
            notifier: Arc::new(notifier.clone()),
        })
        .unwrap();
        let host_addr = service.local_addrs()[0];
        let client = LinkRequestClient::new(LinkRequestClientConfig::with_base_url(
            format!("http://{host_addr}"),
            Duration::from_secs(5),
        ));
        Self {
            _temp: temp,
            share_name: share_name.to_string(),
            store,
            fake,
            clock,
            notifier,
            link_port,
            client,
            service,
            link_server,
        }
    }

    fn set_policy(
        &self,
        enabled: bool,
        kinds: &[&str],
        max_expiry_days: Option<u32>,
        password_required: bool,
    ) {
        self.store
            .lock()
            .unwrap()
            .set_link_request_policy(&LinkRequestPolicy {
                shared_folder_id: self.share_name.clone(),
                requests_enabled: enabled,
                allowed_kinds: kinds.iter().map(|kind| kind.to_string()).collect(),
                max_expiry_days,
                password_required,
            })
            .unwrap();
    }

    fn as_user(&self, login_name: &str, user_id: &str) {
        self.fake
            .set_whois_loopback(Ok(member(login_name, user_id)));
    }

    fn submission(
        &self,
        target: &str,
        kind: &str,
        expiry_days: Option<u32>,
        password: Option<&str>,
    ) -> LinkRequestSubmission {
        LinkRequestSubmission {
            shared_folder_id: self.share_name.clone(),
            target: target.to_string(),
            kind: kind.to_string(),
            expiry_days,
            password: password.map(str::to_string),
        }
    }

    fn link_count(&self) -> usize {
        self.store
            .lock()
            .unwrap()
            .share_links_for(&self.share_name)
            .unwrap()
            .len()
    }

    fn shutdown(self) {
        self.service.shutdown();
        self.link_server.shutdown();
    }
}

#[test]
fn shared_folder_id_helper_target_validation_and_client_config_cover_sanitised_forms() {
    assert_eq!(
        shared_folder_id_from_taildrive_path("/example.com/host-box/my folder (1)/Q3 report.pdf")
            .as_deref(),
        Some("my folder (1)")
    );
    assert_eq!(
        shared_folder_id_from_taildrive_path("/example.com/host-box/my%20folder%20%281%29/Inbox")
            .as_deref(),
        Some("my folder (1)")
    );
    assert_eq!(
        shared_folder_id_from_taildrive_path("/example.com/host-box/documents").as_deref(),
        Some("documents")
    );
    assert_eq!(
        shared_folder_id_from_taildrive_path("/corp.ts.net/host/my_folder_(2)/a/b").as_deref(),
        Some("my_folder_(2)")
    );
    for invalid in [
        "",
        "example.com/host/share/a",
        "/example.com/host",
        "/example.com//share/a",
        "/example.com/host/./a",
        "/example.com/host/../a",
        "/example.com/host/%2E%2E/a",
        "/example.com/host/a%2Fb/c",
        "/example.com/host/%FF/a",
    ] {
        assert_eq!(
            shared_folder_id_from_taildrive_path(invalid),
            None,
            "{invalid}"
        );
    }

    assert!(validate_link_request_target("report.pdf").is_ok());
    assert!(validate_link_request_target("Inbox/note.txt").is_ok());
    for invalid in [
        "", "/abs", ".", "..", "a/../b", "a//b", "a/", "a\\b", "a\0b",
    ] {
        assert!(
            matches!(
                validate_link_request_target(invalid),
                Err(LinkRequestClientError::InvalidRequest(_))
            ),
            "{invalid}"
        );
    }

    let config =
        LinkRequestClientConfig::for_host("host1.tail123.ts.net.", Duration::from_secs(3)).unwrap();
    assert_eq!(config.base_url, "http://host1.tail123.ts.net:47800");
    assert!(matches!(
        LinkRequestClientConfig::for_host("", Duration::from_secs(3)),
        Err(LinkRequestClientError::InvalidRequest(_))
    ));
    assert!(matches!(
        LinkRequestClientConfig::for_host("bad/host", Duration::from_secs(3)),
        Err(LinkRequestClientError::InvalidRequest(_))
    ));
}

#[test]
fn client_link_request_round_trip_encodes_share_id_serves_url_and_maps_denials_and_errors() {
    let h = ClientRequestHarness::new("my folder (1)");

    // Policy read works for a literal share name with spaces/parentheses.
    let policy = h.client.get_policy("my folder (1)").unwrap();
    assert_eq!(policy.shared_folder_id, "my folder (1)");
    assert!(!policy.requests_enabled);
    assert_eq!(policy.allowed_kinds, vec!["download".to_string()]);
    assert_eq!(policy.max_expiry_days, Some(7));
    assert!(!policy.password_required);

    // Requests off denial is a normal 200 refusal with the Host's message.
    let denied = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(7), None))
        .unwrap();
    assert!(!denied.granted);
    assert_eq!(denied.reason.as_deref(), Some("requests_disabled"));
    assert!(denied.message.is_some());
    assert!(denied.request.is_none());

    // Unknown ids are 404 and do not create anything.
    assert!(matches!(
        h.client.get_policy("unknown share"),
        Err(LinkRequestClientError::NotFound)
    ));
    assert!(matches!(
        h.client.submit(&LinkRequestSubmission {
            shared_folder_id: "unknown share".to_string(),
            target: "report.pdf".to_string(),
            kind: "download".to_string(),
            expiry_days: Some(7),
            password: None,
        }),
        Err(LinkRequestClientError::NotFound)
    ));
    assert_eq!(h.link_count(), 0);

    // The 47800 whois membership gate rejects a non-member device.
    h.as_user("guest@example.com", "999");
    assert!(matches!(
        h.client.get_policy("my folder (1)"),
        Err(LinkRequestClientError::Forbidden)
    ));
    assert!(matches!(
        h.client.list_requests(),
        Err(LinkRequestClientError::Forbidden)
    ));
    assert!(matches!(
        h.client
            .submit(&h.submission("report.pdf", "download", Some(7), None)),
        Err(LinkRequestClientError::Forbidden)
    ));
    h.as_user("alice@example.com", "1");
    assert_eq!(h.link_count(), 0);

    // Enable requests: download + drop, max 7 days, password optional.
    h.set_policy(true, &["download", "drop"], Some(7), false);

    // Allowed Download request returns a usable URL served by the link server.
    let granted = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(7), None))
        .unwrap();
    assert!(granted.granted);
    let download_request = granted.request.expect("granted request");
    assert_eq!(download_request.shared_folder_id, "my folder (1)");
    assert_eq!(download_request.target, "report.pdf");
    assert_eq!(download_request.kind, "download");
    assert_eq!(download_request.status, "active");
    assert_eq!(download_request.requested_by, "alice@example.com");
    assert!(!download_request.password_set);
    assert_eq!(
        download_request.share_link.path,
        format!("/s/{}", download_request.share_link.token)
    );
    let expected_url = format!(
        "https://host1.tail123.ts.net/s/{}",
        download_request.share_link.token
    );
    assert_eq!(download_request.share_link.url, expected_url);
    let (status, page) = http_get(&format!(
        "http://127.0.0.1:{}/s/{}",
        h.link_port, download_request.share_link.token
    ));
    assert_eq!(status, 200);
    assert!(page.contains("report.pdf"));

    // Drop request on a folder returns a URL serving the upload page.
    let drop_grant = h
        .client
        .submit(&h.submission("Inbox", "drop", Some(7), None))
        .unwrap();
    assert!(drop_grant.granted);
    let drop_request = drop_grant.request.expect("drop request");
    assert_eq!(drop_request.kind, "drop");
    assert_eq!(drop_request.target, "Inbox");
    assert!(drop_request
        .share_link
        .url
        .starts_with("https://host1.tail123.ts.net/s/"));
    let (status, upload_page) = http_get(&format!(
        "http://127.0.0.1:{}/s/{}",
        h.link_port, drop_request.share_link.token
    ));
    assert_eq!(status, 200);
    assert!(upload_page.contains("Upload files to Inbox"));

    // Denials: kind not allowed.
    let before_denials = h.link_count();
    h.set_policy(true, &["download"], Some(7), false);
    let kind_denied = h
        .client
        .submit(&h.submission("Inbox", "drop", Some(7), None))
        .unwrap();
    assert!(!kind_denied.granted);
    assert_eq!(kind_denied.reason.as_deref(), Some("kind_not_allowed"));
    assert!(kind_denied.message.is_some());
    assert_eq!(h.link_count(), before_denials);

    // Denials: expiry above max (including Never when max is set).
    let expiry_denied = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(30), None))
        .unwrap();
    assert!(!expiry_denied.granted);
    assert_eq!(expiry_denied.reason.as_deref(), Some("expiry_exceeds_max"));
    let never_denied = h
        .client
        .submit(&h.submission("report.pdf", "download", None, None))
        .unwrap();
    assert!(!never_denied.granted);
    assert_eq!(never_denied.reason.as_deref(), Some("expiry_exceeds_max"));
    assert_eq!(h.link_count(), before_denials);

    // Denials: password required, then a submitted password is Argon2id-hashed
    // and enforced by the link server.
    h.set_policy(true, &["download"], Some(7), true);
    let password_denied = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(7), None))
        .unwrap();
    assert!(!password_denied.granted);
    assert_eq!(password_denied.reason.as_deref(), Some("password_required"));
    assert_eq!(h.link_count(), before_denials);

    let alerts_before = h.notifier.alerts().len();
    let protected = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(7), Some("client-pass")))
        .unwrap();
    assert!(protected.granted);
    let protected_request = protected.request.expect("protected request");
    assert!(protected_request.password_set);
    {
        let guard = h.store.lock().unwrap();
        let link = guard
            .share_link_by_id(&protected_request.id)
            .unwrap()
            .unwrap();
        let hash = link.password_hash.clone().unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(!hash.contains("client-pass"));
        assert_eq!(link.requested_by.as_deref(), Some("alice@example.com"));
        let events = link_log(&guard, &protected_request.id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "created");
        assert_eq!(events[0].login_name.as_deref(), Some("alice@example.com"));
        assert_eq!(events[0].name.as_deref(), Some("report.pdf"));
    }
    assert!(h.notifier.alerts().len() > alerts_before);
    let (status, prompt) = http_get(&format!(
        "http://127.0.0.1:{}/s/{}",
        h.link_port, protected_request.share_link.token
    ));
    assert_eq!(status, 200);
    assert!(prompt.contains("Enter the password"));

    // Removed Shared Folder ids are 404 and never default/grant.
    let removed_before = h.link_count();
    h.store
        .lock()
        .unwrap()
        .remove_shared_folder("my folder (1)")
        .unwrap();
    assert!(matches!(
        h.client.get_policy("my folder (1)"),
        Err(LinkRequestClientError::NotFound)
    ));
    assert!(matches!(
        h.client
            .submit(&h.submission("report.pdf", "download", Some(1), None)),
        Err(LinkRequestClientError::NotFound)
    ));
    assert_eq!(h.link_count(), removed_before);

    // Unreachable service maps to HostOffline with the configured timeout.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_addr = listener.local_addr().unwrap();
    drop(listener);
    let offline = LinkRequestClient::new(LinkRequestClientConfig::with_base_url(
        format!("http://{closed_addr}"),
        Duration::from_millis(500),
    ));
    assert!(matches!(
        offline.get_policy("my folder (1)"),
        Err(LinkRequestClientError::HostOffline(_))
    ));
    h.shutdown();
}

#[test]
fn client_link_request_ownership_isolation_and_host_status_changes_reflect_in_lists() {
    let h = ClientRequestHarness::new("my folder (1)");
    h.set_policy(true, &["download", "drop"], Some(7), false);

    let alice_download = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(1), None))
        .unwrap()
        .request
        .expect("alice download");
    let alice_drop = h
        .client
        .submit(&h.submission("Inbox", "drop", Some(7), None))
        .unwrap()
        .request
        .expect("alice drop");
    let alice_list = h.client.list_requests().unwrap();
    assert_eq!(alice_list.len(), 2);
    assert!(alice_list
        .iter()
        .all(|request| request.requested_by == "alice@example.com"));
    assert!(alice_list
        .iter()
        .any(|request| request.id == alice_download.id));
    assert!(alice_list.iter().any(|request| request.id == alice_drop.id));
    assert!(alice_list
        .iter()
        .all(|request| !request.share_link.url.is_empty()));
    assert_eq!(alice_list[0].shared_folder_id, "my folder (1)");

    // Bob has a distinct whois LoginName and sees only his own requests.
    h.as_user("bob@example.com", "2");
    assert!(h.client.list_requests().unwrap().is_empty());
    let bob_request = h
        .client
        .submit(&h.submission("report.pdf", "download", Some(7), None))
        .unwrap()
        .request
        .expect("bob request");
    assert_eq!(bob_request.requested_by, "bob@example.com");
    assert_ne!(bob_request.id, alice_download.id);
    assert_ne!(bob_request.id, alice_drop.id);
    let bob_list = h.client.list_requests().unwrap();
    assert_eq!(bob_list.len(), 1);
    assert_eq!(bob_list[0].id, bob_request.id);
    assert!(!bob_list
        .iter()
        .any(|request| request.id == alice_download.id));

    h.as_user("alice@example.com", "1");
    let alice_list = h.client.list_requests().unwrap();
    assert_eq!(alice_list.len(), 2);
    assert!(!alice_list
        .iter()
        .any(|request| request.id == bob_request.id));

    // Host revoke shows as revoked while retaining the request entry.
    revoke_link(
        &h.fake,
        &h.store.lock().unwrap(),
        h.clock.as_ref(),
        h.link_port,
        &alice_download.id,
    )
    .unwrap();
    let after_revoke = h.client.list_requests().unwrap();
    let revoked = after_revoke
        .iter()
        .find(|request| request.id == alice_download.id)
        .expect("revoked request still listed");
    assert_eq!(revoked.status, "revoked");
    assert_eq!(revoked.share_link.status, "revoked");

    // Injected-clock expiry transitions the other request to expired.
    h.clock.advance(8 * 86_400);
    let after_expiry = h.client.list_requests().unwrap();
    let expired = after_expiry
        .iter()
        .find(|request| request.id == alice_drop.id)
        .expect("expired request listed");
    assert_eq!(expired.status, "expired");
    let revoked_after_expiry = after_expiry
        .iter()
        .find(|request| request.id == alice_download.id)
        .expect("revoked stays listed");
    assert_eq!(revoked_after_expiry.status, "revoked");

    // Host permanent delete removes the request from that Client's list.
    delete_link(
        &h.fake,
        &h.store.lock().unwrap(),
        h.clock.as_ref(),
        h.link_port,
        &bob_request.id,
    )
    .unwrap();
    h.as_user("bob@example.com", "2");
    assert!(h.client.list_requests().unwrap().is_empty());

    h.as_user("alice@example.com", "1");
    delete_link(
        &h.fake,
        &h.store.lock().unwrap(),
        h.clock.as_ref(),
        h.link_port,
        &alice_drop.id,
    )
    .unwrap();
    let after_delete = h.client.list_requests().unwrap();
    assert_eq!(after_delete.len(), 1);
    assert_eq!(after_delete[0].id, alice_download.id);
    assert_eq!(after_delete[0].status, "revoked");

    h.shutdown();
}

// ---- port busy seam ---------------------------------------------------------------------------

#[test]
fn link_server_refuses_non_loopback_and_host_service_binds_only_configured_address() {
    let (_dir, store) = temp_store();
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::new(1_700_000_000));
    let refused = match start_link_server(LinkServerConfig {
        bind_addr: "0.0.0.0:0".parse().unwrap(),
        store: store.clone(),
        clock: clock.clone(),
        disk_space: Arc::new(SystemDiskSpace),
        notifier: Arc::new(NoopNotifier),
    }) {
        Ok(server) => {
            server.shutdown();
            panic!("link server must refuse non-loopback bind");
        }
        Err(err) => err,
    };
    assert!(matches!(
        refused,
        tailcloud_core::links::LinkServerStartError::NonLoopback(addr)
            if addr.ip().is_unspecified()
    ));

    let fake = FakeTailscale::new(Ok(base_status()));
    let wildcard_host = start_host_service(HostServiceConfig {
        bind_addrs: vec!["0.0.0.0:0".parse().unwrap()],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake.clone()),
        store: store.clone(),
        clock: clock.clone(),
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    });
    assert!(matches!(
        wildcard_host,
        Err(HostServiceStartError::Bind { addr, .. }) if addr.ip().is_unspecified()
    ));

    let service = start_host_service(HostServiceConfig {
        bind_addrs: vec!["127.0.0.1:0".parse().unwrap()],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    })
    .unwrap();
    let addrs = service.local_addrs().to_vec();
    assert_eq!(addrs.len(), 1);
    assert!(addrs[0].ip().is_loopback());
    assert_ne!(addrs[0].port(), 0);
    // Make a request first so the server task is subscribed to shutdown
    // before we stop it (avoids a shutdown-before-start race).
    assert_eq!(
        http_get(&format!("http://{}{}", addrs[0], HELLO_PATH)).0,
        200
    );
    service.shutdown();
}

#[test]
fn host_service_start_reports_port_in_use_and_recovers() {
    let holder = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = holder.local_addr().unwrap();
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    let clock = Arc::new(FixedClock::new(1_700_000_000));

    let result = start_host_service(HostServiceConfig {
        bind_addrs: vec![addr],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake.clone()),
        store: store.clone(),
        clock: clock.clone(),
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    });
    assert!(matches!(result, Err(HostServiceStartError::PortInUse(found)) if found == addr));

    drop(holder);
    let service = start_host_service(HostServiceConfig {
        bind_addrs: vec![addr],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    });
    assert!(service.is_ok());
    let service = service.unwrap();
    assert_eq!(service.local_addrs(), &[addr]);
    assert_eq!(http_get(&format!("http://{addr}{HELLO_PATH}")).0, 200);
    service.shutdown();
}

#[test]
fn host_service_starts_with_partial_bind_and_reports_skipped_address() {
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let bindable = SocketAddr::from(([127, 0, 0, 1], port));
    // TEST-NET-1 is not assigned locally, so bind fails with EADDRNOTAVAIL
    // (the Windows IPv6 symptom from issue #51).
    let unassignable = SocketAddr::from(([192, 0, 2, 1], port));
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    let clock = Arc::new(FixedClock::new(1_700_000_000));

    let service = start_host_service(HostServiceConfig {
        bind_addrs: vec![bindable, unassignable],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    })
    .expect("partial bind must still start the Host service");

    assert_eq!(service.local_addrs(), &[bindable]);
    assert_eq!(service.skipped_addrs().len(), 1);
    assert_eq!(service.skipped_addrs()[0].addr, unassignable);
    assert!(!service.skipped_addrs()[0].error.is_empty());
    let (status, body) = http_get(&format!("http://{bindable}{HELLO_PATH}"));
    assert_eq!(status, 200);
    let hello = HelloPayload::from_json(&body).unwrap();
    assert_eq!(hello.node_id, "n-host");
    service.shutdown();
}

#[test]
fn host_service_fails_when_all_addresses_are_unbindable() {
    let unassignable = SocketAddr::from(([192, 0, 2, 1], 0));
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    let clock = Arc::new(FixedClock::new(1_700_000_000));

    let result = start_host_service(HostServiceConfig {
        bind_addrs: vec![unassignable],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    });
    assert!(matches!(
        result,
        Err(HostServiceStartError::Bind { addr, .. }) if addr == unassignable
    ));
}

#[test]
fn host_service_port_in_use_aborts_partial_bind_and_releases_successes() {
    let holder = TcpListener::bind("127.0.0.1:0").unwrap();
    let occupied = holder.local_addr().unwrap();
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let free = probe.local_addr().unwrap();
    drop(probe);
    let fake = FakeTailscale::new(Ok(base_status()));
    let (_dir, store) = temp_store();
    let clock = Arc::new(FixedClock::new(1_700_000_000));

    let result = start_host_service(HostServiceConfig {
        bind_addrs: vec![free, occupied],
        hello: HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        tailscale: Arc::new(fake),
        store,
        clock,
        link_port: None,
        notifier: Arc::new(NoopNotifier),
    });
    assert!(matches!(result, Err(HostServiceStartError::PortInUse(found)) if found == occupied));
    // The free listener bound before the in-use address must have been
    // dropped, preserving the single-Host invariant.
    let rebound = TcpListener::bind(free).expect("partial listener released");
    drop(rebound);
    drop(holder);
}

// ---- Desktop discovery ------------------------------------------------------------------------

fn discovery_with_peer_servers(
    fake: &FakeTailscale,
    status: TailscaleStatus,
    responder: &RawServer,
    names: &[&str],
) -> Discovery {
    fake.set_status(Ok(status));
    let mut overrides = BTreeMap::new();
    for name in names {
        overrides.insert((*name).to_string(), responder.addr);
    }
    let config = DiscoveryConfig {
        port: 47800,
        probe_timeout: Duration::from_millis(150),
        refresh_interval_secs: 30,
        endpoint_overrides: overrides,
    };
    Discovery::new(
        Arc::new(fake.clone()),
        config,
        Arc::new(FixedClock::new(2_000)),
    )
}

#[test]
fn discovery_probes_member_hosts_ignores_foreign_and_keeps_offline_last_seen() {
    let healthy = Arc::new(AtomicBool::new(true));
    let healthy_handler = healthy.clone();
    let peer_hello = HelloPayload::for_host("Peer A", "n-peer-a", "peer-a.tail123.ts.net");
    let responder = RawServer::start(move |request| {
        if request.path != HELLO_PATH || request.method != "GET" {
            return RawResponse::json("not found").status(404);
        }
        if !healthy_handler.load(Ordering::SeqCst) {
            return RawResponse::json("down").status(500);
        }
        RawResponse::json(peer_hello.to_json().unwrap())
    });
    let foreign = RawServer::start(|_| RawResponse {
        status: 200,
        content_type: "text/html".to_string(),
        body: "<html>not tailcloud</html>".to_string(),
    });
    let malformed = RawServer::start(|_| {
        RawResponse::json(
            json!({
                "appId": APP_ID, "protocolVersion": 1, "role": "client",
                "displayName": "x", "nodeId": "n", "magicDnsName": "x"
            })
            .to_string(),
        )
    });
    let mismatched = RawServer::start(|_| {
        RawResponse::json(
            HelloPayload::for_host("Other", "n-other", "somebody-else.tail123.ts.net")
                .to_json()
                .unwrap(),
        )
    });

    let fake = FakeTailscale::new(Ok(base_status()));
    let mut status = base_status();
    // Own member host.
    status
        .peers
        .push(peer("n-peer-a", "peer-a", "100.64.0.2", true, "1"));
    // Tagged peer and shared-in guest are skipped entirely.
    let mut tagged = peer("n-tagged", "tagged", "100.64.0.3", true, "1");
    tagged.tags = vec!["tag:server".into()];
    status.peers.push(tagged);
    let guest = peer("n-guest", "guest", "100.64.0.4", true, "999");
    status.peers.push(guest);
    // Foreign, malformed, mismatched and slow responders are ignored.
    status
        .peers
        .push(peer("n-foreign", "foreign", "100.64.0.5", true, "1"));
    status
        .peers
        .push(peer("n-malformed", "malformed", "100.64.0.6", true, "1"));
    status
        .peers
        .push(peer("n-mismatch", "mismatch", "100.64.0.7", true, "1"));

    let mut overrides = BTreeMap::new();
    overrides.insert("peer-a.tail123.ts.net".to_string(), responder.addr);
    overrides.insert("tagged.tail123.ts.net".to_string(), responder.addr);
    overrides.insert("guest.tail123.ts.net".to_string(), responder.addr);
    overrides.insert("foreign.tail123.ts.net".to_string(), foreign.addr);
    overrides.insert("malformed.tail123.ts.net".to_string(), malformed.addr);
    overrides.insert("mismatch.tail123.ts.net".to_string(), mismatched.addr);

    fake.set_status(Ok(status.clone()));
    let clock = Arc::new(FixedClock::new(2_000));
    let discovery = Discovery::new(
        Arc::new(fake.clone()),
        DiscoveryConfig {
            port: 47800,
            probe_timeout: Duration::from_secs(2),
            refresh_interval_secs: 30,
            endpoint_overrides: overrides,
        },
        clock.clone(),
    );

    let hosts = discovery.refresh();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].display_name, "Peer A");
    assert_eq!(hosts[0].node_id, "n-peer-a");
    assert_eq!(hosts[0].magic_dns_name, "peer-a.tail123.ts.net");
    assert!(hosts[0].online);
    assert_eq!(hosts[0].last_seen, Some(2_000));
    // Skipped peers were never probed.
    assert_eq!(responder.hits(), 1);
    assert_eq!(foreign.hits(), 1);
    assert_eq!(malformed.hits(), 1);
    assert_eq!(mismatched.hits(), 1);

    // Host becomes unreachable: stays listed Offline with last successful
    // probe time, not dropped.
    healthy.store(false, Ordering::SeqCst);
    clock.advance(30);
    let hosts = discovery.on_timer_tick().expect("timer due after 30s");
    assert_eq!(hosts.len(), 1);
    assert!(!hosts[0].online);
    assert_eq!(hosts[0].last_seen, Some(2_000));
    assert_eq!(responder.hits(), 2);

    // Host goes offline in Tailscale status: still listed Offline, no probe.
    status.peers[0].online = false;
    fake.set_status(Ok(status.clone()));
    let hosts = discovery.on_peer_state_change();
    assert_eq!(hosts.len(), 1);
    assert!(!hosts[0].online);
    assert_eq!(hosts[0].last_seen, Some(2_000));
    assert_eq!(responder.hits(), 2);

    // Timer gating uses the injected clock: not due at 29s, due at 30s.
    let hosts = discovery.snapshot();
    assert_eq!(hosts[0].last_seen, Some(2_000));
    let due_before = discovery.timer_due();
    clock.advance(29);
    let before = responder.hits();
    assert!(discovery.on_timer_tick().is_none());
    assert_eq!(responder.hits(), before);
    clock.advance(1);
    assert!(discovery.on_timer_tick().is_some());
    assert_eq!(responder.hits(), 2, "offline peer should not be probed");
    let _ = due_before;

    // Peer-state change refresh finds a newly online Host immediately.
    healthy.store(true, Ordering::SeqCst);
    status.peers[0].online = true;
    fake.set_status(Ok(status));
    let hosts = discovery.on_peer_state_change();
    assert_eq!(hosts.len(), 1);
    assert!(hosts[0].online);
    assert_eq!(hosts[0].last_seen, Some(2_060));
    assert_eq!(responder.hits(), 3);
}

#[test]
fn discovery_probe_timeout_is_bounded_and_ignores_silent_responder() {
    let slow = RawServer::start(|_| {
        std::thread::sleep(Duration::from_millis(1000));
        RawResponse::json(
            HelloPayload::for_host("Slow", "n-slow", "slow.tail123.ts.net")
                .to_json()
                .unwrap(),
        )
    });
    let fake = FakeTailscale::new(Ok(base_status()));
    let mut status = base_status();
    status
        .peers
        .push(peer("n-slow", "slow", "100.64.0.8", true, "1"));
    let config = DiscoveryConfig {
        port: 47800,
        probe_timeout: Duration::from_millis(200),
        refresh_interval_secs: 30,
        endpoint_overrides: BTreeMap::from([("slow.tail123.ts.net".to_string(), slow.addr)]),
    };
    let discovery = Discovery::new(
        Arc::new(fake.clone()),
        config,
        Arc::new(FixedClock::new(2_000)),
    );
    fake.set_status(Ok(status));

    let started = Instant::now();
    let hosts = discovery.refresh();
    let elapsed = started.elapsed();
    assert!(hosts.is_empty());
    assert!(elapsed >= Duration::from_millis(170), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(900), "{elapsed:?}");
    assert_eq!(slow.hits(), 1);
}

#[test]
fn discovery_ignores_hello_with_mismatched_name_and_returns_empty_without_hosts() {
    let fake = FakeTailscale::new(Ok(base_status()));
    let mismatched = RawServer::start(|_| {
        RawResponse::json(
            HelloPayload::for_host("Other", "n-other", "other.tail123.ts.net")
                .to_json()
                .unwrap(),
        )
    });
    let discovery = discovery_with_peer_servers(
        &fake,
        {
            let mut status = base_status();
            status
                .peers
                .push(peer("n-a", "peer-a", "100.64.0.2", true, "1"));
            status
        },
        &mismatched,
        &["peer-a.tail123.ts.net"],
    );
    let hosts = discovery.refresh();
    assert!(hosts.is_empty());
    assert_eq!(mismatched.hits(), 1);
}

// ---- Host announcer + mobile listener ---------------------------------------------------------

fn announcer_fixture(
    server: &RawServer,
    status: TailscaleStatus,
    clock: Arc<FixedClock>,
) -> (HostAnnouncer, FakeTailscale) {
    let fake = FakeTailscale::new(Ok(status));
    let hello = HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net");
    let announcer = HostAnnouncer::new(
        Arc::new(fake.clone()),
        hello,
        AnnouncerConfig {
            port: server.addr.port(),
            timeout: Duration::from_secs(2),
            interval_secs: 30,
            concurrency: 2,
        },
        clock,
    );
    (announcer, fake)
}

fn announcer_server() -> RawServer {
    RawServer::start(|request| {
        if request.method == "POST"
            && request.path == HELLO_PATH
            && request.content_type.starts_with("application/json")
        {
            RawResponse::json(json!({"ok": true}).to_string())
        } else {
            RawResponse::json("bad").status(400)
        }
    })
}

#[test]
fn host_announcer_targets_only_online_member_peers_and_throttles_cycles() {
    let server = announcer_server();
    let mut status = base_status();
    // Two eligible member peers (same loopback target port in this fixture).
    status
        .peers
        .push(peer("n-a", "peer-a", "127.0.0.1", true, "1"));
    status
        .peers
        .push(peer("n-b", "peer-b", "127.0.0.1", true, "2"));
    // Tagged, shared-in guest and offline peers are skipped.
    let mut tagged = peer("n-tagged", "tagged", "127.0.0.1", true, "1");
    tagged.tags = vec!["tag:server".into()];
    status.peers.push(tagged);
    status
        .peers
        .push(peer("n-guest", "guest", "127.0.0.1", true, "999"));
    status
        .peers
        .push(peer("n-offline", "offline", "127.0.0.1", false, "1"));

    let clock = Arc::new(FixedClock::new(3_000));
    let (announcer, _fake) = announcer_fixture(&server, status, clock.clone());

    let report = announcer.announce(AnnounceTrigger::Startup);
    assert_eq!(report.targeted, 2);
    assert_eq!(report.delivered, 2);
    assert_eq!(report.failed, 0);
    assert_eq!(server.hits(), 2);
    let bodies = server.bodies.lock().unwrap().clone();
    for body in &bodies {
        let hello = HelloPayload::from_json(body).unwrap();
        assert_eq!(hello.app_id, APP_ID);
        assert_eq!(hello.protocol_version, HELLO_PROTOCOL_VERSION);
        assert_eq!(hello.role, ROLE_HOST);
        assert_eq!(hello.node_id, "n-host");
        assert_eq!(hello.display_name, "host1");
        assert_eq!(hello.magic_dns_name, "host1.tail123.ts.net");
    }

    // Cycle within the 30s window is throttled per peer.
    let report = announcer.announce(AnnounceTrigger::Cycle);
    assert_eq!(report.targeted, 0);
    assert_eq!(server.hits(), 2);
    clock.advance(29);
    assert_eq!(announcer.announce(AnnounceTrigger::Cycle).targeted, 0);
    assert_eq!(server.hits(), 2);

    // After the interval elapses a cycle sends once per peer again.
    clock.advance(1);
    let report = announcer.announce(AnnounceTrigger::Cycle);
    assert_eq!(report.targeted, 2);
    assert_eq!(report.delivered, 2);
    assert_eq!(server.hits(), 4);

    // Peer-state change bypasses the cycle throttle; a following cycle is
    // throttled again from that timestamp.
    clock.advance(5);
    let report = announcer.announce(AnnounceTrigger::PeerStateChange);
    assert_eq!(report.targeted, 2);
    assert_eq!(server.hits(), 6);
    clock.advance(10);
    assert_eq!(announcer.announce(AnnounceTrigger::Cycle).targeted, 0);
    assert_eq!(server.hits(), 6);
}

#[test]
fn host_announcer_prefers_a_peers_ipv4_when_ipv6_is_listed_first() {
    let server = announcer_server();
    let mut status = base_status();
    let mut target = peer("n-a", "peer-a", "127.0.0.1", true, "1");
    target.tailscale_ips = vec![
        "fd7a:115c:a1e0::bc3b:d766".to_string(),
        "127.0.0.1".to_string(),
    ];
    status.peers.push(target);
    let clock = Arc::new(FixedClock::new(3_000));
    let (announcer, _fake) = announcer_fixture(&server, status, clock);

    let report = announcer.announce(AnnounceTrigger::Startup);
    assert_eq!(report.targeted, 1);
    assert_eq!(report.delivered, 1);
    assert_eq!(report.failed, 0);
    assert_eq!(server.hits(), 1);
}

#[test]
fn host_announcer_is_best_effort_with_timeout_no_retries_and_bounded_concurrency() {
    // Timeout: server delays every response beyond the 150ms client timeout;
    // the announcer sends once (no retries) and returns promptly.
    let slow_server = RawServer::start(|_| {
        std::thread::sleep(Duration::from_millis(800));
        RawResponse::json(json!({"ok": true}).to_string())
    });
    let mut status = base_status();
    status
        .peers
        .push(peer("n-a", "peer-a", "127.0.0.1", true, "1"));
    let clock = Arc::new(FixedClock::new(3_000));
    let fake = FakeTailscale::new(Ok(status));
    let announcer = HostAnnouncer::new(
        Arc::new(fake),
        HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        AnnouncerConfig {
            port: slow_server.addr.port(),
            timeout: Duration::from_millis(150),
            interval_secs: 30,
            concurrency: 2,
        },
        clock,
    );
    let started = Instant::now();
    let report = announcer.announce(AnnounceTrigger::Startup);
    let elapsed = started.elapsed();
    assert_eq!(report.targeted, 1);
    assert_eq!(report.delivered, 0);
    assert_eq!(report.failed, 1);
    assert!(elapsed >= Duration::from_millis(120), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(700), "{elapsed:?}");
    assert_eq!(slow_server.hits(), 1);

    // Bounded concurrency: 5 peers, concurrency 2, each response takes 120ms.
    let concurrent_server = RawServer::start(|_| {
        std::thread::sleep(Duration::from_millis(150));
        RawResponse::json(json!({"ok": true}).to_string())
    });
    let mut status = base_status();
    for index in 0..5 {
        status.peers.push(peer(
            &format!("n-{index}"),
            &format!("peer-{index}"),
            "127.0.0.1",
            true,
            "1",
        ));
    }
    let clock = Arc::new(FixedClock::new(3_000));
    let fake = FakeTailscale::new(Ok(status));
    let announcer = HostAnnouncer::new(
        Arc::new(fake),
        HelloPayload::for_host("host1", "n-host", "host1.tail123.ts.net"),
        AnnouncerConfig {
            port: concurrent_server.addr.port(),
            timeout: Duration::from_secs(2),
            interval_secs: 30,
            concurrency: 2,
        },
        clock,
    );
    let report = announcer.announce(AnnounceTrigger::Startup);
    assert_eq!(report.targeted, 5);
    assert_eq!(report.delivered, 5);
    assert_eq!(concurrent_server.hits(), 5);
    assert!(
        concurrent_server.max_active.load(Ordering::SeqCst) <= 2,
        "bounded concurrency exceeded: {}",
        concurrent_server.max_active.load(Ordering::SeqCst)
    );
}

#[test]
fn host_announcer_peer_state_change_compares_status_fingerprint() {
    let server = announcer_server();
    let mut status = base_status();
    status
        .peers
        .push(peer("n-a", "peer-a", "127.0.0.1", true, "1"));
    let clock = Arc::new(FixedClock::new(4_000));
    let (announcer, fake) = announcer_fixture(&server, status.clone(), clock.clone());

    assert_eq!(announcer.announce(AnnounceTrigger::Startup).targeted, 1);
    assert_eq!(server.hits(), 1);
    // First check records the baseline without announcing.
    assert!(announcer.check_peer_state_change().is_none());
    assert_eq!(server.hits(), 1);
    // No change -> no announcement.
    status
        .peers
        .push(peer("n-offline", "offline", "127.0.0.1", false, "1"));
    fake.set_status(Ok(status.clone()));
    assert!(announcer.check_peer_state_change().is_none());
    assert_eq!(server.hits(), 1);
    // A peer comes online -> peer-state-change announcement to all eligible peers.
    status
        .peers
        .push(peer("n-b", "peer-b", "127.0.0.1", true, "2"));
    fake.set_status(Ok(status));
    let report = announcer.check_peer_state_change().expect("peer change");
    assert_eq!(report.targeted, 2);
    assert_eq!(server.hits(), 3);
    assert!(announcer.check_peer_state_change().is_none());
    assert_eq!(server.hits(), 3);
}

#[test]
fn mobile_listener_pins_node_id_and_keeps_pending_change_for_confirmation() {
    let clock = Arc::new(FixedClock::new(5_000));
    let listener = MobileListener::start(MobileListenerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        clock: clock.clone(),
        pin_store: Arc::new(MemoryHostPinStore::new()),
        offline_after_secs: DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
    })
    .unwrap();
    let addr = listener.local_addrs()[0];
    let url = format!("http://{addr}{HELLO_PATH}");

    let first = HelloPayload::for_host("Host A", "n-host-a", "host-a.tail123.ts.net");
    assert_eq!(
        http_post_json(
            &url,
            &serde_json::from_str(&first.to_json().unwrap()).unwrap()
        )
        .0,
        200
    );
    let hosts = listener.announced_hosts();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id, None);
    assert_eq!(hosts[0].display_name, "Host A");
    assert_eq!(hosts[0].last_seen, 5_000);

    // Same node id updates display and last seen.
    clock.advance(30);
    let renamed = HelloPayload::for_host("Host A2", "n-host-a", "host-a.tail123.ts.net");
    assert_eq!(
        http_post_json(
            &url,
            &serde_json::from_str(&renamed.to_json().unwrap()).unwrap()
        )
        .0,
        200
    );
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].display_name, "Host A2");
    assert_eq!(hosts[0].last_seen, 5_030);
    assert_eq!(hosts[0].pending_node_id, None);

    // A different node id for the same name is held pending, not silently pinned.
    let changed = HelloPayload::for_host("Host A", "n-host-new", "host-a.tail123.ts.net");
    assert_eq!(
        http_post_json(
            &url,
            &serde_json::from_str(&changed.to_json().unwrap()).unwrap()
        )
        .0,
        200
    );
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id.as_deref(), Some("n-host-new"));

    // Reject keeps original pin; another pending can be confirmed.
    assert!(listener.reject_node_change("host-a.tail123.ts.net"));
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id, None);
    assert!(!listener.reject_node_change("host-a.tail123.ts.net"));

    assert_eq!(
        http_post_json(
            &url,
            &serde_json::from_str(&changed.to_json().unwrap()).unwrap()
        )
        .0,
        200
    );
    assert_eq!(
        listener
            .confirm_node_change("host-a.tail123.ts.net")
            .as_deref(),
        Some("n-host-new")
    );
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-new");
    assert_eq!(hosts[0].pending_node_id, None);

    listener.shutdown();
}

#[test]
fn mobile_listener_accepts_host_announcer_tracks_online_offline_and_rate_limits() {
    let clock = Arc::new(FixedClock::new(10_000));
    let listener = MobileListener::start(MobileListenerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        clock: clock.clone(),
        pin_store: Arc::new(MemoryHostPinStore::new()),
        offline_after_secs: DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
    })
    .unwrap();
    let addr = listener.local_addrs()[0];
    let url = format!("http://{addr}{HELLO_PATH}");

    let mut status = base_status();
    let mut phone_peer = peer("n-phone", "phone", "127.0.0.1", true, "1");
    phone_peer.tailscale_ips = vec!["127.0.0.1".to_string()];
    status.peers.push(phone_peer);
    let fake = FakeTailscale::new(Ok(status));
    let host_hello = HelloPayload::for_host("Host A", "n-host-a", "host-a.tail123.ts.net");
    let announcer = HostAnnouncer::new(
        Arc::new(fake),
        host_hello.clone(),
        AnnouncerConfig {
            port: addr.port(),
            timeout: Duration::from_secs(2),
            interval_secs: 30,
            concurrency: 2,
        },
        clock.clone(),
    );

    // A real HostAnnouncer POST reaches the real mobile listener.
    let report = announcer.announce(AnnounceTrigger::Startup);
    assert_eq!(report.targeted, 1);
    assert_eq!(report.delivered, 1);
    assert_eq!(report.failed, 0);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].display_name, "Host A");
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id, None);
    assert_eq!(hosts[0].last_seen, 10_000);
    assert!(hosts[0].online);

    // Same node id refresh updates last seen and keeps Online.
    clock.advance(30);
    let report = announcer.announce(AnnounceTrigger::Cycle);
    assert_eq!(report.delivered, 1);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].last_seen, 10_030);
    assert!(hosts[0].online);

    // Missing announcement cycles marks the Host Offline while keeping it listed.
    clock.advance(DEFAULT_MOBILE_OFFLINE_AFTER_SECS + 5);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts.len(), 1);
    assert!(!hosts[0].online);
    assert_eq!(hosts[0].last_seen, 10_030);

    // A later announcement brings it back Online and updates last seen.
    let report = announcer.announce(AnnounceTrigger::Startup);
    assert_eq!(report.delivered, 1);
    let hosts = listener.announced_hosts();
    assert!(hosts[0].online);
    assert_eq!(
        hosts[0].last_seen,
        10_030 + DEFAULT_MOBILE_OFFLINE_AFTER_SECS + 5
    );

    // Repeated probes from one source are rate limited, not unbounded.
    let payload: Value = serde_json::from_str(&host_hello.to_json().unwrap()).unwrap();
    let statuses: Vec<u16> = (0..15).map(|_| http_post_json(&url, &payload).0).collect();
    assert!(statuses.contains(&200));
    assert!(statuses.contains(&429));
    assert_eq!(listener.announced_hosts().len(), 1);

    listener.shutdown();
}

#[test]
fn mobile_listener_persists_node_pins_across_restarts_and_confirm_reject() {
    let dir = tempfile::tempdir().unwrap();
    let pin_dir = dir.path().join("data");
    let pin_path = pin_dir.join("mobile-host-pins.json");
    let clock = Arc::new(FixedClock::new(20_000));

    let start = || {
        MobileListener::start(MobileListenerConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            clock: clock.clone(),
            pin_store: Arc::new(FileHostPinStore::new(&pin_path)),
            offline_after_secs: DEFAULT_MOBILE_OFFLINE_AFTER_SECS,
        })
        .unwrap()
    };
    let post = |listener: &MobileListener, payload: &HelloPayload| {
        let addr = listener.local_addrs()[0];
        http_post_json(
            &format!("http://{addr}{HELLO_PATH}"),
            &serde_json::from_str(&payload.to_json().unwrap()).unwrap(),
        )
        .0
    };

    let listener = start();
    let first = HelloPayload::for_host("Host A", "n-host-a", "host-a.tail123.ts.net");
    assert_eq!(post(&listener, &first), 200);
    assert_eq!(listener.announced_hosts()[0].pinned_node_id, "n-host-a");
    assert!(pin_path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file_mode = std::fs::metadata(&pin_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o600);
        let dir_mode = std::fs::metadata(&pin_dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
    }
    listener.shutdown();

    let listener = start();
    let changed = HelloPayload::for_host("Host A", "n-host-b", "host-a.tail123.ts.net");
    assert_eq!(post(&listener, &changed), 200);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id.as_deref(), Some("n-host-b"));
    assert!(listener.reject_node_change("host-a.tail123.ts.net"));
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-a");
    assert_eq!(hosts[0].pending_node_id, None);

    assert_eq!(post(&listener, &changed), 200);
    assert_eq!(
        listener
            .confirm_node_change("host-a.tail123.ts.net")
            .as_deref(),
        Some("n-host-b")
    );
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-b");
    assert_eq!(hosts[0].pending_node_id, None);
    listener.shutdown();

    // A new app session loads the confirmed pin from disk.
    let listener = start();
    assert_eq!(post(&listener, &changed), 200);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-b");
    assert_eq!(hosts[0].pending_node_id, None);
    let newer = HelloPayload::for_host("Host A", "n-host-c", "host-a.tail123.ts.net");
    assert_eq!(post(&listener, &newer), 200);
    let hosts = listener.announced_hosts();
    assert_eq!(hosts[0].pinned_node_id, "n-host-b");
    assert_eq!(hosts[0].pending_node_id.as_deref(), Some("n-host-c"));
    listener.shutdown();
}

#[test]
fn system_clock_and_iso_formatting_work() {
    let clock = SystemClock;
    assert!(clock.now_epoch_secs() > 1_700_000_000);
    assert_eq!(
        tailcloud_core::clock::iso_from_epoch(1_700_000_000),
        "2023-11-14T22:13:20Z"
    );
}
