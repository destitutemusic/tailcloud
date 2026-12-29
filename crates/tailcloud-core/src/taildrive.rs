//! Taildrive WebDAV client.
//!
//! TailCloud's own client for Tailscale Taildrive shares at
//! `http://100.100.100.100:8080/<tailnet>/<machine>/<share>/…`. `<tailnet>`
//! is `CurrentTailnet.Name` (equivalent to `NetMap.Domain` — it may look like
//! an email or a custom domain, and is never assumed to be one). Plain HTTP is
//! used inside the WireGuard tunnel: mobile builds must add the iOS ATS
//! exception and Android cleartext opt-in for `100.100.100.100` (see
//! [`CleartextConfig`]).

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::Serialize;

use crate::clock::format_display_time;

/// Quad100 (`100.100.100.100`): device-local Taildrive WebDAV address.
pub const TAILDRIVE_HOST: &str = "100.100.100.100";
pub const TAILDRIVE_PORT: u16 = 8080;
pub const DEFAULT_TAILDRIVE_BASE_URL: &str = "http://100.100.100.100:8080";
pub const DEFAULT_TAILDRIVE_TIMEOUT: Duration = Duration::from_secs(30);

const SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'@');

/// Percent-encodes one URL path segment (spaces → `%20`, `()` → `%28%29`);
/// slashes between segments are never encoded.
pub fn encode_segment(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT_ENCODE_SET).to_string()
}

/// Cleartext transport requirements for the Quad100 Taildrive endpoint.
///
/// iOS: add an ATS exception for `100.100.100.100`
/// (`NSExceptionDomains` → `NSExceptionAllowsInsecureHTTPLoads = true`).
/// Android: opt in to cleartext traffic for `100.100.100.100` in the network
/// security config. #28 plumbs these in the mobile shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleartextConfig {
    pub host: String,
    pub ios_ats_exception_required: bool,
    pub android_cleartext_opt_in_required: bool,
}

impl Default for CleartextConfig {
    fn default() -> Self {
        Self {
            host: TAILDRIVE_HOST.to_string(),
            ios_ats_exception_required: true,
            android_cleartext_opt_in_required: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaildriveConfig {
    pub base_url: String,
    pub timeout: Duration,
    pub cleartext: CleartextConfig,
}

impl Default for TaildriveConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_TAILDRIVE_BASE_URL.to_string(),
            timeout: DEFAULT_TAILDRIVE_TIMEOUT,
            cleartext: CleartextConfig::default(),
        }
    }
}

impl TaildriveConfig {
    /// Loopback/stub-server configuration with a custom base URL.
    pub fn with_base_url(base_url: impl Into<String>, timeout: Duration) -> Self {
        Self {
            base_url: base_url.into(),
            timeout,
            cleartext: CleartextConfig::default(),
        }
    }

    pub fn cleartext_config(&self) -> &CleartextConfig {
        &self.cleartext
    }
}

#[derive(Debug)]
pub enum TaildriveError {
    /// 401/403: missing/invalid permission (for example a missing
    /// `tailscale.com/cap/drive` grant).
    AccessDenied,
    /// 404: missing share or item.
    NotFound(String),
    /// Connection refused, timeout, 5xx, or transport/body I/O failure.
    Unreachable(String),
    /// Malformed WebDAV XML or an unexpected status code.
    InvalidResponse(String),
    /// A name/segment failed path safety validation.
    InvalidName(String),
    /// 409/412 conflict (for example rename destination exists).
    Conflict(String),
    Io(io::Error),
}

impl fmt::Display for TaildriveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied => write!(f, "Taildrive access denied"),
            Self::NotFound(url) => write!(f, "Taildrive item not found: {url}"),
            Self::Unreachable(message) => write!(f, "Taildrive is unreachable: {message}"),
            Self::InvalidResponse(message) => write!(f, "invalid Taildrive response: {message}"),
            Self::InvalidName(name) => write!(f, "invalid file or folder name: {name}"),
            Self::Conflict(message) => write!(f, "Taildrive conflict: {message}"),
            Self::Io(err) => write!(f, "Taildrive I/O error: {err}"),
        }
    }
}

impl std::error::Error for TaildriveError {}

impl From<io::Error> for TaildriveError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub type TaildriveResult<T> = Result<T, TaildriveError>;

