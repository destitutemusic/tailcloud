//! TailCloud desktop app shell.
//!
//! The UI is React in the system webview; the Rust side hosts the
//! `tailcloud-core` services in-process: Tailscale status/readiness, the
//! Taildrive share for Shared Folders, the local SQLite store, tray and Quit.

mod platform;
mod smoke;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use tailcloud_core::host::{
    attach_folder as core_attach_folder, remove_folder as core_remove_folder,
};
use tailcloud_core::links::{quit_warning, ActiveLinks, NoActiveLinks};
use tailcloud_core::store::{SharedFolder, Store, StoreError};
use tailcloud_core::tailscale::{
    check_readiness as core_check_readiness, CliTailscale, Readiness, TailscaleAdapter,
    TailscaleAvailability, TailscaleError,
};

const ALLOWED_EXTERNAL_URLS: [&str; 2] = [
    "https://tailscale.com/download",
    "https://login.tailscale.com/admin/acls/file",
];

/// Shared application state managed by Tauri.
pub struct AppState {
    store: Mutex<Store>,
    tailscale: Arc<dyn TailscaleAdapter>,
    autostart: Arc<dyn platform::Autostart>,
    active_links: Arc<dyn ActiveLinks>,
    quitting: AtomicBool,
}

#[derive(Debug, Serialize)]
pub struct CommandError {
    pub code: String,
    pub message: String,
}

