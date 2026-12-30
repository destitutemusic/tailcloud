//! Desktop auto-update: manifest validation, strict SemVer guard, signature
//! verification and the background check/download/restart state.
//!
//! The Tauri updater plugin performs the network check and signature check;
//! this module adds the explicit no-downgrade decision and manifest checks we
//! rely on, and exposes a small state machine for the Settings UI and restart
//! prompt. Auto-update is on by default and never blocks startup or use.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};
use time::format_description::well_known::Rfc3339;

use tailcloud_core::store::Store;

const UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Static updater manifests may only point at this repository's GitHub
/// Releases download URLs. The asset signature still has to verify against
/// the embedded updater public key.
pub const RELEASES_DOWNLOAD_PREFIX: &str =
    "https://github.com/destitutemusic/tailcloud/releases/download/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateArtifact {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub platforms: BTreeMap<String, UpdateArtifact>,
}

/// Strict SemVer update guard: only a manifest version strictly greater than
/// the running version is offered. Lower, equal, build-metadata-only and
/// malformed versions are ignored (no silent downgrade).
pub fn allows_update(current: &str, offered: &str) -> bool {
    let parse = |value: &str| Version::parse(value.trim().trim_start_matches('v')).ok();
    match (parse(current), parse(offered)) {
        (Some(current), Some(offered)) => {
            offered.cmp_precedence(&current) == std::cmp::Ordering::Greater
        }
        _ => false,
    }
}

pub fn versions_equal(a: &str, b: &str) -> bool {
    let parse = |value: &str| Version::parse(value.trim().trim_start_matches('v')).ok();
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a.cmp_precedence(&b) == std::cmp::Ordering::Equal,
        _ => a == b,
    }
}

fn decode_base64_text(value: &str, what: &str) -> Result<String, String> {
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(value)
        .map_err(|_| format!("invalid base64 in {what}"))?;
    String::from_utf8(decoded).map_err(|_| format!("{what} is not UTF-8"))
}

fn decode_public_key(pubkey: &str) -> Result<PublicKey, String> {
    let text = decode_base64_text(pubkey, "updater public key")?;
    PublicKey::decode(&text).map_err(|err| format!("invalid updater public key: {err}"))
}

fn decode_signature(signature: &str) -> Result<Signature, String> {
    let text = decode_base64_text(signature, "update signature")?;
    Signature::decode(&text).map_err(|err| format!("invalid update signature: {err}"))
}

fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

/// Verifies a downloaded update artifact against the embedded updater public
/// key and, when `require_signed_version` is set, requires the signature's
/// trusted comment to bind the announced version.
pub fn verify_update_signature(
    artifact: &[u8],
    signature: &str,
    pubkey: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), String> {
    let public_key = decode_public_key(pubkey)?;
    let signature = decode_signature(signature)?;
    public_key
        .verify(artifact, &signature, true)
        .map_err(|err| format!("update signature verification failed: {err}"))?;

    match signed_version(signature.trusted_comment()) {
        Some(signed) => {
            if !versions_equal(signed, announced_version) {
                return Err(format!(
                    "update was signed for version {signed}, not {announced_version}"
                ));
            }
            Ok(())
        }
        None if require_signed_version => {
            Err("update signature does not include a signed version".into())
        }
        None => Ok(()),
    }
}

/// Parses and structurally validates a static Tauri updater manifest
/// (`latest.json`). Every platform entry must carry an HTTPS URL under this
/// repository's GitHub Releases download path and a decodable signature.
pub fn parse_update_manifest(json: &str) -> Result<UpdateManifest, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|err| format!("invalid update manifest JSON: {err}"))?;
    parse_update_manifest_value(&value)
}

