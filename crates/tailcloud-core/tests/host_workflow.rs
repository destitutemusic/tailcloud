use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tailcloud_core::host::{
    attach_folder, attribute_caller, remove_folder, resolve_share_name, sanitize_share_name,
    AttachError, RemoveError, SHARE_NAME_FALLBACK,
};
use tailcloud_core::links::{quit_warning, ActiveLinks, NoActiveLinks};
#[cfg(unix)]
use tailcloud_core::store::prepare_private_data_dir;
use tailcloud_core::store::Store;
use tailcloud_core::tailscale::{
    check_readiness, evaluate_readiness, parse_drive_list, parse_status_json, parse_version,
    parse_whois_json, DriveShare, PolicyRequirement, Readiness, TailscaleAdapter,
    TailscaleAvailability, TailscaleError, TailscaleStatus, WhoisIdentity,
};

// ---- fake Tailscale adapter -------------------------------------------------------------------

#[derive(Clone)]
struct FakeTailscale {
    inner: Arc<FakeInner>,
}

struct FakeInner {
    status: Mutex<Result<TailscaleStatus, TailscaleError>>,
    shares: Mutex<Vec<DriveShare>>,
    calls: Mutex<Vec<String>>,
    whois: Mutex<BTreeMap<String, WhoisIdentity>>,
    fail_share: Mutex<bool>,
    fail_unshare: Mutex<bool>,
}

impl FakeTailscale {
    fn new(status: Result<TailscaleStatus, TailscaleError>) -> Self {
        Self {
            inner: Arc::new(FakeInner {
                status: Mutex::new(status),
                shares: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                whois: Mutex::new(BTreeMap::new()),
                fail_share: Mutex::new(false),
                fail_unshare: Mutex::new(false),
            }),
        }
    }

    fn with_shares(self, names: &[&str]) -> Self {
        *self.inner.shares.lock().unwrap() = names
            .iter()
            .map(|name| DriveShare {
                name: (*name).to_string(),
                path: PathBuf::from(format!("/tmp/{name}")),
                as_user: "alice".to_string(),
            })
            .collect();
        self
    }

    fn set_status(&self, status: Result<TailscaleStatus, TailscaleError>) {
        *self.inner.status.lock().unwrap() = status;
    }

    fn set_fail_share(&self, fail: bool) {
        *self.inner.fail_share.lock().unwrap() = fail;
    }

    fn set_fail_unshare(&self, fail: bool) {
        *self.inner.fail_unshare.lock().unwrap() = fail;
    }

    fn add_whois(&self, addr: &str, identity: WhoisIdentity) {
        self.inner
            .whois
            .lock()
            .unwrap()
            .insert(addr.to_string(), identity);
    }

    fn calls(&self) -> Vec<String> {
        self.inner.calls.lock().unwrap().clone()
    }
}

impl TailscaleAdapter for FakeTailscale {
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        self.inner.calls.lock().unwrap().push("status".to_string());
        self.inner.status.lock().unwrap().clone()
    }

    fn drive_share(&self, name: &str, path: &Path) -> Result<(), TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(format!("drive share {name} {}", path.display()));
        if *self.inner.fail_share.lock().unwrap() {
            return Err(TailscaleError::CommandFailed {
                command: "tailscale drive share".into(),
                message: "policy denied".into(),
            });
        }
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
        if *self.inner.fail_unshare.lock().unwrap() {
            return Err(TailscaleError::CommandFailed {
                command: "tailscale drive unshare".into(),
                message: "permission denied".into(),
            });
        }
        self.inner
            .shares
            .lock()
            .unwrap()
            .retain(|share| share.name != name);
        Ok(())
    }

    fn drive_list(&self) -> Result<Vec<DriveShare>, TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push("drive list".to_string());
        Ok(self.inner.shares.lock().unwrap().clone())
    }

    fn whois(&self, addr: &str) -> Result<WhoisIdentity, TailscaleError> {
        self.inner
            .calls
            .lock()
            .unwrap()
            .push(format!("whois {addr}"));
        self.inner
            .whois
            .lock()
            .unwrap()
            .get(addr)
            .cloned()
            .ok_or_else(|| TailscaleError::WhoIsNoUser(addr.to_string()))
    }
}