/// Mobile Taildrive context discovered from the WebDAV root: the tailnet and
/// machine segments plus the Host's shares. Avoids needing LocalAPI `status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaildriveHostContext {
    pub tailnet: String,
    pub machine: String,
    pub shares: Vec<WebDavEntry>,
}

/// Extracts the MagicDNS machine segment (`host` from `host.tailnet.ts.net.`),
/// used to locate the Host's Taildrive machine folder without LocalAPI.
pub fn machine_segment_from_magic_dns_name(magic_dns_name: &str) -> String {
    magic_dns_name
        .trim()
        .trim_end_matches('.')
        .split('.')
        .next()
        .unwrap_or("")
        .to_string()
}

/// One entry parsed from a PROPFIND `multistatus` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebDavEntry {
    /// Decoded last path segment (operation-safe name).
    pub name: String,
    /// `displayname` property when present.
    pub display_name: Option<String>,
    /// Decoded full href path segments, e.g. `[tailnet, machine, share, ...]`.
    pub path_segments: Vec<String>,
    pub is_dir: bool,
    pub size: Option<u64>,
    /// Display-formatted modified time (e.g. `28 Dec, 09:14`).
    pub modified: Option<String>,
    pub modified_epoch: Option<i64>,
}

/// Path safety for user/remote item names. Rejects empty, `.`, `..`, `/`,
/// `\` and NUL.
pub fn validate_item_name(name: &str) -> TaildriveResult<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return Err(TaildriveError::InvalidName(name.to_string()));
    }
    Ok(())
}

fn validate_segments(segments: &[String]) -> TaildriveResult<()> {
    for segment in segments {
        validate_item_name(segment)?;
    }
    Ok(())
}

pub struct TaildriveClient {
    config: TaildriveConfig,
    agent: ureq::Agent,
}

