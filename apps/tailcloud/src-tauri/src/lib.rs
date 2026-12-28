//! TailCloud desktop app shell.
//!
//! The UI is React in the system webview; the Rust side will host the
//! `tailcloud-core` services in-process as later tickets add them.

/// Starts the TailCloud desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running TailCloud");
}