fn ready_status(version: &str) -> TailscaleStatus {
    let mut cap_map = BTreeMap::new();
    cap_map.insert("drive:share".to_string(), serde_json::Value::Null);
    cap_map.insert("drive:access".to_string(), serde_json::Value::Null);
    TailscaleStatus {
        version: version.to_string(),
        tailnet_name: "example.com".to_string(),
        magic_dns_suffix: Some("tail123.ts.net".to_string()),
        self_id: Some("n-self".to_string()),
        host_name: "host".to_string(),
        dns_name: "host.tail123.ts.net.".to_string(),
        tailscale_ips: vec!["100.64.0.1".to_string()],
        self_user_id: Some("1".to_string()),
        cap_map,
        peers: vec![],
        users: BTreeMap::new(),
    }
}

fn status_with_attrs(version: &str, attrs: &[&str]) -> TailscaleStatus {
    let mut cap_map = BTreeMap::new();
    for attr in attrs {
        cap_map.insert((*attr).to_string(), serde_json::Value::Null);
    }
    TailscaleStatus {
        version: version.to_string(),
        tailnet_name: "example.com".to_string(),
        magic_dns_suffix: Some("tail123.ts.net".to_string()),
        self_id: Some("n-self".to_string()),
        host_name: "host".to_string(),
        dns_name: "host.tail123.ts.net.".to_string(),
        tailscale_ips: vec!["100.64.0.1".to_string()],
        self_user_id: Some("1".to_string()),
        cap_map,
        peers: vec![],
        users: BTreeMap::new(),
    }
}

fn temp_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("app.tailcloud").join("store.sqlite3")).unwrap();
    (dir, store)
}

// ---- Tailscale output parsing -----------------------------------------------------------------

#[test]
fn parses_status_json_fields_and_null_capmap_values() {
    let json = r#"{
      "Version": "1.104.7",
      "CurrentTailnet": { "Name": "example.com", "MagicDNSSuffix": "tail123.ts.net" },
      "TailscaleIPs": ["100.64.0.9"],
      "Self": {
        "DNSName": "laptop.tail123.ts.net.",
        "TailscaleIPs": ["100.64.0.1", "fd7a::1"],
        "CapMap": { "drive:share": null, "drive:access": null, "funnel": true }
      }
    }"#;
    let status = parse_status_json(json).unwrap();
    assert_eq!(status.version, "1.104.7");
    assert_eq!(status.tailnet_name, "example.com");
    assert_eq!(status.dns_name, "laptop.tail123.ts.net.");
    assert_eq!(status.tailscale_ips, vec!["100.64.0.1", "fd7a::1"]);
    assert!(status.cap_map.contains_key("drive:share"));
    assert!(status.cap_map.contains_key("drive:access"));
}

#[test]
fn falls_back_to_top_level_tailscale_ips() {
    let json = r#"{
      "Version": "1.104.7",
      "CurrentTailnet": { "Name": "example.com" },
      "TailscaleIPs": ["100.64.0.9"],
      "Self": { "DNSName": "laptop.tail123.ts.net.", "CapMap": {} }
    }"#;
    let status = parse_status_json(json).unwrap();
    assert_eq!(status.tailscale_ips, vec!["100.64.0.9"]);
}

#[test]
fn status_without_self_is_not_running() {
    assert_eq!(
        parse_status_json(r#"{ "Version": "1.104.7", "Self": null }"#).unwrap_err(),
        TailscaleError::NotRunning
    );
    assert!(matches!(
        parse_status_json("not json"),
        Err(TailscaleError::InvalidOutput(_))
    ));
}

#[test]
fn status_with_stopped_backend_state_is_not_running() {
    let stopped = r#"{
      "Version": "1.104.7",
      "BackendState": "Stopped",
      "CurrentTailnet": { "Name": "example.com" },
      "Self": {
        "DNSName": "laptop.tail123.ts.net.",
        "TailscaleIPs": ["100.64.0.1"],
        "CapMap": { "drive:share": null, "drive:access": null }
      }
    }"#;
    assert_eq!(
        parse_status_json(stopped).unwrap_err(),
        TailscaleError::NotRunning
    );

    let running = r#"{
      "Version": "1.104.7",
      "BackendState": "Running",
      "Self": { "DNSName": "laptop.tail123.ts.net.", "CapMap": {} }
    }"#;
    assert!(parse_status_json(running).is_ok());
}