impl TaildriveClient {
    pub fn new(config: TaildriveConfig) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(config.timeout))
            .http_status_as_error(false)
            .allow_non_standard_methods(true)
            .proxy(None)
            .build()
            .into();
        Self { config, agent }
    }

    pub fn config(&self) -> &TaildriveConfig {
        &self.config
    }

    pub fn cleartext_config(&self) -> &CleartextConfig {
        self.config.cleartext_config()
    }

    fn base_url(&self) -> &str {
        self.config.base_url.trim_end_matches('/')
    }

    fn url_for_segments(&self, segments: &[String], trailing_slash: bool) -> String {
        if segments.is_empty() {
            return format!("{}/", self.base_url());
        }
        let encoded: Vec<String> = segments.iter().map(|s| encode_segment(s)).collect();
        let path = encoded.join("/");
        if trailing_slash {
            format!("{}/{path}/", self.base_url())
        } else {
            format!("{}/{path}", self.base_url())
        }
    }

    fn transport_error(err: ureq::Error) -> TaildriveError {
        TaildriveError::Unreachable(err.to_string())
    }

    fn map_status(&self, url: &str, status: u16) -> TaildriveResult<()> {
        match status {
            200 | 201 | 204 => Ok(()),
            401 | 403 => Err(TaildriveError::AccessDenied),
            404 => Err(TaildriveError::NotFound(url.to_string())),
            409 | 412 => Err(TaildriveError::Conflict(format!("HTTP {status} for {url}"))),
            500..=599 => Err(TaildriveError::Unreachable(format!(
                "HTTP {status} for {url}"
            ))),
            other => Err(TaildriveError::InvalidResponse(format!(
                "unexpected HTTP {other} for {url}"
            ))),
        }
    }

    fn run<B: ureq::AsSendBody>(
        &self,
        request: http::Request<B>,
    ) -> TaildriveResult<ureq::http::Response<ureq::Body>> {
        self.agent.run(request).map_err(Self::transport_error)
    }

    fn propfind(
        &self,
        url: &str,
        requested_segments: &[String],
    ) -> TaildriveResult<Vec<WebDavEntry>> {
        let method = http::Method::from_bytes(b"PROPFIND")
            .map_err(|err| TaildriveError::InvalidResponse(err.to_string()))?;
        let request = http::Request::builder()
            .method(method)
            .uri(url)
            .header("Depth", "1")
            .header("Content-Type", "text/xml; charset=utf-8")
            .header("Content-Length", "0")
            .body(Vec::<u8>::new())
            .map_err(|err| TaildriveError::InvalidResponse(err.to_string()))?;
        let mut response = self.run(request)?;
        let status = response.status().as_u16();
        if status == 207 || status == 200 {
            // PROPFIND success.
        } else {
            return Err(self.map_status(url, status).err().unwrap_or_else(|| {
                TaildriveError::InvalidResponse(format!("PROPFIND HTTP {status}"))
            }));
        }
        let body = response
            .body_mut()
            .read_to_vec()
            .map_err(Self::transport_error)?;
        let xml = String::from_utf8(body).map_err(|err| {
            TaildriveError::InvalidResponse(format!("PROPFIND XML is not UTF-8: {err}"))
        })?;
        let mut entries = parse_propfind_response(&xml)?;
        entries.retain(|entry| {
            !entry.path_segments.is_empty() && entry.path_segments != requested_segments
        });
        sort_entries(&mut entries);
        Ok(entries)
    }

    fn send_no_body(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
    ) -> TaildriveResult<()> {
        let method = http::Method::from_bytes(method.as_bytes())
            .map_err(|err| TaildriveError::InvalidResponse(err.to_string()))?;
        let mut builder = http::Request::builder()
            .method(method)
            .uri(url)
            .header("Content-Length", "0");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = builder
            .body(Vec::<u8>::new())
            .map_err(|err| TaildriveError::InvalidResponse(err.to_string()))?;
        let response = self.run(request)?;
        self.map_status(url, response.status().as_u16())
    }

    /// PROPFIND `/` (root discovery): returns tailnet entries.
    pub fn discover_root(&self) -> TaildriveResult<Vec<WebDavEntry>> {
        let url = self.url_for_segments(&[], true);
        self.propfind(&url, &[])
    }

    /// PROPFIND `/<tailnet>/`: returns machine entries.
    pub fn list_machines(&self, tailnet: &str) -> TaildriveResult<Vec<WebDavEntry>> {
        validate_item_name(tailnet)?;
        let segments = vec![tailnet.to_string()];
        let url = self.url_for_segments(&segments, true);
        self.propfind(&url, &segments)
    }

    /// PROPFIND `/<tailnet>/<machine>/`: returns share entries.
    pub fn list_shares(&self, tailnet: &str, machine: &str) -> TaildriveResult<Vec<WebDavEntry>> {
        validate_item_name(tailnet)?;
        validate_item_name(machine)?;
        let segments = vec![tailnet.to_string(), machine.to_string()];
        let url = self.url_for_segments(&segments, true);
        self.propfind(&url, &segments)
    }

    /// Mobile Clients have no LocalAPI `status`; walk root `/` →
    /// `/<tailnet>/` → `/<machine>/` to derive the Host's tailnet, machine
    /// segment and Shared Folders. Returns `None` when no tailnet exposes the
    /// machine segment. Desktop Clients keep using LocalAPI `status`.
    pub fn discover_host_context(
        &self,
        machine: &str,
    ) -> TaildriveResult<Option<TaildriveHostContext>> {
        validate_item_name(machine)?;
        let root = self.discover_root()?;
        for tailnet_entry in root.iter().filter(|entry| entry.is_dir) {
            let tailnet = tailnet_entry.name.clone();
            let machines = self.list_machines(&tailnet)?;
            let Some(machine_entry) = find_named(&machines, machine) else {
                continue;
            };
            let machine_name = machine_entry.name.clone();
            let shares = self.list_shares(&tailnet, &machine_name)?;
            return Ok(Some(TaildriveHostContext {
                tailnet,
                machine: machine_name,
                shares,
            }));
        }
        Ok(None)
    }

    /// Walks root `/` → `/<tailnet>/` → `/<machine>/` to derive a Host's
    /// Shared Folders from Taildrive. Returns an empty list when the tailnet
    /// or machine segment is absent from the WebDAV tree.
    pub fn discover_shares(
        &self,
        tailnet: &str,
        machine: &str,
    ) -> TaildriveResult<Vec<WebDavEntry>> {
        validate_item_name(tailnet)?;
        validate_item_name(machine)?;
        let root = self.discover_root()?;
        let Some(tailnet_entry) = find_named(&root, tailnet) else {
            return Ok(Vec::new());
        };
        let tailnet_name = tailnet_entry.name.clone();
        let machines = self.list_machines(&tailnet_name)?;
        let Some(machine_entry) = find_named(&machines, machine) else {
            return Ok(Vec::new());
        };
        let machine_name = machine_entry.name.clone();
        self.list_shares(&tailnet_name, &machine_name)
    }

    /// PROPFIND Depth 1 on a folder inside a share (`path` is relative to the
    /// share root).
    pub fn list_directory(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        path: &[String],
    ) -> TaildriveResult<Vec<WebDavEntry>> {
        validate_item_name(tailnet)?;
        validate_item_name(machine)?;
        validate_item_name(share)?;
        validate_segments(path)?;
        let mut segments = vec![tailnet.to_string(), machine.to_string(), share.to_string()];
        segments.extend(path.iter().cloned());
        let url = self.url_for_segments(&segments, true);
        self.propfind(&url, &segments)
    }

    fn file_segments(
        tailnet: &str,
        machine: &str,
        share: &str,
        path: &[String],
    ) -> TaildriveResult<Vec<String>> {
        validate_item_name(tailnet)?;
        validate_item_name(machine)?;
        validate_item_name(share)?;
        validate_segments(path)?;
        let mut segments = vec![tailnet.to_string(), machine.to_string(), share.to_string()];
        segments.extend(path.iter().cloned());
        Ok(segments)
    }

    /// Streams a file from Taildrive to `dest_path` (creates parent dirs).
    pub fn download_file(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        path: &[String],
        dest_path: &Path,
    ) -> TaildriveResult<()> {
        if path.is_empty() {
            return Err(TaildriveError::InvalidName("empty file path".into()));
        }
        let segments = Self::file_segments(tailnet, machine, share, path)?;
        let url = self.url_for_segments(&segments, false);
        let response = self.agent.get(&url).call().map_err(Self::transport_error)?;
        let status = response.status().as_u16();
        self.map_status(&url, status)?;
        let (_, body) = response.into_parts();
        let mut reader = body.into_reader();
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(dest_path)?;
        io::copy(&mut reader, &mut file)
            .map_err(|err| TaildriveError::Unreachable(err.to_string()))?;
        let _ = io::Write::flush(&mut file);
        Ok(())
    }

    /// Uploads a local file (`PUT`) into a folder within a share, keeping its
    /// basename.
    pub fn upload_file(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        parent: &[String],
        local_path: &Path,
    ) -> TaildriveResult<String> {
        validate_segments(parent)?;
        let file_name = local_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| TaildriveError::InvalidName(local_path.display().to_string()))?;
        validate_item_name(file_name)?;
        let mut relative = parent.to_vec();
        relative.push(file_name.to_string());
        let segments = Self::file_segments(tailnet, machine, share, &relative)?;
        let url = self.url_for_segments(&segments, false);
        let file = File::open(local_path)?;
        let length = file.metadata()?.len();
        let method = http::Method::PUT;
        let request = http::Request::builder()
            .method(method)
            .uri(&url)
            .header("Content-Length", length.to_string())
            .body(file)
            .map_err(|err| TaildriveError::InvalidResponse(err.to_string()))?;
        let response = self.run(request)?;
        self.map_status(&url, response.status().as_u16())?;
        Ok(file_name.to_string())
    }

    /// `MKCOL`: creates a folder inside a folder within a share.
    pub fn create_folder(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        parent: &[String],
        name: &str,
    ) -> TaildriveResult<()> {
        validate_item_name(name)?;
        validate_segments(parent)?;
        let mut relative = parent.to_vec();
        relative.push(name.to_string());
        let segments = Self::file_segments(tailnet, machine, share, &relative)?;
        let url = self.url_for_segments(&segments, false);
        self.send_no_body("MKCOL", &url, &[])
    }

    /// `MOVE` with `Destination` and `Overwrite: F` (rename inside the same
    /// folder; no move/copy UI).
    pub fn rename_item(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        parent: &[String],
        old_name: &str,
        new_name: &str,
    ) -> TaildriveResult<()> {
        validate_item_name(old_name)?;
        validate_item_name(new_name)?;
        validate_segments(parent)?;
        let mut old_relative = parent.to_vec();
        old_relative.push(old_name.to_string());
        let mut new_relative = parent.to_vec();
        new_relative.push(new_name.to_string());
        let source_segments = Self::file_segments(tailnet, machine, share, &old_relative)?;
        let dest_segments = Self::file_segments(tailnet, machine, share, &new_relative)?;
        let source_url = self.url_for_segments(&source_segments, false);
        let dest_url = self.url_for_segments(&dest_segments, false);
        self.send_no_body(
            "MOVE",
            &source_url,
            &[("Destination", dest_url.as_str()), ("Overwrite", "F")],
        )
    }

    /// `DELETE` a file or folder (folder delete is recursive on the server).
    pub fn delete_item(
        &self,
        tailnet: &str,
        machine: &str,
        share: &str,
        parent: &[String],
        name: &str,
    ) -> TaildriveResult<()> {
        validate_item_name(name)?;
        validate_segments(parent)?;
        let mut relative = parent.to_vec();
        relative.push(name.to_string());
        let segments = Self::file_segments(tailnet, machine, share, &relative)?;
        let url = self.url_for_segments(&segments, false);
        self.send_no_body("DELETE", &url, &[])
    }
}

