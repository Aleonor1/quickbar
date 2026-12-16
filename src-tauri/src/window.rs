//! Showing, placing, and hiding the resident window. Glue only: the window is
//! created hidden from the config and is never destroyed.

use quickbar_core::hotkey::{self, Hotkeys};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent,
    Wry,
};
use tauri_plugin_global_shortcut::{
    GlobalShortcut, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::AppState;

/// Emitted on every show; the UI clears and focuses its input.
pub const SHOWN_EVENT: &str = "quickbar://shown";
/// Emitted on every hide; the UI stops searching on index updates until the
/// next show.
pub const HIDDEN_EVENT: &str = "quickbar://hidden";

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn warn<T>(result: tauri::Result<T>, what: &str) {
    if let Err(e) = result {
        log::warn!("{what}: {e}");
    }
}

/// The plugin's global shortcuts behind the core's [`Hotkeys`] trait.
struct PluginHotkeys<'a>(&'a GlobalShortcut<Wry>);

impl Hotkeys for PluginHotkeys<'_> {
    fn register(&self, hotkey: &str) -> Result<(), String> {
        self.0.register(hotkey).map_err(|e| e.to_string())
    }

    fn unregister(&self, hotkey: &str) {
        if let Err(e) = self.0.unregister(hotkey) {
            log::warn!("unregister hotkey {hotkey}: {e}");
        }
    }

    fn is_registered(&self, hotkey: &str) -> bool {
        self.0.is_registered(hotkey)
    }
}

/// Registers `hotkey` (e.g. "Alt+Space") at startup, or the default hotkey
/// when it cannot be registered (`hotkey::start`); a failure is logged.
pub fn register_hotkey(app: &AppHandle, hotkey: &str) {
    let state = app.state::<AppState>();
    let mut current = state.hotkey.lock().unwrap();
    if let Err(message) = hotkey::start(&PluginHotkeys(app.global_shortcut()), &mut current, hotkey)
    {
        log::warn!("{message}");
    }
}

/// Makes `hotkey` the shortcut that toggles the bar, keeping the current one
/// when it cannot be registered (`hotkey::set`); a failure is logged.
pub fn set_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut current = state.hotkey.lock().unwrap();
    hotkey::set(&PluginHotkeys(app.global_shortcut()), &mut current, hotkey)
        .inspect_err(|message| log::warn!("{message}"))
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
    crate::platform::windows::request_snapshot(app);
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
        warn(app.emit(HIDDEN_EVENT, ()), "emit hidden");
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

/// Hides the window instead of closing it (Alt+F4), and when it loses focus
/// with `hideOnBlur` set.
pub fn on_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            warn(window.hide(), "hide window on close");
            warn(window.emit(HIDDEN_EVENT, ()), "emit hidden");
        }
        WindowEvent::Focused(false) => {
            let hide_on_blur = window
                .try_state::<AppState>()
                .is_some_and(|state| state.engine.settings().hide_on_blur);
            if hide_on_blur {
                warn(window.hide(), "hide window on blur");
                warn(window.emit(HIDDEN_EVENT, ()), "emit hidden");
            }
        }
        _ => {}
    }
}