#[test]
fn parses_drive_list_table_with_spaces_in_names_and_paths() {
    // Columns mirror Go's tabwriter: column starts align with the header.
    let text = "\
name             path                          as
----             ----                          --
my folder (1)    /home/user/My Folder (1)      alice@example.com
photos           /home/user/Pictures/Photos    alice@example.com
";
    let shares = parse_drive_list(text).unwrap();
    assert_eq!(shares.len(), 2);
    assert_eq!(shares[0].name, "my folder (1)");
    assert_eq!(shares[0].path, PathBuf::from("/home/user/My Folder (1)"));
    assert_eq!(shares[0].as_user, "alice@example.com");
    assert_eq!(shares[1].name, "photos");
    assert_eq!(shares[1].path, PathBuf::from("/home/user/Pictures/Photos"));
}

#[test]
fn parses_empty_drive_list_header_and_separator() {
    let text = "name    path    as\n----    ----    --\n";
    assert!(parse_drive_list(text).unwrap().is_empty());
}

#[test]
fn rejects_drive_list_without_header() {
    assert!(matches!(
        parse_drive_list("garbage\n"),
        Err(TailscaleError::InvalidOutput(_))
    ));
}

#[test]
fn parses_whois_login_name_from_real_and_legacy_shapes() {
    // Tailscale 1.104.7 shape (observed on the reference host).
    let modern = r#"{
      "Node": { "ComputedName": "laptop", "StableID": "n123", "User": 42 },
      "UserProfile": { "ID": 42, "LoginName": "alice@example.com", "DisplayName": "Alice" },
      "CapMap": {}
    }"#;
    let identity = parse_whois_json(modern).unwrap();
    assert_eq!(identity.login_name, "alice@example.com");
    assert_eq!(identity.display_name.as_deref(), Some("Alice"));
    assert_eq!(identity.node_name.as_deref(), Some("laptop"));
    assert_eq!(identity.node_id.as_deref(), Some("n123"));

    // Older/other shapes use User.Name or User.LoginName.
    let legacy =
        r#"{ "User": { "Name": "bob@example.com", "LoginName": "bob-login@example.com" } }"#;
    let identity = parse_whois_json(legacy).unwrap();
    assert_eq!(identity.login_name, "bob-login@example.com");

    let name_only = r#"{ "User": { "Name": "carol@example.com" } }"#;
    assert_eq!(
        parse_whois_json(name_only).unwrap().login_name,
        "carol@example.com"
    );

    assert!(matches!(
        parse_whois_json(r#"{ "User": null }"#),
        Err(TailscaleError::WhoIsNoUser(_))
    ));
}

#[test]
fn parses_versions_with_suffixes() {
    assert_eq!(parse_version("1.104.7"), Some((1, 104, 7)));
    assert_eq!(parse_version("v1.64.0-tabc123"), Some((1, 64, 0)));
    assert_eq!(parse_version("1.64"), Some((1, 64, 0)));
    assert_eq!(parse_version("garbage"), None);
}

// ---- readiness gates --------------------------------------------------------------------------

#[test]
fn readiness_ready_only_when_version_and_both_attrs_are_present() {
    let ready = evaluate_readiness(&ready_status("1.64.0"));
    assert_eq!(
        ready,
        Readiness::Ready {
            version: "1.64.0".to_string()
        }
    );
    assert_eq!(
        evaluate_readiness(&ready_status("1.104.7")),
        Readiness::Ready {
            version: "1.104.7".to_string()
        }
    );
}