fn find_named<'a>(entries: &'a [WebDavEntry], name: &str) -> Option<&'a WebDavEntry> {
    entries.iter().find(|entry| entry.name == name).or_else(|| {
        entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    })
}

fn sort_entries(entries: &mut [WebDavEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn decode_href_segments(href: &str) -> TaildriveResult<Vec<String>> {
    let path = if let Some(scheme) = href.find("://") {
        let rest = &href[scheme + 3..];
        match rest.find('/') {
            Some(slash) => &rest[slash..],
            None => "/",
        }
    } else {
        href
    };
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let mut segments = Vec::new();
    for raw in path.split('/') {
        if raw.is_empty() {
            continue;
        }
        let decoded = percent_encoding::percent_decode_str(raw)
            .decode_utf8()
            .map_err(|err| {
                TaildriveError::InvalidResponse(format!("invalid href encoding: {err}"))
            })?;
        segments.push(decoded.into_owned());
    }
    Ok(segments)
}

/// Parses a WebDAV `multistatus` response into entries. Handles relative and
/// absolute `href`s, encoded segments, and the trailing-slash self entry.
pub fn parse_propfind_response(xml: &str) -> TaildriveResult<Vec<WebDavEntry>> {
    let document = roxmltree::Document::parse(xml)
        .map_err(|err| TaildriveError::InvalidResponse(format!("invalid PROPFIND XML: {err}")))?;
    let mut entries = Vec::new();
    for response in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "response")
    {
        let href = response
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "href")
            .and_then(|node| node.text())
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| {
                TaildriveError::InvalidResponse("PROPFIND response has no href".into())
            })?;
        let path_segments = decode_href_segments(href)?;

        let mut is_dir = false;
        let mut size: Option<u64> = None;
        let mut modified_epoch: Option<i64> = None;
        let mut display_name: Option<String> = None;

        let propstats: Vec<_> = response
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "propstat")
            .collect();
        let containers: Vec<_> = if propstats.is_empty() {
            vec![response]
        } else {
            propstats
        };
        for container in containers {
            if container.tag_name().name() == "propstat" {
                let ok = container
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "status")
                    .and_then(|node| node.text())
                    .map(|text| text.contains(" 200 "))
                    .unwrap_or(true);
                if !ok {
                    continue;
                }
            }
            let Some(prop) = container
                .children()
                .find(|node| node.is_element() && node.tag_name().name() == "prop")
            else {
                continue;
            };
            for child in prop.children().filter(|node| node.is_element()) {
                match child.tag_name().name() {
                    "resourcetype" => {
                        if child
                            .descendants()
                            .any(|node| node.is_element() && node.tag_name().name() == "collection")
                        {
                            is_dir = true;
                        }
                    }
                    "displayname" => {
                        if let Some(text) =
                            child.text().map(str::trim).filter(|text| !text.is_empty())
                        {
                            display_name = Some(text.to_string());
                        }
                    }
                    "getcontentlength" => {
                        if let Some(length) = child.text().and_then(|text| text.trim().parse().ok())
                        {
                            size = Some(length);
                        }
                    }
                    "getlastmodified" => {
                        if let Some(text) = child.text() {
                            if let Ok(system_time) = httpdate::parse_http_date(text.trim()) {
                                modified_epoch = system_time
                                    .duration_since(UNIX_EPOCH)
                                    .ok()
                                    .map(|duration| duration.as_secs() as i64);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let name = path_segments
            .last()
            .cloned()
            .or_else(|| display_name.clone())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let modified = modified_epoch.map(format_display_time);
        entries.push(WebDavEntry {
            name,
            display_name,
            path_segments,
            is_dir,
            size: if is_dir { None } else { size },
            modified,
            modified_epoch,
        });
    }
    Ok(entries)
}