pub fn parse_update_manifest_value(value: &serde_json::Value) -> Result<UpdateManifest, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "update manifest is not a JSON object".to_string())?;
    let version = object
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .ok_or_else(|| "update manifest has no version".to_string())?;
    Version::parse(version.trim_start_matches('v'))
        .map_err(|_| format!("update manifest version {version} is not SemVer"))?;
    let notes = object
        .get("notes")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let pub_date = object
        .get("pub_date")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let platforms_value = object
        .get("platforms")
        .and_then(serde_json::Value::as_object)
        .filter(|platforms| !platforms.is_empty())
        .ok_or_else(|| "update manifest has no platforms".to_string())?;

    let mut platforms = BTreeMap::new();
    for (target, raw_entry) in platforms_value {
        let entry = raw_entry
            .as_object()
            .ok_or_else(|| format!("update manifest platform {target} is not an object"))?;
        let url = entry
            .get("url")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|url| url.starts_with(RELEASES_DOWNLOAD_PREFIX))
            .ok_or_else(|| {
                format!(
                    "update manifest platform {target} URL must be a GitHub Releases download URL"
                )
            })?
            .to_string();
        let signature = entry
            .get("signature")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|signature| !signature.is_empty())
            .ok_or_else(|| format!("update manifest platform {target} has no signature"))?
            .to_string();
        decode_signature(&signature)
            .map_err(|err| format!("update manifest platform {target}: {err}"))?;
        platforms.insert(target.clone(), UpdateArtifact { url, signature });
    }

    Ok(UpdateManifest {
        version: version.to_string(),
        notes,
        pub_date,
        platforms,
    })
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusDto {
    pub state: String,
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl UpdateStatusDto {
    fn new(state: &str, current_version: &str) -> Self {
        Self {
            state: state.to_string(),
            current_version: current_version.to_string(),
            version: None,
            notes: None,
            date: None,
            message: None,
        }
    }

    fn error(current_version: &str, message: impl Into<String>) -> Self {
        Self {
            state: "error".to_string(),
            current_version: current_version.to_string(),
            version: None,
            notes: None,
            date: None,
            message: Some(message.into()),
        }
    }
}

#[derive(Clone)]
struct PendingUpdate {
    update: Update,
    bytes: Arc<Vec<u8>>,
}

pub struct UpdateRuntime {
    current_version: String,
    status: Mutex<UpdateStatusDto>,
    pending: Mutex<Option<PendingUpdate>>,
    checking: AtomicBool,
    downloading: AtomicBool,
}

impl UpdateRuntime {
    pub fn new(current_version: impl Into<String>) -> Self {
        let current_version = current_version.into();
        Self {
            status: Mutex::new(UpdateStatusDto::new("idle", &current_version)),
            current_version,
            pending: Mutex::new(None),
            checking: AtomicBool::new(false),
            downloading: AtomicBool::new(false),
        }
    }

    pub fn status(&self) -> UpdateStatusDto {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_else(|_| UpdateStatusDto::new("error", &self.current_version))
    }

    fn set_status(&self, status: UpdateStatusDto) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = status;
        }
    }

    pub fn clear(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = None;
        }
        let current = self.current_version.clone();
        self.set_status(UpdateStatusDto::new("idle", &current));
    }

    fn pending_ready(&self) -> bool {
        self.pending
            .lock()
            .map(|pending| pending.is_some())
            .unwrap_or(false)
    }

    fn busy(&self) -> bool {
        self.checking.load(Ordering::SeqCst) || self.downloading.load(Ordering::SeqCst)
    }
}

fn format_update_date(date: Option<time::OffsetDateTime>) -> Option<String> {
    date.map(|date| date.format(&Rfc3339).unwrap_or_else(|_| date.to_string()))
}

fn auto_update_enabled(store: &Arc<Mutex<Store>>) -> bool {
    store
        .lock()
        .ok()
        .and_then(|store| store.auto_update_enabled().ok())
        .unwrap_or(true)
}

fn configured_updater_pubkey(app: &AppHandle) -> Result<String, String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|pubkey| !pubkey.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Updater public key is not configured.".to_string())
}

async fn fetch_update(app: &AppHandle, runtime: &UpdateRuntime) -> Result<Option<Update>, String> {
    let _ = configured_updater_pubkey(app)?;
    let current = runtime.current_version.clone();
    let updater = app
        .updater_builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .version_comparator(|current, release| {
            allows_update(&current.to_string(), &release.version.to_string())
        })
        .build()
        .map_err(|err| format!("Couldn't start the update check: {err}"))?;
    let update = updater
        .check()
        .await
        .map_err(|err| format!("Couldn't check for updates: {err}"))?;
    let Some(update) = update else {
        return Ok(None);
    };
    if !allows_update(&current, &update.version) {
        return Ok(None);
    }
    let manifest_json = serde_json::to_string(&update.raw_json)
        .map_err(|err| format!("Couldn't encode the update manifest: {err}"))?;
    let manifest = parse_update_manifest(&manifest_json)?;
    if !versions_equal(&manifest.version, &update.version) {
        return Err("Update manifest version did not match the offered release.".into());
    }
    if !manifest.platforms.values().any(|entry| {
        entry.url == update.download_url.as_str() && entry.signature == update.signature
    }) {
        return Err("Update manifest did not contain the offered artifact.".into());
    }
    Ok(Some(update))
}