#[test]
fn readiness_blocks_old_tailscale() {
    let readiness = evaluate_readiness(&ready_status("1.63.9"));
    assert_eq!(
        readiness,
        Readiness::PolicyRequired(PolicyRequirement {
            version: "1.63.9".to_string(),
            version_supported: false,
            missing_attrs: vec![],
        })
    );
}

#[test]
fn readiness_blocks_each_missing_attr() {
    let missing_share = evaluate_readiness(&status_with_attrs("1.104.7", &["drive:access"]));
    assert_eq!(
        missing_share,
        Readiness::PolicyRequired(PolicyRequirement {
            version: "1.104.7".to_string(),
            version_supported: true,
            missing_attrs: vec!["drive:share".to_string()],
        })
    );

    let missing_access = evaluate_readiness(&status_with_attrs("1.104.7", &["drive:share"]));
    assert_eq!(
        missing_access,
        Readiness::PolicyRequired(PolicyRequirement {
            version: "1.104.7".to_string(),
            version_supported: true,
            missing_attrs: vec!["drive:access".to_string()],
        })
    );

    let missing_both = evaluate_readiness(&status_with_attrs("1.104.7", &[]));
    assert_eq!(
        missing_both,
        Readiness::PolicyRequired(PolicyRequirement {
            version: "1.104.7".to_string(),
            version_supported: true,
            missing_attrs: vec!["drive:share".to_string(), "drive:access".to_string()],
        })
    );
}

#[test]
fn readiness_reports_missing_and_not_running_and_recovers_on_recheck() {
    let fake = FakeTailscale::new(Err(TailscaleError::NotFound));
    assert_eq!(
        check_readiness(&fake),
        Readiness::Unavailable {
            availability: TailscaleAvailability::Missing
        }
    );

    fake.set_status(Err(TailscaleError::NotRunning));
    assert_eq!(
        check_readiness(&fake),
        Readiness::Unavailable {
            availability: TailscaleAvailability::NotRunning
        }
    );

    fake.set_status(Ok(ready_status("1.104.7")));
    assert_eq!(
        check_readiness(&fake),
        Readiness::Ready {
            version: "1.104.7".to_string()
        }
    );
}

// ---- share-name sanitiser and collisions ------------------------------------------------------

#[test]
fn sanitises_share_names_per_taildrive_rules() {
    assert_eq!(sanitize_share_name("Photos (2026)"), "photos (2026)");
    assert_eq!(sanitize_share_name("Q3 Report!!"), "q3 report__");
    assert_eq!(sanitize_share_name("  My Docs  "), "my docs");
    assert_eq!(
        sanitize_share_name("Documents/Finance"),
        "documents_finance"
    );
    assert_eq!(sanitize_share_name("Café Menu"), "caf_ menu");
    assert_eq!(sanitize_share_name("!!!"), "___");
    assert_eq!(sanitize_share_name("   "), SHARE_NAME_FALLBACK);
    assert_eq!(sanitize_share_name(""), SHARE_NAME_FALLBACK);
}

#[test]
fn resolves_collisions_deterministically() {
    let none: Vec<String> = vec![];
    assert_eq!(resolve_share_name("documents", &none), "documents");

    let one = vec!["documents".to_string()];
    assert_eq!(resolve_share_name("documents", &one), "documents (1)");

    let three = vec![
        "documents".to_string(),
        "documents (1)".to_string(),
        "documents (2)".to_string(),
    ];
    assert_eq!(resolve_share_name("documents", &three), "documents (3)");

    // Existing names from another folder don't block an unrelated base.
    let other = vec!["photos".to_string()];
    assert_eq!(resolve_share_name("my docs", &other), "my docs");
    assert_eq!(resolve_share_name("My Docs", &one), "my docs");
}

// ---- attach / unshare with the fake adapter and real store -----------------------------------

