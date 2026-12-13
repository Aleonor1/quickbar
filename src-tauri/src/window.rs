//! Showing, placing, and hiding the resident window. Glue only: the window is
//! created hidden from the config and is never destroyed.

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::AppState;

/// Emitted on every show; the UI clears and focuses its input.
pub const SHOWN_EVENT: &str = "quickbar://shown";

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn warn<T>(result: tauri::Result<T>, what: &str) {
    if let Err(e) = result {
        log::warn!("{what}: {e}");
    }
}

/// Replaces any registered hotkey with `hotkey` (e.g. "Alt+Space").
pub fn register_hotkey(app: &AppHandle, hotkey: &str) {
    let shortcuts = app.global_shortcut();
    if let Err(e) = shortcuts.unregister_all() {
        log::warn!("unregister hotkeys: {e}");
    }
    if let Err(e) = shortcuts.register(hotkey) {
        log::warn!("hotkey {hotkey} not registered: {e}");
    }
}

pub fn on_hotkey(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state == ShortcutState::Pressed {
        toggle(app);
    }
}

pub fn toggle(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide(app);
    } else {
        show(app);
    }
}

/// Shows the window on the monitor under the cursor, centred horizontally at
/// a quarter of its height, focused. No I/O: the UI asks for its results.
pub fn show(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    warn(place(&window), "place window");
    warn(window.show(), "show window");
    warn(window.set_focus(), "focus window");
    warn(app.emit(SHOWN_EVENT, ()), "emit shown");
}

fn place(window: &WebviewWindow) -> tauri::Result<()> {
    let cursor = window.cursor_position()?;
    let monitor = match window.monitor_from_point(cursor.x, cursor.y)? {
        Some(monitor) => monitor,
        None => match window.primary_monitor()? {
            Some(monitor) => monitor,
            None => return Ok(()),
        },
    };
    let area = monitor.work_area();
    let width = window.outer_size()?.width as i32;
    let x = area.position.x + (area.size.width as i32 - width) / 2;
    let y = area.position.y + area.size.height as i32 / 4;
    window.set_position(PhysicalPosition::new(x, y))
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        warn(window.hide(), "hide window");
    }
}

/// Sets the window height in logical pixels, keeping its width.
pub fn resize(app: &AppHandle, height: f64) {
    let Some(window) = main_window(app) else {
        return;
    };
    let size = window
        .scale_factor()
        .and_then(|scale| Ok(window.inner_size()?.to_logical::<f64>(scale)));
    match size {
        Ok(size) => warn(
            window.set_size(LogicalSize::new(size.width, height)),
            "resize window",
        ),
        Err(e) => log::warn!("read window size: {e}"),
    }
}

/// Hides the window when it loses focus and `hideOnBlur` is set.
pub fn on_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::Focused(false) = event {
        let hide_on_blur = window
            .try_state::<AppState>()
            .is_some_and(|state| state.engine.settings().hide_on_blur);
        if hide_on_blur {
            warn(window.hide(), "hide window on blur");
        }
    }
}