/// Checks for an update, downloads and verifies it, then leaves it for the
/// user to install with an explicit restart. Automatic checks are skipped
/// when the setting is off; manual checks always run. All failures become a
/// non-blocking `error` status and never panic or block the app.
pub async fn check_for_update(
    app: AppHandle,
    store: Arc<Mutex<Store>>,
    runtime: Arc<UpdateRuntime>,
    manual: bool,
) -> UpdateStatusDto {
    if runtime.checking.swap(true, Ordering::SeqCst) {
        return runtime.status();
    }
    if !manual && !auto_update_enabled(&store) {
        runtime.checking.store(false, Ordering::SeqCst);
        return runtime.status();
    }

    let current = runtime.current_version.clone();
    runtime.set_status(UpdateStatusDto::new("checking", &current));
    let fetched = fetch_update(&app, &runtime).await;

    let update = match fetched {
        Ok(Some(update)) => update,
        Ok(None) => {
            runtime.checking.store(false, Ordering::SeqCst);
            let status = UpdateStatusDto::new("up_to_date", &current);
            runtime.set_status(status.clone());
            return status;
        }
        Err(message) => {
            runtime.checking.store(false, Ordering::SeqCst);
            let status = UpdateStatusDto::error(&current, message);
            runtime.set_status(status.clone());
            return status;
        }
    };

    if !manual && !auto_update_enabled(&store) {
        runtime.checking.store(false, Ordering::SeqCst);
        runtime.clear();
        return runtime.status();
    }

    let version = update.version.clone();
    let notes = update.body.clone();
    let date = format_update_date(update.date);
    runtime.set_status(UpdateStatusDto {
        state: "downloading".into(),
        current_version: current.clone(),
        version: Some(version.clone()),
        notes: notes.clone(),
        date: date.clone(),
        message: None,
    });
    runtime.downloading.store(true, Ordering::SeqCst);
    let downloaded = update.download(|_chunk, _total| {}, || {}).await;
    runtime.downloading.store(false, Ordering::SeqCst);
    runtime.checking.store(false, Ordering::SeqCst);

    match downloaded {
        Ok(bytes) => {
            if bytes.is_empty() {
                let status = UpdateStatusDto::error(&current, "The downloaded update was empty.");
                runtime.set_status(status.clone());
                return status;
            }
            if let Err(message) = configured_updater_pubkey(&app).and_then(|pubkey| {
                verify_update_signature(&bytes, &update.signature, &pubkey, &version, true)
            }) {
                let status = UpdateStatusDto::error(&current, message);
                runtime.set_status(status.clone());
                return status;
            }
            if !manual && !auto_update_enabled(&store) {
                runtime.clear();
                return runtime.status();
            }
            if let Ok(mut pending) = runtime.pending.lock() {
                *pending = Some(PendingUpdate {
                    update,
                    bytes: Arc::new(bytes),
                });
            }
            let status = UpdateStatusDto {
                state: "ready_to_restart".into(),
                current_version: current,
                version: Some(version),
                notes,
                date,
                message: None,
            };
            runtime.set_status(status.clone());
            status
        }
        Err(err) => {
            let status =
                UpdateStatusDto::error(&current, format!("Couldn't download the update: {err}"));
            runtime.set_status(status.clone());
            status
        }
    }
}

/// Installs the previously downloaded and verified update, then restarts.
/// On error the pending update is kept so the Restart prompt can retry.
pub async fn install_update(app: AppHandle, runtime: Arc<UpdateRuntime>) -> Result<(), String> {
    let pending = runtime
        .pending
        .lock()
        .ok()
        .and_then(|pending| pending.clone());
    let Some(pending) = pending else {
        return Err("No downloaded update is ready to install.".into());
    };
    let update = pending.update.clone();
    let bytes = pending.bytes.clone();
    let result = tauri::async_runtime::spawn_blocking(move || update.install(bytes.as_slice()))
        .await
        .map_err(|err| format!("Couldn't install the update: {err}"))?;
    match result {
        Ok(()) => {
            if let Ok(mut pending) = runtime.pending.lock() {
                *pending = None;
            }
            app.restart()
        }
        Err(err) => Err(format!("Couldn't install the update: {err}")),
    }
}