#[test]
fn attach_creates_drive_share_and_persists_shared_folder() {
    let (dir, store) = temp_store();
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(&folder_path).unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7"))).with_shares(&["documents"]);

    let folder = attach_folder(&fake, &store, &folder_path).unwrap();
    assert_eq!(folder.share_name, "documents (1)");
    assert_eq!(folder.name, "Documents");
    assert_eq!(folder.path, folder_path.to_string_lossy());

    let calls = fake.calls();
    assert_eq!(
        calls,
        vec![
            "status".to_string(),
            "drive list".to_string(),
            format!("drive share documents (1) {}", folder_path.display()),
        ]
    );

    // Visible to a fresh store open on the same file.
    drop(store);
    let db_path = dir.path().join("app.tailcloud").join("store.sqlite3");
    let reopened = Store::open(&db_path).unwrap();
    assert_eq!(reopened.shared_folders().unwrap(), vec![folder]);
}

#[test]
fn attach_resolves_collisions_against_local_shared_folders() {
    let (dir, store) = temp_store();
    let first = dir.path().join("a").join("Documents");
    let second = dir.path().join("b").join("Documents");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));

    let one = attach_folder(&fake, &store, &first).unwrap();
    let two = attach_folder(&fake, &store, &second).unwrap();
    assert_eq!(one.share_name, "documents");
    assert_eq!(two.share_name, "documents (1)");
    assert_eq!(store.shared_folders().unwrap().len(), 2);
}

#[test]
fn attach_failure_does_not_record_the_folder() {
    let (dir, store) = temp_store();
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(&folder_path).unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));
    fake.set_fail_share(true);

    let error = attach_folder(&fake, &store, &folder_path).unwrap_err();
    assert!(matches!(error, AttachError::Tailscale(_)));
    assert!(store.shared_folders().unwrap().is_empty());
    assert!(fake
        .calls()
        .iter()
        .any(|call| call.starts_with("drive share documents ")));
}

#[test]
fn attach_blocks_on_policy_or_tailscale_before_calling_drive_share() {
    let (dir, store) = temp_store();
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(&folder_path).unwrap();

    let old = FakeTailscale::new(Ok(status_with_attrs(
        "1.63.9",
        &["drive:share", "drive:access"],
    )));
    let error = attach_folder(&old, &store, &folder_path).unwrap_err();
    assert!(matches!(
        error,
        AttachError::NotReady(Readiness::PolicyRequired(ref requirement))
            if !requirement.version_supported
    ));
    assert!(old
        .calls()
        .iter()
        .all(|call| !call.starts_with("drive share")));
    assert!(store.shared_folders().unwrap().is_empty());

    let missing_access = FakeTailscale::new(Ok(status_with_attrs("1.104.7", &["drive:share"])));
    let error = attach_folder(&missing_access, &store, &folder_path).unwrap_err();
    assert!(matches!(
        error,
        AttachError::NotReady(Readiness::PolicyRequired(_))
    ));
    assert!(missing_access
        .calls()
        .iter()
        .all(|call| !call.starts_with("drive share")));

    let off = FakeTailscale::new(Err(TailscaleError::NotRunning));
    let error = attach_folder(&off, &store, &folder_path).unwrap_err();
    assert!(matches!(
        error,
        AttachError::NotReady(Readiness::Unavailable {
            availability: TailscaleAvailability::NotRunning
        })
    ));
    assert!(store.shared_folders().unwrap().is_empty());
}

#[test]
fn attach_rejects_a_path_that_is_not_a_directory() {
    let (dir, store) = temp_store();
    let file_path = dir.path().join("file.txt");
    std::fs::write(&file_path, "hello").unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));

    let error = attach_folder(&fake, &store, &file_path).unwrap_err();
    assert!(matches!(error, AttachError::NotADirectory(_)));
    assert!(fake.calls().is_empty());
}

#[test]
fn remove_unshares_then_forgets_the_folder() {
    let (dir, store) = temp_store();
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(&folder_path).unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));
    let folder = attach_folder(&fake, &store, &folder_path).unwrap();

    remove_folder(&fake, &store, &folder.share_name).unwrap();
    assert!(store.shared_folders().unwrap().is_empty());
    assert!(fake
        .calls()
        .iter()
        .any(|call| call == "drive unshare documents"));
    assert!(!fake
        .inner
        .shares
        .lock()
        .unwrap()
        .iter()
        .any(|share| share.name == "documents"));
}

