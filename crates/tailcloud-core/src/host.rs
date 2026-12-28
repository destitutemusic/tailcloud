//! Host file service and Shared Folder management.
//!
//! Attaching a folder checks Taildrive readiness, sanitises the Taildrive
//! share name, resolves collisions against Tailscale and the local store,
//! runs `tailscale drive share`, and records the Shared Folder only after the
//! command succeeds. Removing does the reverse with `tailscale drive unshare`.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::clock::format_display_time;
use crate::store::{SharedFolder, Store, StoreError};
use crate::tailscale::{check_readiness, Readiness, TailscaleAdapter, TailscaleError};

/// Fallback share name when a folder name sanitises to nothing (for example
/// a whitespace-only name).
pub const SHARE_NAME_FALLBACK: &str = "shared folder";

/// Turns a folder name into a valid Taildrive share name.
///
/// Lowercase; keeps `a-z`, `0-9`, `_`, spaces and `()`, replacing anything
/// else with `_`; trims leading/trailing spaces. An empty result becomes
/// [`SHARE_NAME_FALLBACK`].
pub fn sanitize_share_name(raw: &str) -> String {
    let mut mapped = String::with_capacity(raw.len());
    for ch in raw.to_lowercase().chars() {
        let kept = match ch {
            'a'..='z' | '0'..='9' | '_' | ' ' | '(' | ')' => ch,
            _ => '_',
        };
        mapped.push(kept);
    }
    let trimmed = mapped.trim_matches(' ').to_string();
    if trimmed.is_empty() {
        SHARE_NAME_FALLBACK.to_string()
    } else {
        trimmed
    }
}

/// Resolves share-name collisions with deterministic `(1)`, `(2)`, …
/// suffixes against existing Tailscale shares and local Shared Folders.
pub fn resolve_share_name(base: &str, existing: &[String]) -> String {
    let base = sanitize_share_name(base);
    let taken = |candidate: &str| existing.iter().any(|name| name == candidate);
    if !taken(&base) {
        return base;
    }
    let mut suffix = 1u32;
    loop {
        let candidate = format!("{base} ({suffix})");
        if !taken(&candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

#[derive(Debug)]
pub enum AttachError {
    NotADirectory(String),
    NotReady(Readiness),
    Tailscale(TailscaleError),
    Store(StoreError),
}

impl fmt::Display for AttachError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotADirectory(path) => write!(f, "not a folder: {path}"),
            Self::NotReady(readiness) => write!(f, "Tailscale is not ready: {readiness:?}"),
            Self::Tailscale(err) => write!(f, "{err}"),
            Self::Store(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for AttachError {}

#[derive(Debug)]
pub enum RemoveError {
    NotFound(String),
    Tailscale(TailscaleError),
    Store(StoreError),
}

impl fmt::Display for RemoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(name) => write!(f, "Shared Folder not found: {name}"),
            Self::Tailscale(err) => write!(f, "{err}"),
            Self::Store(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for RemoveError {}

/// Attaches `folder_path` as a Shared Folder.
///
/// Records the Shared Folder only after `tailscale drive share` succeeds; if
/// recording fails, the just-created share is unshared again best-effort.
pub fn attach_folder(
    adapter: &dyn TailscaleAdapter,
    store: &Store,
    folder_path: &Path,
) -> Result<SharedFolder, AttachError> {
    let metadata = fs::metadata(folder_path)
        .map_err(|_| AttachError::NotADirectory(folder_path.display().to_string()))?;
    if !metadata.is_dir() {
        return Err(AttachError::NotADirectory(
            folder_path.display().to_string(),
        ));
    }

    let readiness = check_readiness(adapter);
    if !matches!(readiness, Readiness::Ready { .. }) {
        return Err(AttachError::NotReady(readiness));
    }

    let folder_name = folder_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("folder")
        .to_string();
    let base_name = sanitize_share_name(&folder_name);

    let mut existing: Vec<String> = adapter
        .drive_list()
        .map_err(AttachError::Tailscale)?
        .into_iter()
        .map(|share| share.name)
        .collect();
    let local = store.shared_folders().map_err(AttachError::Store)?;
    existing.extend(local.into_iter().map(|folder| folder.share_name));

    let share_name = resolve_share_name(&base_name, &existing);
    adapter
        .drive_share(&share_name, folder_path)
        .map_err(AttachError::Tailscale)?;

    let folder = SharedFolder {
        share_name: share_name.clone(),
        name: folder_name,
        path: folder_path.to_string_lossy().into_owned(),
    };
    if let Err(err) = store.insert_shared_folder(&folder) {
        let _ = adapter.drive_unshare(&share_name);
        return Err(AttachError::Store(err));
    }
    Ok(folder)
}

/// Removes a Shared Folder by its share name.
///
/// Runs `tailscale drive unshare` first; on failure the local record is kept
/// so the folder is still shown as shared.
pub fn remove_folder(
    adapter: &dyn TailscaleAdapter,
    store: &Store,
    share_name: &str,
) -> Result<(), RemoveError> {
    let folders = store.shared_folders().map_err(RemoveError::Store)?;
    if !folders.iter().any(|folder| folder.share_name == share_name) {
        return Err(RemoveError::NotFound(share_name.to_string()));
    }
    adapter
        .drive_unshare(share_name)
        .map_err(RemoveError::Tailscale)?;
    store
        .remove_shared_folder(share_name)
        .map_err(RemoveError::Store)?;
    Ok(())
}

/// The authenticated caller of a tailnet request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub login_name: String,
}

/// Attributes a tailnet request to the caller's Tailscale `LoginName` via
/// `whois`. Used for Link Request ownership, logs and alerts.
pub fn attribute_caller(
    adapter: &dyn TailscaleAdapter,
    source: &str,
) -> Result<Caller, TailscaleError> {
    let identity = adapter.whois(source)?;
    Ok(Caller {
        login_name: identity.login_name,
    })
}

/// One entry from a Host Shared Folder's local filesystem listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: Option<String>,
    pub modified_epoch: Option<i64>,
}

/// Lists a local directory for Host Contents (read-only). Folders first, then
/// case-insensitive name; folders report no size.
pub fn list_local_folder(path: &Path) -> Result<Vec<LocalEntry>, std::io::Error> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let metadata = entry
            .metadata()
            .or_else(|_| fs::symlink_metadata(entry.path()))?;
        let is_dir = metadata.is_dir();
        let size = if is_dir { None } else { Some(metadata.len()) };
        let modified_epoch = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64);
        let modified = modified_epoch.map(format_display_time);
        entries.push(LocalEntry {
            name,
            is_dir,
            size,
            modified,
            modified_epoch,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

/// Marks stored Shared Folders whose Taildrive share is no longer in
/// `tailscale drive list` as unavailable. Never auto-removes the local record;
/// if `drive list` fails (Tailscale unavailable), availability is left true
/// rather than falsely marking shares missing.
pub fn shared_folder_availability(
    adapter: &dyn TailscaleAdapter,
    folders: &[SharedFolder],
) -> BTreeMap<String, bool> {
    match adapter.drive_list() {
        Ok(shares) => {
            let names: HashSet<String> = shares.into_iter().map(|share| share.name).collect();
            folders
                .iter()
                .map(|folder| {
                    (
                        folder.share_name.clone(),
                        names.contains(&folder.share_name),
                    )
                })
                .collect()
        }
        Err(_) => folders
            .iter()
            .map(|folder| (folder.share_name.clone(), true))
            .collect(),
    }
}
