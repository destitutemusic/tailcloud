//! Desktop platform seams: launch-at-login, tray and Quit.
//!
//! OS calls sit behind the [`Autostart`] trait so tests and CI use a fake;
//! host-only desktop behaviour is compiled only for desktop targets.

use tailcloud_core::store::Store;

/// Applies the Host's launch-at-login setting to the OS.
pub trait Autostart: Send + Sync {
    fn apply(&self, enabled: bool) -> Result<(), String>;
}

/// Used when autostart is disabled (tests/CI) or on non-desktop targets.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopAutostart;

impl Autostart for NoopAutostart {
    fn apply(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

/// Applies the stored launch-at-login setting through the injected seam.
pub fn sync_autostart(store: &Store, autostart: &dyn Autostart) -> Result<(), String> {
    let enabled = store.launch_at_login().map_err(|err| err.to_string())?;
    autostart.apply(enabled)
}

#[cfg(desktop)]
mod desktop {
    use std::sync::Arc;

    use tauri::{AppHandle, Manager};
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    use super::{Autostart, NoopAutostart};

    /// Real autostart backed by the Tauri autostart plugin.
    pub struct RealAutostart {
        app: AppHandle,
    }

    impl Autostart for RealAutostart {
        fn apply(&self, enabled: bool) -> Result<(), String> {
            use tauri_plugin_autostart::ManagerExt;

            let manager = self.app.autolaunch();
            let result = if enabled {
                manager.enable()
            } else {
                manager.disable()
            };
            result.map_err(|err| err.to_string())
        }
    }

    /// Picks the real autostart seam, or a no-op when `TAILCLOUD_DISABLE_AUTOSTART`
    /// is set so smoke tests and CI never mutate the machine.
    pub fn autostart_for(app: &AppHandle) -> Arc<dyn Autostart> {
        if std::env::var_os("TAILCLOUD_DISABLE_AUTOSTART").is_some() {
            Arc::new(NoopAutostart)
        } else {
            Arc::new(RealAutostart { app: app.clone() })
        }
    }

    /// Creates the tray icon with Show and Quit items.
    pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
        use tauri::menu::{Menu, MenuItem};
        use tauri::tray::TrayIconBuilder;

        let show = MenuItem::with_id(app, "show", "Show TailCloud", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "Quit TailCloud", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show, &quit])?;

        let mut builder = TrayIconBuilder::with_id("tailcloud-tray")
            .menu(&menu)
            .tooltip("TailCloud")
            .on_menu_event(|app, event| match event.id().as_ref() {
                "show" => show_main_window(app),
                "quit" => request_quit_from_tray(app),
                _ => {}
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder.build(app)?;
        Ok(())
    }

    /// Shows, unminimises and focuses the main window.
    pub fn show_main_window(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }

    /// Quit from the tray: warns through the active-link seam, quits otherwise.
    pub fn request_quit_from_tray(app: &AppHandle) {
        let state = app.state::<crate::AppState>();
        match tailcloud_core::links::quit_warning(state.active_links.as_ref()) {
            None => crate::quit_app(app),
            Some(warning) => {
                let dialog_app = app.clone();
                app.dialog()
                    .message(format!("{}\n\n{}", warning.title, warning.body))
                    .title("TailCloud")
                    .kind(MessageDialogKind::Warning)
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "Quit anyway".to_string(),
                        "Keep running in tray".to_string(),
                    ))
                    .show(move |quit_anyway| {
                        if quit_anyway {
                            crate::quit_app(&dialog_app);
                        }
                    });
            }
        }
    }
}

#[cfg(desktop)]
pub use desktop::{autostart_for, setup_tray};

#[cfg(not(desktop))]
pub fn autostart_for(_app: &tauri::AppHandle) -> std::sync::Arc<dyn Autostart> {
    std::sync::Arc::new(NoopAutostart)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tailcloud_core::store::Store;
    use tempfile::tempdir;

    use super::{sync_autostart, Autostart};

    #[derive(Default)]
    struct FakeAutostart {
        applied: Mutex<Vec<bool>>,
    }

    impl Autostart for FakeAutostart {
        fn apply(&self, enabled: bool) -> Result<(), String> {
            self.applied.lock().unwrap().push(enabled);
            Ok(())
        }
    }

    #[test]
    fn launch_at_login_defaults_on_and_syncs_through_the_seam() {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.tailcloud").join("store.sqlite3")).unwrap();
        let fake = Arc::new(FakeAutostart::default());

        sync_autostart(&store, fake.as_ref()).unwrap();
        assert_eq!(*fake.applied.lock().unwrap(), vec![true]);

        store.set_launch_at_login(false).unwrap();
        sync_autostart(&store, fake.as_ref()).unwrap();
        assert_eq!(*fake.applied.lock().unwrap(), vec![true, false]);
    }
}
