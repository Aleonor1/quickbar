//! The tray icon and its menu, launch at login, and the hotkey-conflict
//! notice. Glue only: what the settings file says and what the tooltip reads
//! come from `quickbar-core`.

use std::fs;
use std::io;
use std::path::Path;

use quickbar_core::settings::{hotkey_notice, tray_hotkey, tray_tooltip, with_launch_at_login};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
use tauri_plugin_opener::OpenerExt;

use crate::{platform, window, AppState};

const TRAY_ID: &str = "main";
const OPEN: &str = "open";
const LAUNCH_AT_LOGIN: &str = "launch-at-login";
const SETTINGS: &str = "settings";
const CHECK_UPDATES: &str = "check-updates";
const QUIT: &str = "quit";

/// Runs after the hotkey is registered: tray, autostart, window backdrop, and
/// the notice when another app holds the hotkey. Failures are logged and the
/// app keeps running.
pub fn init(app: &AppHandle, hotkey: &str, launch_at_login: bool) {
    if let Err(e) = apply_launch_at_login(app, launch_at_login) {
        log::warn!("launch at login: {e}");
    }
    if let Err(e) = build_tray(app, &tooltip(app, hotkey), launch_at_login) {
        log::warn!("tray: {e}");
    }
    platform::shell::apply_window_effect(app);
    if !app.global_shortcut().is_registered(hotkey) {
        let valid = hotkey.parse::<Shortcut>().is_ok();
        platform::shell::notify("quickbar", &hotkey_notice(hotkey, valid));
    }
}

/// Points the tray tooltip at the hotkey now in use, after a settings reload.
pub fn refresh_tooltip(app: &AppHandle, hotkey: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Err(e) = tray.set_tooltip(Some(tooltip(app, hotkey))) {
            log::warn!("tray tooltip: {e}");
        }
    }
}

/// The hotkey that opens the bar, else the configured `hotkey`.
fn tooltip(app: &AppHandle, hotkey: &str) -> String {
    let registered = app.state::<AppState>().hotkey.lock().unwrap().clone();
    tray_tooltip(tray_hotkey(&registered, hotkey))
}

fn build_tray(app: &AppHandle, tooltip: &str, launch_at_login: bool) -> tauri::Result<()> {
    let launch = CheckMenuItem::with_id(
        app,
        LAUNCH_AT_LOGIN,
        "Launch at login",
        true,
        launch_at_login,
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN, "Open quickbar", true, None::<&str>)?,
            &launch,
            &MenuItem::with_id(app, SETTINGS, "Open settings", true, None::<&str>)?,
            &MenuItem::with_id(app, CHECK_UPDATES, "Check for updates", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            OPEN => window::show(app),
            LAUNCH_AT_LOGIN => toggle_launch_at_login(app, &launch),
            SETTINGS => open_settings(app),
            CHECK_UPDATES => platform::update::check_from_tray(),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(drop)
}

/// Makes the OS autostart entry match `enabled`.
fn apply_launch_at_login(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else if manager.is_enabled().unwrap_or(false) {
        manager.disable()
    } else {
        Ok(())
    };
    result.map_err(|e| e.to_string())
}

/// The check item has already flipped: apply its state to the OS and save it.
/// When either step fails, the OS entry and the item go back to what they were.
fn toggle_launch_at_login(app: &AppHandle, item: &CheckMenuItem<tauri::Wry>) {
    let enabled = item.is_checked().unwrap_or(false);
    if let Err(e) = apply_launch_at_login(app, enabled) {
        log::warn!("toggle launch at login: {e}");
        restore_menu_item(item, enabled);
        return;
    }
    let saved = app
        .try_state::<AppState>()
        .ok_or_else(|| "no app state".to_string())
        .and_then(|state| {
            save_launch_at_login(&state.settings_path, enabled).map_err(|e| e.to_string())
        });
    if let Err(e) = saved {
        log::warn!("save launch at login: {e}");
        if let Err(e) = apply_launch_at_login(app, !enabled) {
            log::warn!("restore launch at login: {e}");
        }
        restore_menu_item(item, enabled);
    }
}

fn restore_menu_item(item: &CheckMenuItem<tauri::Wry>, enabled: bool) {
    if let Err(e) = item.set_checked(!enabled) {
        log::warn!("restore menu item: {e}");
    }
}

/// Writes `launchAtLogin` into `settings.json`, keeping the other keys. A file
/// that cannot be read is left alone.
fn save_launch_at_login(path: &Path, enabled: bool) -> io::Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    fs::write(path, with_launch_at_login(&text, enabled))
}

fn open_settings(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let path = state.settings_path.to_string_lossy().into_owned();
    if let Err(e) = app.opener().open_path(path, None::<&str>) {
        log::warn!("open settings: {e}");
    }
}
