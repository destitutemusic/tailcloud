use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use percent_encoding::percent_decode_str;
use tailcloud_core::clock::format_display_time;
use tailcloud_core::host::{list_local_folder, shared_folder_availability};
use tailcloud_core::store::{SharedFolder, Store};
use tailcloud_core::taildrive::{
    encode_segment, machine_segment_from_magic_dns_name, parse_propfind_response,
    validate_item_name, CleartextConfig, TaildriveClient, TaildriveConfig, TaildriveError,
    DEFAULT_TAILDRIVE_BASE_URL, DEFAULT_TAILDRIVE_TIMEOUT, TAILDRIVE_HOST,
};
use tailcloud_core::tailscale::{DriveShare, TailscaleAdapter, TailscaleError, TailscaleStatus};

// ---- stub WebDAV server -----------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Node {
    Dir { modified: i64 },
    File { bytes: Vec<u8>, modified: i64 },
}

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    raw_path: String,
    depth: Option<String>,
    destination: Option<String>,
    overwrite: Option<String>,
    content_length: Option<String>,
    body: Vec<u8>,
}

struct StubState {
    nodes: BTreeMap<String, Node>,
    requests: Vec<RecordedRequest>,
    auth_status: Option<u16>,
    force_status: Option<u16>,
    absolute_hrefs: bool,
    delay: Duration,
    malformed_xml: bool,
}

const FILE_MODIFIED: i64 = 1_700_000_000; // 2023-11-14 22:13:20 UTC

fn initial_state() -> StubState {
    let mut nodes = BTreeMap::new();
    let dir = |modified| Node::Dir { modified };
    let file = |bytes: &[u8]| Node::File {
        bytes: bytes.to_vec(),
        modified: FILE_MODIFIED,
    };
    for path in [
        "",
        "example.com",
        "example.com/host-box",
        "example.com/host-box/documents",
        "example.com/host-box/documents/Inbox",
        "example.com/host-box/my folder (1)",
    ] {
        nodes.insert(path.to_string(), dir(FILE_MODIFIED));
    }
    nodes.insert(
        "example.com/host-box/documents/notes.md".into(),
        file(b"# Notes\n"),
    );
    nodes.insert(
        "example.com/host-box/documents/Q3 report.pdf".into(),
        file(b"PDFDATA"),
    );
    nodes.insert(
        "example.com/host-box/my folder (1)/Inside.txt".into(),
        file(b"inside"),
    );
    StubState {
        nodes,
        requests: Vec::new(),
        auth_status: None,
        force_status: None,
        absolute_hrefs: false,
        delay: Duration::ZERO,
        malformed_xml: false,
    }
}

struct StubWebDav {
    addr: SocketAddr,
    state: Arc<Mutex<StubState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StubWebDav {
    fn start(state: StubState) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(state));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_state = state.clone();
        let thread_stop = stop.clone();
        let thread = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Accepted sockets inherit nonblocking mode on
                        // Windows; use blocking reads/writes like Unix.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let state = thread_state.clone();
                        std::thread::spawn(move || handle_connection(stream, state));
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
            state,
            stop,
            thread: Some(thread),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn client(&self) -> TaildriveClient {
        TaildriveClient::new(TaildriveConfig::with_base_url(
            self.base_url(),
            Duration::from_secs(3),
        ))
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.state.lock().unwrap().requests.clone()
    }

    fn with_state<T>(&self, f: impl FnOnce(&mut StubState) -> T) -> T {
        f(&mut self.state.lock().unwrap())
    }
}

impl Drop for StubWebDav {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct ParsedRequest {
    method: String,
    raw_path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<ParsedRequest> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut buffer = Vec::new();
    let mut temp = [0u8; 4096];
    let header_end = loop {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&temp[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > 256 * 1024 {
            return None;
        }
    };
    let header_text = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_path = parts.next()?.to_string();
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        let read = stream.read(&mut temp).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&temp[..read]);
    }
    let body_end = buffer.len().min(body_start + content_length);
    Some(ParsedRequest {
        method,
        raw_path,
        headers,
        body: buffer[body_start..body_end].to_vec(),
    })
}

fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<StubState>>) {
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let decoded_path = decode_url_path(&request.raw_path);
    let (status, body, content_type) = {
        let mut guard = state.lock().unwrap();
        let delay = guard.delay;
        guard.requests.push(RecordedRequest {
            method: request.method.clone(),
            raw_path: request.raw_path.clone(),
            depth: request.headers.get("depth").cloned(),
            destination: request.headers.get("destination").cloned(),
            overwrite: request.headers.get("overwrite").cloned(),
            content_length: request.headers.get("content-length").cloned(),
            body: request.body.clone(),
        });
        let response = if delay > Duration::ZERO {
            drop(guard);
            std::thread::sleep(delay);
            let mut guard = state.lock().unwrap();
            dispatch(&mut guard, &request, &decoded_path)
        } else {
            dispatch(&mut guard, &request, &decoded_path)
        };
        response
    };
    if let Some(status) = status {
        let reason = match status {
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            207 => "Multi-Status",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            409 => "Conflict",
            412 => "Precondition Failed",
            500 => "Internal Server Error",
            503 => "Service Unavailable",
            _ => "Status",
        };
        let head = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
    }
}

/// Returns (status, body, content_type). None means the connection was
/// intentionally left without a response (timeout tests).
fn dispatch(
    state: &mut StubState,
    request: &ParsedRequest,
    decoded_path: &str,
) -> (Option<u16>, Vec<u8>, String) {
    if let Some(status) = state.force_status {
        return (Some(status), Vec::new(), "text/plain".into());
    }
    if let Some(status) = state.auth_status {
        return (Some(status), b"denied".to_vec(), "text/plain".into());
    }
    let key = normalize_key(decoded_path);
    match request.method.as_str() {
        "PROPFIND" => {
            let Some(node) = state.nodes.get(&key).cloned() else {
                return (Some(404), Vec::new(), "text/plain".into());
            };
            if state.malformed_xml {
                return (Some(207), b"<not-xml".to_vec(), "application/xml".into());
            }
            let body = render_multistatus(state, &key, &node);
            (
                Some(207),
                body.into_bytes(),
                "application/xml; charset=utf-8".into(),
            )
        }
        "GET" => match state.nodes.get(&key) {
            Some(Node::File { bytes, .. }) => {
                (Some(200), bytes.clone(), "application/octet-stream".into())
            }
            Some(Node::Dir { .. }) => (Some(405), Vec::new(), "text/plain".into()),
            None => (Some(404), Vec::new(), "text/plain".into()),
        },
        "PUT" => {
            let Some(parent_key) = parent_key(&key) else {
                return (Some(409), Vec::new(), "text/plain".into());
            };
            match state.nodes.get(&parent_key) {
                Some(Node::Dir { .. }) => {}
                _ => return (Some(409), Vec::new(), "text/plain".into()),
            }
            state.nodes.insert(
                key,
                Node::File {
                    bytes: request.body.clone(),
                    modified: FILE_MODIFIED,
                },
            );
            (Some(201), Vec::new(), "text/plain".into())
        }
        "MKCOL" => {
            if state.nodes.contains_key(&key) {
                return (Some(405), Vec::new(), "text/plain".into());
            }
            let Some(parent_key) = parent_key(&key) else {
                return (Some(405), Vec::new(), "text/plain".into());
            };
            match state.nodes.get(&parent_key) {
                Some(Node::Dir { .. }) => {
                    state.nodes.insert(
                        key,
                        Node::Dir {
                            modified: FILE_MODIFIED,
                        },
                    );
                    (Some(201), Vec::new(), "text/plain".into())
                }
                _ => (Some(409), Vec::new(), "text/plain".into()),
            }
        }
        "MOVE" => {
            let Some(destination) = request.headers.get("destination") else {
                return (Some(400), Vec::new(), "text/plain".into());
            };
            let dest_path = destination_path(destination);
            let dest_key = normalize_key(&dest_path);
            if request
                .headers
                .get("overwrite")
                .is_some_and(|value| value.eq_ignore_ascii_case("F"))
                && state.nodes.contains_key(&dest_key)
            {
                return (Some(412), Vec::new(), "text/plain".into());
            }
            let Some(source_node) = state.nodes.get(&key).cloned() else {
                return (Some(404), Vec::new(), "text/plain".into());
            };
            let Some(dest_parent) = parent_key(&dest_key) else {
                return (Some(409), Vec::new(), "text/plain".into());
            };
            match state.nodes.get(&dest_parent) {
                Some(Node::Dir { .. }) => {}
                _ => return (Some(409), Vec::new(), "text/plain".into()),
            }
            let moved: Vec<(String, Node)> = state
                .nodes
                .iter()
                .filter(|(node_key, _)| {
                    *node_key == &key || node_key.starts_with(&format!("{key}/"))
                })
                .map(|(node_key, node)| (node_key.clone(), node.clone()))
                .collect();
            for (node_key, _) in &moved {
                state.nodes.remove(node_key);
            }
            for (node_key, node) in moved {
                let suffix = &node_key[key.len()..];
                state.nodes.insert(format!("{dest_key}{suffix}"), node);
            }
            let _ = source_node;
            (Some(201), Vec::new(), "text/plain".into())
        }
        "DELETE" => {
            if !state.nodes.contains_key(&key) {
                return (Some(404), Vec::new(), "text/plain".into());
            }
            state.nodes.retain(|node_key, _| {
                node_key != &key && !node_key.starts_with(&format!("{key}/"))
            });
            (Some(204), Vec::new(), "text/plain".into())
        }
        _ => (Some(405), Vec::new(), "text/plain".into()),
    }
}

