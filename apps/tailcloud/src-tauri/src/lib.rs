//! TailCloud app entry.
//!
//! Desktop builds include the Host surface (`desktop` module: local store,
//! 47800 Host service, link server, Funnel, Tailscale CLI and tray). Mobile
//! builds compile the Host out and run the Client-only shell (`mobile`
//! module: 47800 hello listener, Taildrive WebDAV and Link Requests).

#[cfg(desktop)]
mod desktop;
#[cfg(mobile)]
mod mobile;
#[cfg(desktop)]
mod platform;
#[cfg(desktop)]
mod smoke;
#[cfg(desktop)]
mod updater;

#[cfg(desktop)]
pub use desktop::{quit_app, AppState};

/// Starts the TailCloud app for the compiled platform.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(desktop)]
    desktop::run();
    #[cfg(mobile)]
    mobile::run();
}
