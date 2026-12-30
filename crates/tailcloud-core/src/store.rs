//! Local SQLite store for the Host.
//!
//! Lives in the app data directory under the `app.tailcloud` identifier with
//! owner-only permissions. Holds Shared Folders and settings, and is the
//! base the later Share Link tables extend.

use std::fmt;
use std::fs;
use std::path::Path;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

pub const SETTING_LAUNCH_AT_LOGIN: &str = "launch_at_login";
pub const SETTING_ALERTS_ENABLED: &str = "alerts_enabled";
pub const SETTING_AUTO_UPDATE: &str = "auto_update_enabled";
pub const SETTING_ONBOARDING_COMPLETED: &str = "onboarding_completed";

/// A folder shared with the Tailnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFolder {
    /// Collision-resolved Taildrive share name; also the `sharedFolderId`.
    pub share_name: String,
    /// Folder name shown in the UI.
    pub name: String,
    /// Local path on this computer.
    pub path: String,
}

pub const KIND_DOWNLOAD: &str = "download";
pub const KIND_DROP: &str = "drop";
pub const TARGET_KIND_FILE: &str = "file";
pub const TARGET_KIND_FOLDER: &str = "folder";

/// A public Share Link. `kind` is Download or Drop (fixed at creation); a
/// Download link's `target` is a relative path within the Shared Folder and
/// `target_kind` is file or folder. `password_hash` is reserved for #24.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLink {
    pub id: String,
    pub token: String,
    pub kind: String,
    pub shared_folder_id: String,
    pub target: String,
    pub target_kind: String,
    pub label: Option<String>,
    pub expiry_days: Option<u32>,
    pub password_hash: Option<String>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub revoked: bool,
    pub revoked_at: Option<i64>,
    /// Tailscale `LoginName` of the Client whose Link Request created this
    /// link; `None` for Host-created links.
    pub requested_by: Option<String>,
}

/// One persisted entry in a Share Link's activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkEvent {
    pub id: i64,
    pub link_id: String,
    pub timestamp: i64,
    pub event: String,
    pub name: Option<String>,
    pub size_bytes: Option<u64>,
    pub completed: Option<bool>,
    pub recipient_ip: Option<String>,
    pub login_name: Option<String>,
}

/// Placeholder stored for legacy Link Request rows that recorded only
/// `password_set` without a hash. Verification always fails until the Host
/// Owner sets or removes a password, so migrated links never lose protection.
pub const LEGACY_PASSWORD_SENTINEL: &str = "!legacy-password-required";

/// A live password-session cookie value, stored only as a hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSession {
    pub link_id: String,
    pub expires_at: i64,
}

/// Per-Shared-Folder policy for Client Link Requests. Requests are off by
/// default; when enabled the defaults are Download only, max expiry 7 days,
/// password not required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRequestPolicy {
    pub shared_folder_id: String,
    pub requests_enabled: bool,
    pub allowed_kinds: Vec<String>,
    pub max_expiry_days: Option<u32>,
    pub password_required: bool,
}

impl LinkRequestPolicy {
    pub fn default_for(shared_folder_id: &str) -> Self {
        Self {
            shared_folder_id: shared_folder_id.to_string(),
            requests_enabled: false,
            allowed_kinds: vec![KIND_DOWNLOAD.to_string()],
            max_expiry_days: Some(7),
            password_required: false,
        }
    }
}

/// A granted Link Request (the stub link record later Share Links tickets use).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLinkRequest {
    pub id: String,
    pub shared_folder_id: String,
    pub target: String,
    pub kind: String,
    /// `None` means never expires.
    pub expiry_days: Option<u32>,
    pub password_set: bool,
    pub requested_by: String,
    pub token: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub revoked: bool,
}