fn parent_key(key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    match key.rsplit_once('/') {
        Some((parent, _)) => Some(parent.to_string()),
        None => Some(String::new()),
    }
}

fn decode_url_path(raw_path: &str) -> String {
    let path = raw_path.split(['?', '#']).next().unwrap_or(raw_path);
    let mut decoded = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        decoded.push(percent_decode_str(segment).decode_utf8_lossy().into_owned());
    }
    decoded.join("/")
}

fn destination_path(destination: &str) -> String {
    let path = if let Some(scheme) = destination.find("://") {
        let rest = &destination[scheme + 3..];
        match rest.find('/') {
            Some(slash) => &rest[slash..],
            None => "/",
        }
    } else {
        destination
    };
    decode_url_path(path)
}

fn normalize_key(decoded_path: &str) -> String {
    decoded_path
        .trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_path(key: &str, is_dir: bool) -> String {
    if key.is_empty() {
        return "/".to_string();
    }
    let encoded: Vec<String> = key.split('/').map(encode_segment).collect();
    let mut path = format!("/{}", encoded.join("/"));
    if is_dir {
        path.push('/');
    }
    path
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_multistatus(state: &StubState, key: &str, node: &Node) -> String {
    let mut keys = vec![key.to_string()];
    if matches!(node, Node::Dir { .. }) {
        let prefix = if key.is_empty() {
            String::new()
        } else {
            format!("{key}/")
        };
        let mut children: Vec<String> = state
            .nodes
            .keys()
            .filter(|candidate| {
                if candidate.as_str() == key {
                    return false;
                }
                if prefix.is_empty() {
                    !candidate.contains('/')
                } else {
                    candidate.starts_with(&prefix) && !candidate[prefix.len()..].contains('/')
                }
            })
            .cloned()
            .collect();
        children.sort();
        keys.extend(children);
    }
    let mut xml =
        String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><D:multistatus xmlns:D=\"DAV:\">");
    for entry_key in keys {
        let Some(entry_node) = state.nodes.get(&entry_key) else {
            continue;
        };
        let is_dir = matches!(entry_node, Node::Dir { .. });
        let modified = match entry_node {
            Node::Dir { modified } | Node::File { modified, .. } => *modified,
        };
        let display = entry_key.rsplit('/').next().unwrap_or("").to_string();
        let mut href = encode_path(&entry_key, is_dir);
        if state.absolute_hrefs {
            href = format!("http://{}{}", state_addr_placeholder(), href);
        }
        let mut props = format!("<D:displayname>{}</D:displayname>", xml_escape(&display));
        if is_dir {
            props.push_str("<D:resourcetype><D:collection/></D:resourcetype>");
        } else {
            props.push_str("<D:resourcetype/>");
            let length = match entry_node {
                Node::File { bytes, .. } => bytes.len(),
                Node::Dir { .. } => 0,
            };
            props.push_str(&format!(
                "<D:getcontentlength>{length}</D:getcontentlength>"
            ));
        }
        let http_date =
            httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(modified.max(0) as u64));
        props.push_str(&format!(
            "<D:getlastmodified>{http_date}</D:getlastmodified>"
        ));
        xml.push_str(&format!(
            "<D:response><D:href>{}</D:href><D:propstat><D:prop>{}</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
            href, props
        ));
    }
    xml.push_str("</D:multistatus>");
    xml
}

fn state_addr_placeholder() -> &'static str {
    "127.0.0.1:1"
}

// ---- fake Taildrive drive-list adapter --------------------------------------------------------

struct FakeDrive {
    shares: Mutex<Result<Vec<DriveShare>, TailscaleError>>,
}