#[test]
fn remove_failure_keeps_the_local_record() {
    let (dir, store) = temp_store();
    let folder_path = dir.path().join("Documents");
    std::fs::create_dir_all(&folder_path).unwrap();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));
    let folder = attach_folder(&fake, &store, &folder_path).unwrap();
    fake.set_fail_unshare(true);

    let error = remove_folder(&fake, &store, &folder.share_name).unwrap_err();
    assert!(matches!(error, RemoveError::Tailscale(_)));
    assert_eq!(store.shared_folders().unwrap(), vec![folder]);
}

#[test]
fn remove_unknown_folder_is_not_found() {
    let (_dir, store) = temp_store();
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));
    let error = remove_folder(&fake, &store, "missing").unwrap_err();
    assert!(matches!(error, RemoveError::NotFound(_)));
    assert!(fake.calls().is_empty());
}

// ---- local store ------------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn store_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("app.tailcloud").join("store.sqlite3");
    let _store = Store::open(&db_path).unwrap();
    let mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let dir_mode = std::fs::metadata(db_path.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
}

#[cfg(unix)]
#[test]
fn prepare_private_data_dir_tightens_existing_directory_and_creates_new_one() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o755)).unwrap();
    prepare_private_data_dir(&existing).unwrap();
    assert_eq!(
        std::fs::metadata(&existing).unwrap().permissions().mode() & 0o777,
        0o700
    );

    let fresh = dir.path().join("fresh");
    prepare_private_data_dir(&fresh).unwrap();
    assert_eq!(
        std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn settings_default_and_persist_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("app.tailcloud").join("store.sqlite3");
    {
        let store = Store::open(&db_path).unwrap();
        assert!(store.launch_at_login().unwrap());
        assert!(store.alerts_enabled().unwrap());
        assert!(store.auto_update_enabled().unwrap());
        assert!(!store.onboarding_completed().unwrap());

        store.set_launch_at_login(false).unwrap();
        store.set_alerts_enabled(false).unwrap();
        store.set_auto_update_enabled(false).unwrap();
        store.set_onboarding_completed(true).unwrap();
    }
    let reopened = Store::open(&db_path).unwrap();
    assert!(!reopened.launch_at_login().unwrap());
    assert!(!reopened.alerts_enabled().unwrap());
    assert!(!reopened.auto_update_enabled().unwrap());
    assert!(reopened.onboarding_completed().unwrap());
}

// ---- LoginName attribution and active-link Quit seam -----------------------------------------

#[test]
fn caller_attribution_uses_whois_login_name() {
    let fake = FakeTailscale::new(Ok(ready_status("1.104.7")));
    fake.add_whois(
        "100.64.0.7:51000",
        WhoisIdentity {
            login_name: "alice@example.com".to_string(),
            display_name: Some("Alice Example".to_string()),
            node_name: Some("alice-laptop".to_string()),
            node_id: Some("node-1".to_string()),
            node_tags: vec![],
            user_id: Some("1".to_string()),
        },
    );

    let caller = attribute_caller(&fake, "100.64.0.7:51000").unwrap();
    assert_eq!(caller.login_name, "alice@example.com");
    assert_eq!(fake.calls(), vec!["whois 100.64.0.7:51000"]);
}

struct FixtureActiveLinks(usize);
impl ActiveLinks for FixtureActiveLinks {
    fn active_link_count(&self) -> usize {
        self.0
    }
}

#[test]
fn quit_warning_uses_the_active_link_seam() {
    assert_eq!(quit_warning(&NoActiveLinks), None);

    let warning = quit_warning(&FixtureActiveLinks(2)).unwrap();
    assert_eq!(warning.count, 2);
    assert_eq!(
        warning.title,
        "Quit TailCloud while 2 Share Links are active?"
    );
    assert_eq!(
        warning.body,
        "Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud."
    );

    let single = quit_warning(&FixtureActiveLinks(1)).unwrap();
    assert_eq!(single.title, "Quit TailCloud while 1 Share Link is active?");
}
