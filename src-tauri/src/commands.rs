//! The Tauri commands the UI calls through `ui/src/ipc.ts`.

use std::time::{SystemTime, UNIX_EPOCH};

use quickbar_core::engine::Outcome;
use quickbar_core::item::ResultItem;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{executor, window, AppState};

/// What the UI does after an execute: `status` is "done", "confirm", or
/// "error"; `message` goes to the footer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    status: &'static str,
    message: Option<String>,
    keep_open: bool,
}

/// Runs off the main thread: a search over a large file index must not stall
/// the window or the hotkey. The UI and the engine both keep the latest one.
#[tauri::command(async)]
pub fn search(state: State<AppState>, query: String) -> Vec<ResultItem> {
    state.engine.search(&query)
}

/// Runs off the main thread: starting a process, the opener, and writing
/// `usage.json` must not stall the window or the hotkey.
#[tauri::command(async)]
pub fn execute(app: AppHandle, state: State<AppState>, id: String, alt: bool) -> ExecuteResult {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (status, message, keep_open) = match state.engine.execute(&id, alt, now) {
        Outcome::Confirm { message } => ("confirm", Some(message), true),
        Outcome::Unknown => (
            "error",
            Some("That result is gone. Search again.".into()),
            true,
        ),
        Outcome::Run { action, hide } => match executor::perform(&app, &state, &action) {
            Ok(message) => {
                if let Err(e) = state.engine.save_usage(&state.usage_path) {
                    log::warn!("save usage: {e}");
                }
                ("done", message, !hide)
            }
            Err(message) => {
                log::warn!(
                    "{}",
                    quickbar_core::clipboard::execute_log_line(&id, &message)
                );
                ("error", Some(message), true)
            }
        },
    };
    ExecuteResult {
        status,
        message,
        keep_open,
    }
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    window::hide(&app);
}

#[tauri::command]
pub fn resize_window(app: AppHandle, height: f64) {
    window::resize(&app, height);
}