impl FakeDrive {
    fn with_shares(names: &[&str]) -> Self {
        Self {
            shares: Mutex::new(Ok(names
                .iter()
                .map(|name| DriveShare {
                    name: (*name).to_string(),
                    path: PathBuf::from(format!("/remote/{name}")),
                    as_user: "alice".into(),
                })
                .collect())),
        }
    }

    fn failing() -> Self {
        Self {
            shares: Mutex::new(Err(TailscaleError::NotRunning)),
        }
    }
}

impl TailscaleAdapter for FakeDrive {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        Err(TailscaleError::NotRunning)
    }
    fn drive_share(&self, _name: &str, _path: &Path) -> Result<(), TailscaleError> {
        Err(TailscaleError::NotRunning)
    }
    fn drive_unshare(&self, _name: &str) -> Result<(), TailscaleError> {
        Err(TailscaleError::NotRunning)
    }
    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError> {
        self.shares.lock().unwrap().clone()
    }
    fn whois(
        &self,
        _addr: &str,
    ) -> Result<tailcloud_core::tailscale::WhoisIdentity, TailscaleError> {
        Err(TailscaleError::WhoIsNoUser("fake".into()))
    }
}

// ---- tests ------------------------------------------------------------------------------------

#[test]
fn uri_building_encoding_tailnet_name_and_cleartext_config() {
    let config = TaildriveConfig::default();
    assert_eq!(config.base_url, DEFAULT_TAILDRIVE_BASE_URL);
    assert_eq!(config.base_url, "http://100.100.100.100:8080");
    assert_eq!(config.timeout, DEFAULT_TAILDRIVE_TIMEOUT);
    assert_eq!(
        config.cleartext_config(),
        &CleartextConfig {
            host: TAILDRIVE_HOST.into(),
            ios_ats_exception_required: true,
            android_cleartext_opt_in_required: true,
        }
    );

    let custom = TaildriveConfig::with_base_url("http://127.0.0.1:9999", Duration::from_millis(75));
    let client = TaildriveClient::new(custom);
    assert_eq!(client.config().base_url, "http://127.0.0.1:9999");
    assert_eq!(client.cleartext_config().host, "100.100.100.100");

    // Segment encoding: spaces/parentheses encoded, slashes between segments not.
    assert_eq!(encode_segment("my folder (1)"), "my%20folder%20%281%29");
    assert_eq!(encode_segment("Q3 report.pdf"), "Q3%20report.pdf");

    let stub = StubWebDav::start(initial_state());
    let client = stub.client();
    let shares = client.discover_shares("example.com", "host-box").unwrap();
    assert_eq!(
        shares
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["documents", "my folder (1)"]
    );
    let requests = stub.requests();
    assert_eq!(
        requests
            .iter()
            .map(|r| (r.method.as_str(), r.raw_path.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("PROPFIND", "/"),
            ("PROPFIND", "/example.com/"),
            ("PROPFIND", "/example.com/host-box/"),
        ]
    );
    assert!(requests.iter().all(|r| r.depth.as_deref() == Some("1")));
    // Tailnet path is CurrentTailnet.Name (example.com), not a login email.
    assert!(requests.iter().all(|r| !r.raw_path.contains('@')));

    client
        .list_directory("example.com", "host-box", "my folder (1)", &[])
        .unwrap();
    assert_eq!(
        stub.requests().last().unwrap().raw_path,
        "/example.com/host-box/my%20folder%20%281%29/"
    );
    let _ = client.list_directory(
        "example.com",
        "host-box",
        "my folder (1)",
        &["sub dir (x)".to_string()],
    );
    assert_eq!(
        stub.requests().last().unwrap().raw_path,
        "/example.com/host-box/my%20folder%20%281%29/sub%20dir%20%28x%29/"
    );
}

#[test]
fn propfind_parser_handles_relative_absolute_encoded_hrefs_and_self() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/example.com/host-box/documents/</D:href>
    <D:propstat>
      <D:prop>
        <D:displayname>documents</D:displayname>
        <D:resourcetype><D:collection/></D:resourcetype>
        <D:getlastmodified>Tue, 14 Nov 2023 22:13:20 GMT</D:getlastmodified>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/example.com/host-box/documents/Q3%20report.pdf</D:href>
    <D:propstat>
      <D:prop>
        <D:displayname>Q3 report.pdf</D:displayname>
        <D:resourcetype/>
        <D:getcontentlength>7</D:getcontentlength>
        <D:getlastmodified>Tue, 14 Nov 2023 22:13:20 GMT</D:getlastmodified>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>http://100.100.100.100:8080/example.com/host-box/documents/Inbox/</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype><D:collection/></D:resourcetype>
        <D:getlastmodified>Tue, 14 Nov 2023 22:13:20 GMT</D:getlastmodified>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/example.com/host-box/documents/notes%20%282%29.md</D:href>
    <D:propstat>
      <D:prop><D:resourcetype/></D:prop>
      <D:status>HTTP/1.1 404 Not Found</D:status>
    </D:propstat>
    <D:propstat>
      <D:prop>
        <D:displayname>notes (2).md</D:displayname>
        <D:resourcetype/>
        <D:getcontentlength>12</D:getcontentlength>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#;
    let entries = parse_propfind_response(xml).unwrap();
    assert_eq!(entries.len(), 4);
    let self_entry = &entries[0];
    assert_eq!(self_entry.name, "documents");
    assert!(self_entry.is_dir);
    assert_eq!(
        self_entry.path_segments,
        vec!["example.com", "host-box", "documents"]
    );
    assert_eq!(self_entry.display_name.as_deref(), Some("documents"));
    assert_eq!(self_entry.size, None);
    assert_eq!(self_entry.modified.as_deref(), Some("14 Nov, 22:13"));
    assert_eq!(self_entry.modified_epoch, Some(FILE_MODIFIED));

    let file = &entries[1];
    assert_eq!(file.name, "Q3 report.pdf");
    assert!(!file.is_dir);
    assert_eq!(file.size, Some(7));
    assert_eq!(file.modified.as_deref(), Some("14 Nov, 22:13"));

    let absolute = &entries[2];
    assert_eq!(absolute.name, "Inbox");
    assert!(absolute.is_dir);
    assert_eq!(
        absolute.path_segments,
        vec!["example.com", "host-box", "documents", "Inbox"]
    );

    let fallback = &entries[3];
    assert_eq!(fallback.name, "notes (2).md");
    assert_eq!(fallback.size, Some(12));
    assert_eq!(fallback.display_name.as_deref(), Some("notes (2).md"));

    assert!(matches!(
        parse_propfind_response("not xml"),
        Err(TaildriveError::InvalidResponse(_))
    ));
}

