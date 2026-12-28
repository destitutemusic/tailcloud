//! Local SQLite store for the Host.
//!
//! Lives in the app data directory under the `app.tailcloud` identifier with
//! owner-only permissions. Holds Shared Folders and settings, and is the
//! base the later Share Link tables extend.

use std::fmt;
use std::fs;
use std::path::Path;

use rusqlite::{params, Connection};

pub const SETTING_LAUNCH_AT_LOGIN: &str = "launch_at_login";
pub const SETTING_ALERTS_ENABLED: &str = "alerts_enabled";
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
                fs::create_dir_all(parent)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
                }
            }
        }

        let conn = Connection::open(path)?;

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
             PRAGMA user_version = 1;",
        )?;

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

    pub fn onboarding_completed(&self) -> Result<bool, StoreError> {
        self.bool_setting(SETTING_ONBOARDING_COMPLETED, false)
    }

    pub fn set_onboarding_completed(&self, completed: bool) -> Result<(), StoreError> {
        self.set_bool_setting(SETTING_ONBOARDING_COMPLETED, completed)
    }
}
