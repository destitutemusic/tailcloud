//! Desktop smoke-test bridge.
//!
//! When `TAILCLOUD_SMOKE_OUT` is set in a debug build, the app polls its
//! webview until the rendered page text contains `TAILCLOUD_SMOKE_EXPECT`,
//! writes `{ ok, text, expect }` there and exits 0 (or 1 after a timeout).
//! The report command only stores text in memory; file writing happens in
//! the debug-only polling thread.

use std::path::Path;
use std::sync::Mutex;

use tauri::State;

#[derive(Default)]
pub struct SmokeState {
    text: Mutex<Option<String>>,
}

#[tauri::command]
pub fn smoke_report(text: String, state: State<'_, SmokeState>) {
    if let Ok(mut guard) = state.text.lock() {
        *guard = Some(text);
    }
}

/// Starts the smoke polling thread in debug builds when `TAILCLOUD_SMOKE_OUT` is set.
pub fn start(app: &tauri::AppHandle) {
    #[cfg(debug_assertions)]
    {
        use std::path::PathBuf;
        use std::time::{Duration, Instant};

        use tauri::Manager;

        let Some(out_path) = std::env::var_os("TAILCLOUD_SMOKE_OUT").map(PathBuf::from) else {
            return;
        };
        let expect = std::env::var("TAILCLOUD_SMOKE_EXPECT").unwrap_or_default();
        let app_handle = app.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let mut latest = String::new();
            loop {
                if let Some(window) = app_handle.get_webview_window("main") {
                    let js = "if (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) { window.__TAURI_INTERNALS__.invoke('smoke_report', { text: document.body.innerText }).catch(function () {}); }";
                    let _ = window.eval(js);
                }
                std::thread::sleep(Duration::from_millis(250));
                if let Ok(guard) = app_handle.state::<SmokeState>().text.lock() {
                    if let Some(text) = guard.as_ref() {
                        latest = text.clone();
                    }
                }
                if !expect.is_empty() && latest.contains(&expect) {
                    write_result(&out_path, true, &latest, &expect);
                    app_handle.exit(0);
                    return;
                }
                if started.elapsed() > Duration::from_secs(45) {
                    write_result(&out_path, false, &latest, &expect);
                    app_handle.exit(1);
                    return;
                }
            }
        });
    }
    #[cfg(not(debug_assertions))]
    let _ = app;
}

#[cfg(debug_assertions)]
fn write_result(path: &Path, ok: bool, text: &str, expect: &str) {
    let payload = serde_json::json!({
        "ok": ok,
        "text": text,
        "expect": expect,
    });
    let _ = std::fs::write(path, payload.to_string());
}