#[test]
fn webdav_operations_roundtrip_against_stub_server() {
    let stub = StubWebDav::start(initial_state());
    let client = stub.client();
    let dir = tempfile::tempdir().unwrap();

    // Folder listing: folders first, then case-insensitive names, with sizes and modified times.
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.is_dir))
            .collect::<Vec<_>>(),
        vec![
            ("Inbox", true),
            ("notes.md", false),
            ("Q3 report.pdf", false)
        ]
    );
    assert_eq!(entries[0].size, None);
    assert_eq!(entries[1].size, Some(8));
    assert_eq!(entries[1].modified.as_deref(), Some("14 Nov, 22:13"));
    assert_eq!(entries[2].size, Some(7));

    // Download (GET) with encoded filename.
    let downloaded = dir.path().join("out.pdf");
    client
        .download_file(
            "example.com",
            "host-box",
            "documents",
            &["Q3 report.pdf".to_string()],
            &downloaded,
        )
        .unwrap();
    assert_eq!(std::fs::read(&downloaded).unwrap(), b"PDFDATA");
    let get_request = stub.requests().last().unwrap().clone();
    assert_eq!(get_request.method, "GET");
    assert_eq!(
        get_request.raw_path,
        "/example.com/host-box/documents/Q3%20report.pdf"
    );

    // Upload (PUT) into a subfolder, sending exact bytes.
    let local_upload = dir.path().join("new report.txt");
    std::fs::write(&local_upload, b"hello upload").unwrap();
    let uploaded_name = client
        .upload_file(
            "example.com",
            "host-box",
            "documents",
            &["Inbox".to_string()],
            &local_upload,
        )
        .unwrap();
    assert_eq!(uploaded_name, "new report.txt");
    let put_request = stub.requests().last().unwrap().clone();
    assert_eq!(put_request.method, "PUT");
    assert_eq!(
        put_request.raw_path,
        "/example.com/host-box/documents/Inbox/new%20report.txt"
    );
    assert_eq!(put_request.body, b"hello upload");
    assert_eq!(put_request.content_length.as_deref(), Some("12"));
    let inbox_entries = client
        .list_directory(
            "example.com",
            "host-box",
            "documents",
            &["Inbox".to_string()],
        )
        .unwrap();
    assert_eq!(inbox_entries.len(), 1);
    assert_eq!(inbox_entries[0].name, "new report.txt");
    assert_eq!(inbox_entries[0].size, Some(12));

    // New folder (MKCOL).
    client
        .create_folder("example.com", "host-box", "documents", &[], "New Folder")
        .unwrap();
    let mkcol_request = stub.requests().last().unwrap().clone();
    assert_eq!(mkcol_request.method, "MKCOL");
    assert_eq!(
        mkcol_request.raw_path,
        "/example.com/host-box/documents/New%20Folder"
    );
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    assert!(entries
        .iter()
        .any(|entry| entry.name == "New Folder" && entry.is_dir));

    // Rename (MOVE with Destination + Overwrite: F).
    client
        .rename_item(
            "example.com",
            "host-box",
            "documents",
            &[],
            "notes.md",
            "renamed notes.md",
        )
        .unwrap();
    let move_request = stub.requests().last().unwrap().clone();
    assert_eq!(move_request.method, "MOVE");
    assert_eq!(
        move_request.raw_path,
        "/example.com/host-box/documents/notes.md"
    );
    assert_eq!(
        move_request.destination.as_deref(),
        Some(
            format!(
                "{}/example.com/host-box/documents/renamed%20notes.md",
                stub.base_url()
            )
            .as_str()
        )
    );
    assert_eq!(move_request.overwrite.as_deref(), Some("F"));
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    assert!(entries.iter().any(|entry| entry.name == "renamed notes.md"));
    assert!(!entries.iter().any(|entry| entry.name == "notes.md"));

    // Rename onto an existing item is a conflict (Overwrite: F -> 412).
    let conflict = client.rename_item(
        "example.com",
        "host-box",
        "documents",
        &[],
        "renamed notes.md",
        "Q3 report.pdf",
    );
    assert!(matches!(conflict, Err(TaildriveError::Conflict(_))));

    // Delete a file (DELETE).
    client
        .delete_item(
            "example.com",
            "host-box",
            "documents",
            &[],
            "renamed notes.md",
        )
        .unwrap();
    let delete_request = stub.requests().last().unwrap().clone();
    assert_eq!(delete_request.method, "DELETE");
    assert_eq!(
        delete_request.raw_path,
        "/example.com/host-box/documents/renamed%20notes.md"
    );
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    assert!(!entries.iter().any(|entry| entry.name == "renamed notes.md"));

    // Delete a folder recursively.
    client
        .delete_item("example.com", "host-box", "documents", &[], "Inbox")
        .unwrap();
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    assert!(!entries.iter().any(|entry| entry.name == "Inbox"));
}