#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(err) => write!(f, "local store error: {err}"),
            Self::Io(err) => write!(f, "local store I/O error: {err}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

pub struct Store {
    conn: Connection,
}

/// Ensures the app data directory exists and is owner-only on Unix (`0700`).
/// Used by the desktop and mobile shells before opening any data files so an
/// already-existing directory (for example created by the OS or a previous
/// version) is tightened as well.
pub fn prepare_private_data_dir(path: &Path) -> Result<(), StoreError> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

impl Store {
    /// Opens (creating if needed) the local store at `path`.
    ///
    /// On Unix the database file is made owner-only (`0600`); a newly created
    /// parent directory is made `0700`.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            if !parent.exists() {
                prepare_private_data_dir(parent)?;
            }
        }

        let mut conn = Connection::open(path)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }

        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS shared_folders (
                 share_name TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 path TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS link_request_policies (
                 shared_folder_id TEXT PRIMARY KEY,
                 requests_enabled INTEGER NOT NULL DEFAULT 0,
                 allowed_kinds TEXT NOT NULL DEFAULT 'download',
                 max_expiry_days INTEGER,
                 password_required INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS link_requests (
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
             CREATE TABLE IF NOT EXISTS share_links (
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
                 revoked_at INTEGER,
                 requested_by TEXT
             );
             CREATE TABLE IF NOT EXISTS link_sessions (
                 token_hash TEXT PRIMARY KEY,
                 link_id TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 expires_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS link_events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 link_id TEXT NOT NULL,
                 timestamp INTEGER NOT NULL,
                 event TEXT NOT NULL,
                 name TEXT,
                 size_bytes INTEGER,
                 completed INTEGER,
                 recipient_ip TEXT,
                 login_name TEXT
             );
             CREATE INDEX IF NOT EXISTS idx_link_events_link
                 ON link_events(link_id, timestamp DESC, id DESC);",
        )?;
        let columns = {
            let mut statement = conn.prepare("PRAGMA table_info(share_links)")?;
            let names = statement
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()?;
            names
        };
        if !columns.iter().any(|name| name == "password_hash") {
            conn.execute_batch("ALTER TABLE share_links ADD COLUMN password_hash TEXT;")?;
        }
        if !columns.iter().any(|name| name == "requested_by") {
            conn.execute_batch("ALTER TABLE share_links ADD COLUMN requested_by TEXT;")?;
        }

        // Migrate legacy v4 stub Link Requests into the unified Share Link
        // store, preserving ownership and revoke state, then clear the legacy
        // table so deleted links are never recreated on a later startup.
        let legacy = {
            let mut statement = conn.prepare(
                "SELECT id, shared_folder_id, target, kind, expiry_days, password_set,
                        requested_by, token, created_at, expires_at, revoked
                 FROM link_requests ORDER BY rowid ASC",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, i64>(5)? != 0,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, Option<i64>>(9)?,
                    row.get::<_, i64>(10)? != 0,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if !legacy.is_empty() {
            let tx = conn.transaction()?;
            for (
                id,
                shared_folder_id,
                target,
                kind,
                expiry_days,
                password_set,
                requested_by,
                token,
                created_at,
                expires_at,
                revoked,
            ) in legacy
            {
                let target_kind = if kind == KIND_DROP {
                    TARGET_KIND_FOLDER
                } else {
                    TARGET_KIND_FILE
                };
                let password_hash = password_set.then(|| LEGACY_PASSWORD_SENTINEL.to_string());
                let inserted = tx.execute(
                    "INSERT OR IGNORE INTO share_links
                         (id, token, kind, shared_folder_id, target, target_kind, label,
                          expiry_days, password_hash, created_at, expires_at, revoked,
                          revoked_at, requested_by)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        id,
                        token,
                        kind,
                        shared_folder_id,
                        target,
                        target_kind,
                        expiry_days,
                        password_hash,
                        created_at,
                        expires_at,
                        i64::from(revoked),
                        revoked.then_some(created_at),
                        requested_by,
                    ],
                )?;
                if inserted > 0 {
                    tx.execute(
                        "INSERT INTO link_events
                             (link_id, timestamp, event, name, size_bytes, completed,
                              recipient_ip, login_name)
                         VALUES (?1, ?2, 'created', ?3, NULL, NULL, NULL, ?4)",
                        params![id, created_at, target, requested_by],
                    )?;
                }
            }
            tx.execute("DELETE FROM link_requests", [])?;
            tx.commit()?;
        }
        conn.execute_batch("PRAGMA user_version = 5;")?;

        Ok(Self { conn })
    }

    pub fn shared_folders(&self) -> Result<Vec<SharedFolder>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT share_name, name, path FROM shared_folders ORDER BY rowid ASC")?;
        let rows = statement.query_map([], |row| {
            Ok(SharedFolder {
                share_name: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
            })
        })?;
        let mut folders = Vec::new();
        for row in rows {
            folders.push(row?);
        }
        Ok(folders)
    }

    pub fn insert_shared_folder(&self, folder: &SharedFolder) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO shared_folders (share_name, name, path) VALUES (?1, ?2, ?3)",
            params![folder.share_name, folder.name, folder.path],
        )?;
        Ok(())
    }

    pub fn remove_shared_folder(&self, share_name: &str) -> Result<bool, StoreError> {
        let removed = self.conn.execute(
            "DELETE FROM shared_folders WHERE share_name = ?1",
            params![share_name],
        )?;
        Ok(removed > 0)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = statement.query(params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn bool_setting(&self, key: &str, default: bool) -> Result<bool, StoreError> {
        Ok(self
            .setting(key)?
            .map(|value| value == "true")
            .unwrap_or(default))
    }

    fn set_bool_setting(&self, key: &str, value: bool) -> Result<(), StoreError> {
        self.set_setting(key, if value { "true" } else { "false" })
    }

    pub fn launch_at_login(&self) -> Result<bool, StoreError> {
        self.bool_setting(SETTING_LAUNCH_AT_LOGIN, true)
    }

    pub fn set_launch_at_login(&self, enabled: bool) -> Result<(), StoreError> {
        self.set_bool_setting(SETTING_LAUNCH_AT_LOGIN, enabled)
    }

    pub fn alerts_enabled(&self) -> Result<bool, StoreError> {
        self.bool_setting(SETTING_ALERTS_ENABLED, true)
    }

    pub fn set_alerts_enabled(&self, enabled: bool) -> Result<(), StoreError> {
        self.set_bool_setting(SETTING_ALERTS_ENABLED, enabled)
    }

    pub fn auto_update_enabled(&self) -> Result<bool, StoreError> {
        self.bool_setting(SETTING_AUTO_UPDATE, true)
    }

    pub fn set_auto_update_enabled(&self, enabled: bool) -> Result<(), StoreError> {
        self.set_bool_setting(SETTING_AUTO_UPDATE, enabled)
    }

    pub fn onboarding_completed(&self) -> Result<bool, StoreError> {
        self.bool_setting(SETTING_ONBOARDING_COMPLETED, false)
    }

    pub fn set_onboarding_completed(&self, completed: bool) -> Result<(), StoreError> {
        self.set_bool_setting(SETTING_ONBOARDING_COMPLETED, completed)
    }

    /// Returns the Shared Folder's Link Request policy, or the default
    /// (requests off; Download only; max 7 days; password not required).
    pub fn link_request_policy(
        &self,
        shared_folder_id: &str,
    ) -> Result<LinkRequestPolicy, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT requests_enabled, allowed_kinds, max_expiry_days, password_required
             FROM link_request_policies WHERE shared_folder_id = ?1",
        )?;
        let mut rows = statement.query(params![shared_folder_id])?;
        if let Some(row) = rows.next()? {
            let enabled: i64 = row.get(0)?;
            let kinds_text: String = row.get(1)?;
            let max_expiry: Option<i64> = row.get(2)?;
            let password_required: i64 = row.get(3)?;
            let allowed_kinds = kinds_text
                .split(',')
                .map(str::trim)
                .filter(|kind| !kind.is_empty())
                .map(str::to_string)
                .collect();
            Ok(LinkRequestPolicy {
                shared_folder_id: shared_folder_id.to_string(),
                requests_enabled: enabled != 0,
                allowed_kinds,
                max_expiry_days: max_expiry.and_then(|days| u32::try_from(days).ok()),
                password_required: password_required != 0,
            })
        } else {
            Ok(LinkRequestPolicy::default_for(shared_folder_id))
        }
    }

    pub fn set_link_request_policy(&self, policy: &LinkRequestPolicy) -> Result<(), StoreError> {
        let kinds = policy.allowed_kinds.join(",");
        let max_expiry: Option<i64> = policy.max_expiry_days.map(i64::from);
        self.conn.execute(
            "INSERT INTO link_request_policies
                 (shared_folder_id, requests_enabled, allowed_kinds, max_expiry_days, password_required)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(shared_folder_id) DO UPDATE SET
                 requests_enabled = excluded.requests_enabled,
                 allowed_kinds = excluded.allowed_kinds,
                 max_expiry_days = excluded.max_expiry_days,
                 password_required = excluded.password_required",
            params![
                policy.shared_folder_id,
                i64::from(policy.requests_enabled),
                kinds,
                max_expiry,
                i64::from(policy.password_required),
            ],
        )?;
        Ok(())
    }

    /// Compatibility helper for older callers/tests: inserts a granted Link
    /// Request into the unified Share Link table with request provenance.
    pub fn insert_link_request(&self, request: &StoredLinkRequest) -> Result<(), StoreError> {
        let link = ShareLink {
            id: request.id.clone(),
            token: request.token.clone(),
            kind: request.kind.clone(),
            shared_folder_id: request.shared_folder_id.clone(),
            target: request.target.clone(),
            target_kind: if request.kind == KIND_DROP {
                TARGET_KIND_FOLDER.to_string()
            } else {
                TARGET_KIND_FILE.to_string()
            },
            label: None,
            expiry_days: request.expiry_days,
            password_hash: request
                .password_set
                .then(|| LEGACY_PASSWORD_SENTINEL.to_string()),
            created_at: request.created_at,
            expires_at: request.expires_at,
            revoked: request.revoked,
            revoked_at: request.revoked.then_some(request.created_at),
            requested_by: Some(request.requested_by.clone()),
        };
        self.insert_share_link(&link)?;
        self.insert_link_event(&LinkEvent {
            id: 0,
            link_id: link.id.clone(),
            timestamp: link.created_at,
            event: "created".to_string(),
            name: Some(link.target.clone()),
            size_bytes: None,
            completed: None,
            recipient_ip: None,
            login_name: Some(request.requested_by.clone()),
        })?;
        Ok(())
    }

    /// Lists granted Link Requests submitted by one Tailscale login name,
    /// newest first. Backed by the unified `share_links` table.
    pub fn link_requests_for(
        &self,
        requested_by: &str,
    ) -> Result<Vec<StoredLinkRequest>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, shared_folder_id, target, kind, expiry_days,
                    password_hash IS NOT NULL, requested_by, token, created_at,
                    expires_at, revoked
             FROM share_links WHERE requested_by = ?1
             ORDER BY created_at DESC, rowid DESC",
        )?;
        let rows = statement.query_map(params![requested_by], |row| {
            let expiry_days: Option<i64> = row.get(4)?;
            let expires_at: Option<i64> = row.get(9)?;
            let revoked: i64 = row.get(10)?;
            let password_set: i64 = row.get(5)?;
            Ok(StoredLinkRequest {
                id: row.get(0)?,
                shared_folder_id: row.get(1)?,
                target: row.get(2)?,
                kind: row.get(3)?,
                expiry_days: expiry_days.and_then(|days| u32::try_from(days).ok()),
                password_set: password_set != 0,
                requested_by: row.get(6)?,
                token: row.get(7)?,
                created_at: row.get(8)?,
                expires_at,
                revoked: revoked != 0,
            })
        })?;
        let mut requests = Vec::new();
        for row in rows {
            requests.push(row?);
        }
        Ok(requests)
    }

    /// Marks a granted Link Request revoked (permanent) in the unified store.
    pub fn revoke_link_request(&self, id: &str) -> Result<bool, StoreError> {
        self.revoke_share_link(id, self.link_created_at(id)?.unwrap_or(0))
    }

    fn link_created_at(&self, id: &str) -> Result<Option<i64>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT created_at FROM share_links WHERE id = ?1")?;
        let mut rows = statement.query(params![id])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    // ---- Share Links -------------------------------------------------------------------------

    pub fn insert_share_link(&self, link: &ShareLink) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO share_links
                 (id, token, kind, shared_folder_id, target, target_kind, label,
                  expiry_days, password_hash, created_at, expires_at, revoked,
                  revoked_at, requested_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                link.id,
                link.token,
                link.kind,
                link.shared_folder_id,
                link.target,
                link.target_kind,
                link.label,
                link.expiry_days.map(i64::from),
                link.password_hash,
                link.created_at,
                link.expires_at,
                i64::from(link.revoked),
                link.revoked_at,
                link.requested_by,
            ],
        )?;
        Ok(())
    }

    const SHARE_LINK_COLUMNS: &'static str =
        "id, token, kind, shared_folder_id, target, target_kind, label,
         expiry_days, password_hash, created_at, expires_at, revoked, revoked_at,
         requested_by";

    fn select_share_links(
        &self,
        where_clause: &str,
        param: &str,
    ) -> Result<Vec<ShareLink>, StoreError> {
        let sql = format!(
            "SELECT {} FROM share_links {where_clause} ORDER BY created_at DESC, rowid DESC",
            Self::SHARE_LINK_COLUMNS
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params![param], parse_share_link_row)?;
        let mut links = Vec::new();
        for row in rows {
            links.push(row?);
        }
        Ok(links)
    }

    /// All Share Links for one Shared Folder, newest first.
    pub fn share_links_for(&self, shared_folder_id: &str) -> Result<Vec<ShareLink>, StoreError> {
        self.select_share_links("WHERE shared_folder_id = ?1", shared_folder_id)
    }

    /// Every Share Link in the store (used for constant-time token lookup and
    /// active-count maintenance).
    pub fn share_links(&self) -> Result<Vec<ShareLink>, StoreError> {
        let sql = format!(
            "SELECT {} FROM share_links ORDER BY created_at DESC, rowid DESC",
            Self::SHARE_LINK_COLUMNS
        );
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map([], parse_share_link_row)?;
        let mut links = Vec::new();
        for row in rows {
            links.push(row?);
        }
        Ok(links)
    }

    pub fn share_link_by_id(&self, id: &str) -> Result<Option<ShareLink>, StoreError> {
        Ok(self
            .select_share_links("WHERE id = ?1", id)?
            .into_iter()
            .next())
    }

    /// Constant-time token lookup: scans every row and compares the token
    /// bytes without early return so unknown/expired/revoked paths do not leak
    /// via timing.
    pub fn find_share_link_by_token_constant_time(
        &self,
        token: &str,
    ) -> Result<Option<ShareLink>, StoreError> {
        let links = self.share_links()?;
        let needle = token.as_bytes();
        let mut matched: Option<ShareLink> = None;
        for link in links {
            if constant_time_eq(link.token.as_bytes(), needle) {
                matched = Some(link);
            }
        }
        Ok(matched)
    }

    /// Marks a Share Link revoked permanently. Returns `false` when no link
    /// has that id. Revoking an already-revoked link is a no-op success.
    pub fn revoke_share_link(&self, id: &str, revoked_at: i64) -> Result<bool, StoreError> {
        let exists = self.share_link_by_id(id)?.is_some();
        if !exists {
            return Ok(false);
        }
        self.conn.execute(
            "UPDATE share_links
             SET revoked = 1, revoked_at = COALESCE(revoked_at, ?2)
             WHERE id = ?1",
            params![id, revoked_at],
        )?;
        self.delete_link_sessions_for_link(id)?;
        Ok(true)
    }

    /// Replaces (or removes) a link's Argon2id password hash and invalidates
    /// every existing password session for that link.
    pub fn set_share_link_password(
        &self,
        id: &str,
        password_hash: Option<&str>,
    ) -> Result<bool, StoreError> {
        let changed = self.conn.execute(
            "UPDATE share_links SET password_hash = ?2 WHERE id = ?1",
            params![id, password_hash],
        )?;
        if changed > 0 {
            self.delete_link_sessions_for_link(id)?;
        }
        Ok(changed > 0)
    }

    /// Updates a link's editable fields. `password_change` is `None` when the
    /// password is unchanged, `Some(None)` to remove it, or `Some(Some(hash))`
    /// to set/change it (which invalidates every existing session).
    pub fn update_share_link(
        &self,
        id: &str,
        label: Option<&str>,
        expiry_days: Option<u32>,
        expires_at: Option<i64>,
        password_change: Option<Option<&str>>,
    ) -> Result<bool, StoreError> {
        let changed = match password_change {
            Some(password_hash) => self.conn.execute(
                "UPDATE share_links
                 SET label = ?2, expiry_days = ?3, expires_at = ?4, password_hash = ?5
                 WHERE id = ?1",
                params![
                    id,
                    label,
                    expiry_days.map(i64::from),
                    expires_at,
                    password_hash,
                ],
            )?,
            None => self.conn.execute(
                "UPDATE share_links
                 SET label = ?2, expiry_days = ?3, expires_at = ?4
                 WHERE id = ?1",
                params![id, label, expiry_days.map(i64::from), expires_at],
            )?,
        };
        if changed > 0 && password_change.is_some() {
            self.delete_link_sessions_for_link(id)?;
        }
        Ok(changed > 0)
    }

    // ---- Activity log -------------------------------------------------------------------------

    pub fn insert_link_event(&self, event: &LinkEvent) -> Result<i64, StoreError> {
        let size = event.size_bytes.and_then(|size| i64::try_from(size).ok());
        self.conn.execute(
            "INSERT INTO link_events
                 (link_id, timestamp, event, name, size_bytes, completed,
                  recipient_ip, login_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                event.link_id,
                event.timestamp,
                event.event,
                event.name,
                size,
                event.completed.map(i64::from),
                event.recipient_ip,
                event.login_name,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Events for one link, newest first.
    pub fn link_events_for(&self, link_id: &str) -> Result<Vec<LinkEvent>, StoreError> {
        let mut statement = self.conn.prepare(
            "SELECT id, link_id, timestamp, event, name, size_bytes, completed,
                    recipient_ip, login_name
             FROM link_events WHERE link_id = ?1
             ORDER BY timestamp DESC, id DESC",
        )?;
        let rows = statement.query_map(params![link_id], |row| {
            let size: Option<i64> = row.get(5)?;
            let completed: Option<i64> = row.get(6)?;
            Ok(LinkEvent {
                id: row.get(0)?,
                link_id: row.get(1)?,
                timestamp: row.get(2)?,
                event: row.get(3)?,
                name: row.get(4)?,
                size_bytes: size.and_then(|value| u64::try_from(value).ok()),
                completed: completed.map(|value| value != 0),
                recipient_ip: row.get(7)?,
                login_name: row.get(8)?,
            })
        })?;
        let mut events = Vec::new();
        for row in rows {
            events.push(row?);
        }
        Ok(events)
    }

    /// Timestamp of the newest event for a link, if any.
    pub fn last_link_activity_at(&self, link_id: &str) -> Result<Option<i64>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT MAX(timestamp) FROM link_events WHERE link_id = ?1")?;
        let mut rows = statement.query(params![link_id])?;
        match rows.next()? {
            Some(row) => Ok(row.get(0)?),
            None => Ok(None),
        }
    }

    /// Removes every event for one link. Later events are logged normally.
    pub fn clear_link_events(&self, link_id: &str) -> Result<usize, StoreError> {
        let removed = self.conn.execute(
            "DELETE FROM link_events WHERE link_id = ?1",
            params![link_id],
        )?;
        Ok(removed)
    }

    /// Removes the link record, its password sessions and its entire log.
    pub fn delete_link_with_data(&self, id: &str) -> Result<bool, StoreError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM link_sessions WHERE link_id = ?1", params![id])?;
        tx.execute("DELETE FROM link_events WHERE link_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM share_links WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn delete_link_sessions_for_link(&self, link_id: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM link_sessions WHERE link_id = ?1",
            params![link_id],
        )?;
        Ok(())
    }

    pub fn insert_link_session(
        &self,
        token_hash: &str,
        link_id: &str,
        created_at: i64,
        expires_at: i64,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM link_sessions WHERE expires_at <= ?1",
            params![created_at],
        )?;
        self.conn.execute(
            "INSERT INTO link_sessions (token_hash, link_id, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![token_hash, link_id, created_at, expires_at],
        )?;
        Ok(())
    }

    pub fn link_session(&self, token_hash: &str) -> Result<Option<LinkSession>, StoreError> {
        let mut statement = self
            .conn
            .prepare("SELECT link_id, expires_at FROM link_sessions WHERE token_hash = ?1")?;
        let mut rows = statement.query(params![token_hash])?;
        match rows.next()? {
            Some(row) => Ok(Some(LinkSession {
                link_id: row.get(0)?,
                expires_at: row.get(1)?,
            })),
            None => Ok(None),
        }
    }

    pub fn delete_link_session(&self, token_hash: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM link_sessions WHERE token_hash = ?1",
            params![token_hash],
        )?;
        Ok(())
    }

    pub fn delete_share_link(&self, id: &str) -> Result<bool, StoreError> {
        self.delete_link_with_data(id)
    }

    /// Number of active links: not revoked and not expired at `now`.
    pub fn active_share_link_count(&self, now: i64) -> Result<usize, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM share_links
             WHERE revoked = 0 AND (expires_at IS NULL OR expires_at > ?1)",
            params![now],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut difference = u8::from(a.len() != b.len());
    let length = a.len().min(b.len());
    for index in 0..length {
        difference |= a[index] ^ b[index];
    }
    difference == 0
}

fn parse_share_link_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ShareLink> {
    Ok(ShareLink {
        id: row.get(0)?,
        token: row.get(1)?,
        kind: row.get(2)?,
        shared_folder_id: row.get(3)?,
        target: row.get(4)?,
        target_kind: row.get(5)?,
        label: row.get(6)?,
        expiry_days: row
            .get::<_, Option<i64>>(7)?
            .and_then(|days| u32::try_from(days).ok()),
        password_hash: row.get(8)?,
        created_at: row.get(9)?,
        expires_at: row.get(10)?,
        revoked: row.get::<_, i64>(11)? != 0,
        revoked_at: row.get(12)?,
        requested_by: row.get(13)?,
    })
}