/// Starts the automatic startup check and a background six-hour recheck.
/// Setting `TAILCLOUD_DISABLE_UPDATE_CHECK` (smoke/CI) skips automatic checks.
pub fn start_auto_checks(app: AppHandle, store: Arc<Mutex<Store>>, runtime: Arc<UpdateRuntime>) {
    if std::env::var_os("TAILCLOUD_DISABLE_UPDATE_CHECK").is_some() {
        return;
    }
    std::thread::spawn(move || loop {
        if auto_update_enabled(&store) && !runtime.busy() && !runtime.pending_ready() {
            let app = app.clone();
            let runtime = runtime.clone();
            let store = store.clone();
            tauri::async_runtime::block_on(check_for_update(app, store, runtime, false));
        }
        std::thread::sleep(UPDATE_CHECK_INTERVAL);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDBBMDIzMkQzN0ZENzZEMEIKUldRTGJkZC8weklDQ3UvdCtKT1VNUXR3cjRtcGl2RWluaExNd3VyYkdobFdQWWNkbzYrdjI4TUEK";
    const TEST_PAYLOAD: &[u8] = b"tailcloud-test-update-artifact";
    const TEST_SIGNATURE_V1_2_3: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRTGJkZC8weklDQ21tR3hCVzJyQmhrdzU0SjN1VjdId01GYUIwSk1BK2lRVE1JV1dWa2dTRzNaTERuTmJYdHJFTit3RGlKSHpYUXpKQkhrdGhxUWd1Mk5SRXZYQzBieGdzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTk0NzU4CWZpbGU6cGF5bG9hZAl2ZXJzaW9uOjEuMi4zCnJMRzJ6K2Z3WGI3bWVpeGxZK20yMmdqeGFhWWZlYUpDa3RiaHdFS1dHV2h0czcvR1FTQWR6VnRBREZYSVBVSTJWYzkrbHYydFpyRG9DSnlXUVdUY0JRPT0K";
    const TEST_SIGNATURE_UNVERSIONED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRTGJkZC8weklDQ2lKOXJnM1NETnNURzF1a000YmRKbHBUZmw5ZlBBZWg0aTE4SnpUZXVTSWZtM2pUa1FVQTRhTkc5TUZqOWVxSi9sRXB6Smt4dDBiWlk4bnIzcEF5NGc4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTk0NzYyCWZpbGU6cGF5bG9hZC11bnZlcnNpb25lZApKME94c09WRElaRU1kbEhSTVdseC84T0xMbGI5azF5dkE2VkJSZWsreVc1Qmh3ZFdSUktqSFlybERUNjVWNEFkTXRXUE5HdHZoN2huMUZ4TUpkOU9EQT09Cg==";

    fn other_test_public_key() -> String {
        let engine = base64::engine::general_purpose::STANDARD;
        let text = String::from_utf8(engine.decode(TEST_PUBLIC_KEY).unwrap()).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut raw = engine.decode(&lines[1]).unwrap();
        raw[10] ^= 0xff;
        lines[1] = engine.encode(raw);
        engine.encode(format!("{}\n", lines.join("\n")))
    }

    #[test]
    fn semver_guard_only_accepts_strictly_newer_versions() {
        assert!(allows_update("0.1.0", "0.1.1"));
        assert!(allows_update("0.1.0", "0.2.0"));
        assert!(allows_update("0.1.0", "1.0.0"));
        assert!(allows_update("1.0.0-rc.1", "1.0.0-rc.2"));
        assert!(allows_update("1.0.0-rc.1", "1.0.0"));
        assert!(allows_update("v1.0.0", "v1.0.1"));

        assert!(!allows_update("1.0.0", "1.0.0"));
        assert!(!allows_update("1.0.0", "0.9.9"));
        assert!(!allows_update("2.0.0", "1.9.9"));
        assert!(!allows_update("1.0.0-rc.2", "1.0.0-rc.1"));
        assert!(!allows_update("1.0.0", "1.0.0-rc.1"));
        assert!(!allows_update("1.0.0", "1.0.0+build.5"));
        assert!(!allows_update("not-semver", "1.0.0"));
        assert!(!allows_update("1.0.0", "not-semver"));
    }

    #[test]
    fn manifest_validation_requires_release_urls_platforms_and_signatures() {
        let url = format!("{RELEASES_DOWNLOAD_PREFIX}v1.2.3/TailCloud_1.2.3_x64-setup.exe");
        let manifest = serde_json::json!({
            "version": "v1.2.3",
            "notes": "Test release",
            "pub_date": "2026-12-30T00:00:00Z",
            "platforms": {
                "windows-x86_64": { "url": url, "signature": TEST_SIGNATURE_V1_2_3 }
            }
        });
        let parsed = parse_update_manifest_value(&manifest).unwrap();
        assert_eq!(parsed.version, "v1.2.3");
        assert_eq!(parsed.platforms.len(), 1);
        assert_eq!(
            parsed.platforms["windows-x86_64"].url,
            format!("{RELEASES_DOWNLOAD_PREFIX}v1.2.3/TailCloud_1.2.3_x64-setup.exe")
        );

        let mut missing_version = manifest.clone();
        missing_version.as_object_mut().unwrap().remove("version");
        assert!(parse_update_manifest_value(&missing_version).is_err());

        let mut bad_version = manifest.clone();
        bad_version["version"] = serde_json::json!("not-semver");
        assert!(parse_update_manifest_value(&bad_version).is_err());

        let mut no_platforms = manifest.clone();
        no_platforms["platforms"] = serde_json::json!({});
        assert!(parse_update_manifest_value(&no_platforms).is_err());

        let mut http_url = manifest.clone();
        http_url["platforms"]["windows-x86_64"]["url"] =
            serde_json::json!("http://example.com/update.exe");
        assert!(parse_update_manifest_value(&http_url).is_err());

        let mut wrong_repo = manifest.clone();
        wrong_repo["platforms"]["windows-x86_64"]["url"] =
            serde_json::json!("https://github.com/attacker/other/releases/download/v1/x.exe");
        assert!(parse_update_manifest_value(&wrong_repo).is_err());

        let mut empty_signature = manifest.clone();
        empty_signature["platforms"]["windows-x86_64"]["signature"] = serde_json::json!("");
        assert!(parse_update_manifest_value(&empty_signature).is_err());

        let mut bad_signature = manifest.clone();
        bad_signature["platforms"]["windows-x86_64"]["signature"] =
            serde_json::json!("not-base64-or-minisign");
        assert!(parse_update_manifest_value(&bad_signature).is_err());
    }

    #[test]
    fn test_keypair_signature_verification_accepts_signed_artifact_and_rejects_tampering() {
        verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_V1_2_3,
            TEST_PUBLIC_KEY,
            "1.2.3",
            true,
        )
        .unwrap();
        verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_V1_2_3,
            TEST_PUBLIC_KEY,
            "v1.2.3",
            true,
        )
        .unwrap();

        assert!(verify_update_signature(
            b"tampered",
            TEST_SIGNATURE_V1_2_3,
            TEST_PUBLIC_KEY,
            "1.2.3",
            true
        )
        .is_err());
        assert!(verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_V1_2_3,
            TEST_PUBLIC_KEY,
            "1.2.4",
            true
        )
        .is_err());
        let wrong_key = other_test_public_key();
        assert!(verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_V1_2_3,
            &wrong_key,
            "1.2.3",
            true
        )
        .is_err());
        assert!(verify_update_signature(
            TEST_PAYLOAD,
            "not-a-signature",
            TEST_PUBLIC_KEY,
            "1.2.3",
            true
        )
        .is_err());
    }

    #[test]
    fn signed_version_is_required_when_configured() {
        assert!(verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_UNVERSIONED,
            TEST_PUBLIC_KEY,
            "1.2.3",
            true
        )
        .is_err());
        verify_update_signature(
            TEST_PAYLOAD,
            TEST_SIGNATURE_UNVERSIONED,
            TEST_PUBLIC_KEY,
            "1.2.3",
            false,
        )
        .unwrap();
    }

    #[test]
    fn runtime_starts_idle_and_error_state_does_not_require_success() {
        let runtime = UpdateRuntime::new("0.1.0");
        assert_eq!(runtime.status().state, "idle");
        assert_eq!(runtime.status().current_version, "0.1.0");
        runtime.set_status(UpdateStatusDto::error("0.1.0", "offline"));
        assert_eq!(runtime.status().state, "error");
        assert_eq!(runtime.status().message.as_deref(), Some("offline"));
        runtime.clear();
        assert_eq!(runtime.status().state, "idle");
    }
}