#[test]
fn error_mapping_auth_not_found_unreachable_timeout_and_invalid_names() {
    // 401 and 403 -> AccessDenied.
    for status in [401, 403] {
        let stub = StubWebDav::start(initial_state());
        stub.with_state(|state| state.auth_status = Some(status));
        let client = stub.client();
        assert!(matches!(
            client.discover_shares("example.com", "host-box"),
            Err(TaildriveError::AccessDenied)
        ));
    }

    // 404 -> NotFound.
    let stub = StubWebDav::start(initial_state());
    let client = stub.client();
    assert!(matches!(
        client.list_directory("example.com", "host-box", "missing share", &[]),
        Err(TaildriveError::NotFound(_))
    ));
    assert!(matches!(
        client.download_file(
            "example.com",
            "host-box",
            "documents",
            &["nope.txt".to_string()],
            &tempfile::tempdir().unwrap().path().join("x"),
        ),
        Err(TaildriveError::NotFound(_))
    ));

    // 5xx -> Unreachable.
    stub.with_state(|state| state.force_status = Some(503));
    assert!(matches!(
        client.discover_shares("example.com", "host-box"),
        Err(TaildriveError::Unreachable(_))
    ));

    // Malformed XML -> InvalidResponse.
    let malformed = StubWebDav::start({
        let mut state = initial_state();
        state.malformed_xml = true;
        state
    });
    assert!(matches!(
        malformed
            .client()
            .discover_shares("example.com", "host-box"),
        Err(TaildriveError::InvalidResponse(_))
    ));

    // Connection refused -> Unreachable.
    let closed_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_addr = closed_listener.local_addr().unwrap();
    drop(closed_listener);
    let refused = TaildriveClient::new(TaildriveConfig::with_base_url(
        format!("http://{closed_addr}"),
        Duration::from_millis(500),
    ));
    assert!(matches!(
        refused.discover_root(),
        Err(TaildriveError::Unreachable(_))
    ));

    // Timeout -> Unreachable, bounded by the configured timeout, one attempt.
    let slow_stub = StubWebDav::start({
        let mut state = initial_state();
        state.delay = Duration::from_millis(600);
        state
    });
    let slow_client = TaildriveClient::new(TaildriveConfig::with_base_url(
        slow_stub.base_url(),
        Duration::from_millis(120),
    ));
    let started = Instant::now();
    assert!(matches!(
        slow_client.discover_root(),
        Err(TaildriveError::Unreachable(_))
    ));
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_millis(90), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(500), "{elapsed:?}");
    assert_eq!(slow_stub.requests().len(), 1);

    // Path safety: no HTTP request for invalid names.
    let before = stub.requests().len();
    for bad in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
        assert!(validate_item_name(bad).is_err(), "{bad:?}");
    }
    assert!(validate_item_name("Q3 report.pdf").is_ok());
    assert!(matches!(
        client.create_folder("example.com", "host-box", "documents", &[], "../escape"),
        Err(TaildriveError::InvalidName(_))
    ));
    assert!(matches!(
        client.delete_item(
            "example.com",
            "host-box",
            "documents",
            &["a/b".into()],
            "notes.md"
        ),
        Err(TaildriveError::InvalidName(_))
    ));
    assert!(matches!(
        client.rename_item(
            "example.com",
            "host-box",
            "documents",
            &[],
            "notes.md",
            ".."
        ),
        Err(TaildriveError::InvalidName(_))
    ));
    assert!(matches!(
        client.list_directory("example.com", "host-box", "documents", &[".".into()]),
        Err(TaildriveError::InvalidName(_))
    ));
    assert_eq!(stub.requests().len(), before);
}