impl CommandError {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedFolderDto {
    shared_folder_id: String,
    name: String,
    path: String,
}

impl From<SharedFolder> for SharedFolderDto {
    fn from(folder: SharedFolder) -> Self {
        Self {
            shared_folder_id: folder.share_name,
            name: folder.name,
            path: folder.path,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    launch_at_login: bool,
    alerts_enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapDto {
    start_screen: String,
    folders: Vec<SharedFolderDto>,
    settings: SettingsDto,
    tailscale_available: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscaleCheckDto {
    available: bool,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessDto {
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    availability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version_supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_attrs: Option<Vec<String>>,
}

impl From<Readiness> for ReadinessDto {
    fn from(readiness: Readiness) -> Self {
        match readiness {
            Readiness::Ready { version } => Self {
                state: "ready".into(),
                version: Some(version),
                availability: None,
                message: None,
                version_supported: None,
                missing_attrs: None,
            },
            Readiness::Unavailable { availability } => {
                let (availability, message) = match availability {
                    TailscaleAvailability::Missing => ("missing".to_string(), None),
                    TailscaleAvailability::NotRunning => ("not_running".to_string(), None),
                    TailscaleAvailability::Failed(message) => ("error".to_string(), Some(message)),
                };
                Self {
                    state: "unavailable".into(),
                    version: None,
                    availability: Some(availability),
                    message,
                    version_supported: None,
                    missing_attrs: None,
                }
            }
            Readiness::PolicyRequired(requirement) => Self {
                state: "policy_required".into(),
                version: Some(requirement.version),
                availability: None,
                message: None,
                version_supported: Some(requirement.version_supported),
                missing_attrs: Some(requirement.missing_attrs),
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitWarningDto {
    count: usize,
    title: String,
    body: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitResponse {
    warning: Option<QuitWarningDto>,
}

fn lock_error() -> CommandError {
    CommandError::new("store_busy", "The local store is unavailable right now.")
}

fn store_error(err: StoreError) -> CommandError {
    CommandError::new("store_error", err.to_string())
}

fn settings_from(store: &Store) -> Result<SettingsDto, CommandError> {
    Ok(SettingsDto {
        launch_at_login: store.launch_at_login().map_err(store_error)?,
        alerts_enabled: store.alerts_enabled().map_err(store_error)?,
    })
}

/// Quits the app, letting window close proceed instead of hiding to the tray.
pub(crate) fn quit_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.quitting.store(true, Ordering::SeqCst);
    }
    app.exit(0);
}

// ---- commands ---------------------------------------------------------------------------------

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapDto, CommandError> {
    let (folders, completed, settings) = {
        let store = state.store.lock().map_err(|_| lock_error())?;
        let folders = store.shared_folders().map_err(store_error)?;
        let completed = store.onboarding_completed().map_err(store_error)?;
        (folders, completed, settings_from(&store)?)
    };
    let start_screen = if completed || !folders.is_empty() {
        "home"
    } else {
        "welcome"
    };
    let tailscale_available = state.tailscale.status().is_ok();
    Ok(BootstrapDto {
        start_screen: start_screen.into(),
        folders: folders.into_iter().map(SharedFolderDto::from).collect(),
        settings,
        tailscale_available,
    })
}

#[tauri::command]
fn check_tailscale(state: State<'_, AppState>) -> TailscaleCheckDto {
    match state.tailscale.status() {
        Ok(_) => TailscaleCheckDto {
            available: true,
            state: "connected".into(),
            message: None,
        },
        Err(TailscaleError::NotFound) => TailscaleCheckDto {
            available: false,
            state: "missing".into(),
            message: None,
        },
        Err(TailscaleError::NotRunning) => TailscaleCheckDto {
            available: false,
            state: "not_running".into(),
            message: None,
        },
        Err(err) => TailscaleCheckDto {
            available: false,
            state: "error".into(),
            message: Some(err.to_string()),
        },
    }
}

#[tauri::command]
fn check_readiness(state: State<'_, AppState>) -> ReadinessDto {
    core_check_readiness(state.tailscale.as_ref()).into()
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Result<Option<String>, CommandError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder on this computer")
        .pick_folder(move |folder| {
            let _ = sender.send(folder);
        });
    let picked = tauri::async_runtime::spawn_blocking(move || receiver.recv().ok().flatten())
        .await
        .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|err| CommandError::new("picker_failed", err.to_string()))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
fn attach_folder(
    path: String,
    state: State<'_, AppState>,
) -> Result<SharedFolderDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    let folder =
        core_attach_folder(state.tailscale.as_ref(), &store, Path::new(&path)).map_err(|err| {
            match err {
                tailcloud_core::host::AttachError::NotADirectory(path) => {
                    CommandError::new("not_a_directory", format!("Not a folder: {path}"))
                }
                tailcloud_core::host::AttachError::NotReady(readiness) => {
                    CommandError::new("not_ready", format!("{readiness:?}"))
                }
                tailcloud_core::host::AttachError::Tailscale(err) => {
                    CommandError::new("share_failed", err.to_string())
                }
                tailcloud_core::host::AttachError::Store(err) => store_error(err),
            }
        })?;
    store.set_onboarding_completed(true).map_err(store_error)?;
    Ok(folder.into())
}

#[tauri::command]
fn complete_onboarding(state: State<'_, AppState>) -> Result<(), CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    store.set_onboarding_completed(true).map_err(store_error)
}

#[tauri::command]
fn remove_folder(id: String, state: State<'_, AppState>) -> Result<(), CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    core_remove_folder(state.tailscale.as_ref(), &store, &id).map_err(|err| match err {
        tailcloud_core::host::RemoveError::NotFound(_) => {
            CommandError::new("not_found", "That Shared Folder is no longer listed.")
        }
        tailcloud_core::host::RemoveError::Tailscale(err) => {
            CommandError::new("unshare_failed", err.to_string())
        }
        tailcloud_core::host::RemoveError::Store(err) => store_error(err),
    })
}

#[tauri::command]
fn set_launch_at_login(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<SettingsDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    state
        .autostart
        .apply(enabled)
        .map_err(|message| CommandError::new("autostart_failed", message))?;
    store.set_launch_at_login(enabled).map_err(store_error)?;
    settings_from(&store)
}

#[tauri::command]
fn set_alerts_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<SettingsDto, CommandError> {
    let store = state.store.lock().map_err(|_| lock_error())?;
    store.set_alerts_enabled(enabled).map_err(store_error)?;
    settings_from(&store)
}

#[tauri::command]
fn open_external(url: String, app: AppHandle) -> Result<(), CommandError> {
    if !ALLOWED_EXTERNAL_URLS.contains(&url.as_str()) {
        return Err(CommandError::new("invalid_url", "That link isn't allowed."));
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|err| CommandError::new("open_failed", err.to_string()))
}

#[tauri::command]
fn copy_text(text: String, app: AppHandle) -> Result<(), CommandError> {
    app.clipboard()
        .write_text(text)
        .map_err(|err| CommandError::new("copy_failed", err.to_string()))
}

#[tauri::command]
fn request_quit(app: AppHandle, state: State<'_, AppState>) -> QuitResponse {
    match quit_warning(state.active_links.as_ref()) {
        None => {
            quit_app(&app);
            QuitResponse { warning: None }
        }
        Some(warning) => QuitResponse {
            warning: Some(QuitWarningDto {
                count: warning.count,
                title: warning.title,
                body: warning.body,
            }),
        },
    }
}

#[tauri::command]
fn confirm_quit(app: AppHandle) {
    quit_app(&app);
}

// ---- app entry --------------------------------------------------------------------------------

fn build_state(app: &tauri::App) -> Result<AppState, Box<dyn std::error::Error>> {
    let data_dir = match std::env::var_os("TAILCLOUD_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    let db_path = data_dir.join("tailcloud.sqlite3");
    let store = Store::open(&db_path)?;
    let state = AppState {
        store: Mutex::new(store),
        tailscale: Arc::new(CliTailscale::new()),
        autostart: platform::autostart_for(app.handle()),
        active_links: Arc::new(NoActiveLinks),
        quitting: AtomicBool::new(false),
    };
    {
        let guard = state
            .store
            .lock()
            .map_err(|_| "local store lock poisoned")?;
        if let Err(err) = platform::sync_autostart(&guard, state.autostart.as_ref()) {
            eprintln!("TailCloud: could not apply launch-at-login setting: {err}");
        }
    }
    Ok(state)
}

/// Starts the TailCloud desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        None,
    ));

    builder
        .setup(|app| {
            let state = build_state(app)?;
            app.manage(smoke::SmokeState::default());
            app.manage(state);

            #[cfg(desktop)]
            if let Err(err) = platform::setup_tray(app.handle()) {
                eprintln!("TailCloud: tray unavailable: {err}");
            }

            smoke::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let quitting = window
                    .app_handle()
                    .state::<AppState>()
                    .quitting
                    .load(Ordering::SeqCst);
                if !quitting {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            check_tailscale,
            check_readiness,
            choose_folder,
            attach_folder,
            complete_onboarding,
            remove_folder,
            set_launch_at_login,
            set_alerts_enabled,
            open_external,
            copy_text,
            request_quit,
            confirm_quit,
            smoke::smoke_report
        ])
        .run(tauri::generate_context!())
        .expect("error while running TailCloud");
}