#[test]
fn discover_shares_walks_root_and_missing_segments_return_empty() {
    let stub = StubWebDav::start(initial_state());
    let client = stub.client();

    let shares = client.discover_shares("example.com", "host-box").unwrap();
    assert_eq!(
        shares
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["documents", "my folder (1)"]
    );

    // Missing tailnet or machine => empty list (this Host has no Shared Folders).
    assert!(client
        .discover_shares("example.com", "other-box")
        .unwrap()
        .is_empty());
    assert!(client
        .discover_shares("other.ts.net", "host-box")
        .unwrap()
        .is_empty());

    // Missing share item -> NotFound.
    assert!(matches!(
        client.list_directory("example.com", "host-box", "archive", &[]),
        Err(TaildriveError::NotFound(_))
    ));

    // Client-derived <share> segment is the sharedFolderId stored on the Host.
    let store_dir = tempfile::tempdir().unwrap();
    let store = Store::open(&store_dir.path().join("store.sqlite3")).unwrap();
    let folder_id = shares
        .iter()
        .find(|entry| entry.name == "my folder (1)")
        .unwrap()
        .name
        .clone();
    store
        .insert_shared_folder(&SharedFolder {
            share_name: folder_id.clone(),
            name: "My Folder".into(),
            path: "/tmp/My Folder".into(),
        })
        .unwrap();
    let stored = store.shared_folders().unwrap();
    assert_eq!(stored[0].share_name, folder_id);
    assert_eq!(
        store
            .link_request_policy(&folder_id)
            .unwrap()
            .shared_folder_id,
        folder_id
    );
}

#[test]
fn absolute_href_stub_entries_parse_and_self_is_excluded() {
    let stub = StubWebDav::start({
        let mut state = initial_state();
        state.absolute_hrefs = true;
        state
    });
    let client = stub.client();
    let entries = client
        .list_directory("example.com", "host-box", "documents", &[])
        .unwrap();
    // Self entry (documents) is excluded; children remain.
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Inbox", "notes.md", "Q3 report.pdf"]
    );
}

#[test]
fn host_local_listing_and_missing_share_detection() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("SubDir")).unwrap();
    std::fs::write(dir.path().join("b.txt"), b"abc").unwrap();
    std::fs::write(dir.path().join("A.md"), b"hello").unwrap();

    let entries = list_local_folder(dir.path()).unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.is_dir))
            .collect::<Vec<_>>(),
        vec![("SubDir", true), ("A.md", false), ("b.txt", false)]
    );
    assert_eq!(entries[0].size, None);
    assert_eq!(entries[1].size, Some(5));
    assert_eq!(entries[2].size, Some(3));
    assert!(entries[1].modified.is_some());
    assert!(entries[1].modified_epoch.is_some());
    assert_eq!(
        entries[1].modified,
        entries[1].modified_epoch.map(format_display_time)
    );

    // Empty folder listing.
    let empty_dir = tempfile::tempdir().unwrap();
    assert!(list_local_folder(empty_dir.path()).unwrap().is_empty());

    // Missing local path -> I/O error.
    assert!(list_local_folder(&dir.path().join("missing")).is_err());

    // Missing Taildrive share detection never removes local records.
    let folders = vec![
        SharedFolder {
            share_name: "documents".into(),
            name: "Documents".into(),
            path: dir.path().to_string_lossy().into_owned(),
        },
        SharedFolder {
            share_name: "archive".into(),
            name: "Archive".into(),
            path: dir.path().to_string_lossy().into_owned(),
        },
    ];
    let fake = FakeDrive::with_shares(&["documents"]);
    let availability = shared_folder_availability(&fake, &folders);
    assert_eq!(availability.get("documents"), Some(&true));
    assert_eq!(availability.get("archive"), Some(&false));
    assert_eq!(folders.len(), 2); // local records untouched

    // If drive list fails (Tailscale unavailable), do not falsely mark missing.
    let failing = FakeDrive::failing();
    let availability = shared_folder_availability(&failing, &folders);
    assert!(availability.values().all(|available| *available));
}

#[test]
fn mobile_taildrive_context_discovers_from_root_and_supports_all_file_operations() {
    let stub = StubWebDav::start(initial_state());
    let client = stub.client();
    let dir = tempfile::tempdir().unwrap();

    assert_eq!(
        machine_segment_from_magic_dns_name("host-box.tail123.ts.net."),
        "host-box"
    );
    assert_eq!(machine_segment_from_magic_dns_name(""), "");

    // No LocalAPI status: root PROPFIND walk finds the non-email tailnet,
    // matching machine and its shares.
    let context = client
        .discover_host_context("host-box")
        .unwrap()
        .expect("Taildrive host context");
    assert_eq!(context.tailnet, "example.com");
    assert_eq!(context.machine, "host-box");
    assert_eq!(
        context
            .shares
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["documents", "my folder (1)"]
    );
    let requests = stub.requests();
    assert!(requests
        .iter()
        .any(|request| { request.method == "PROPFIND" && request.raw_path == "/" }));
    assert!(requests
        .iter()
        .any(|request| { request.method == "PROPFIND" && request.raw_path == "/example.com/" }));
    assert!(requests.iter().any(|request| {
        request.method == "PROPFIND" && request.raw_path == "/example.com/host-box/"
    }));
    assert!(client
        .discover_host_context("missing-box")
        .unwrap()
        .is_none());

    let tailnet = context.tailnet.as_str();
    let machine = context.machine.as_str();

    // Browse.
    let entries = client
        .list_directory(tailnet, machine, "documents", &[])
        .unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Inbox", "notes.md", "Q3 report.pdf"]
    );

    // Download/open path.
    let downloaded = dir.path().join("Q3 report.pdf");
    client
        .download_file(
            tailnet,
            machine,
            "documents",
            &["Q3 report.pdf".to_string()],
            &downloaded,
        )
        .unwrap();
    assert_eq!(std::fs::read(&downloaded).unwrap(), b"PDFDATA");

    // Upload, new folder, rename, delete.
    let local_upload = dir.path().join("mobile upload.txt");
    std::fs::write(&local_upload, b"from phone").unwrap();
    let uploaded_name = client
        .upload_file(
            tailnet,
            machine,
            "documents",
            &["Inbox".to_string()],
            &local_upload,
        )
        .unwrap();
    assert_eq!(uploaded_name, "mobile upload.txt");
    assert_eq!(
        stub.requests().last().unwrap().raw_path,
        "/example.com/host-box/documents/Inbox/mobile%20upload.txt"
    );

    client
        .create_folder(tailnet, machine, "documents", &[], "Phone Folder")
        .unwrap();
    assert_eq!(stub.requests().last().unwrap().method, "MKCOL");
    client
        .rename_item(
            tailnet,
            machine,
            "documents",
            &[],
            "Phone Folder",
            "Renamed Folder",
        )
        .unwrap();
    assert_eq!(stub.requests().last().unwrap().method, "MOVE");
    client
        .delete_item(tailnet, machine, "documents", &[], "Renamed Folder")
        .unwrap();
    assert_eq!(stub.requests().last().unwrap().method, "DELETE");
    let after = client
        .list_directory(tailnet, machine, "documents", &[])
        .unwrap();
    assert!(after
        .iter()
        .all(|entry| entry.name != "Phone Folder" && entry.name != "Renamed Folder"));
}
