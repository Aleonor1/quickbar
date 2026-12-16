//! Windows shell glue for QB-7: the window backdrop and the tray balloon.
//! Each function has a no-op fallback so Linux builds and tests run.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Webview};

/// Set once a backdrop is applied, so the page can be told on every load.
static EFFECTS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Tells the page, once it has loaded, that the window has a native
/// backdrop: the stylesheet makes the panel translucent for it.
pub fn on_page_load(webview: &Webview, payload: &tauri::webview::PageLoadPayload<'_>) {
    if payload.event() == PageLoadEvent::Finished && EFFECTS_ACTIVE.load(Ordering::Relaxed) {
        let script = "document.documentElement.setAttribute('data-effects', 'on')";
        if let Err(e) = webview.eval(script) {
            log::warn!("mark window effects: {e}");
        }
    }
}

/// Applies mica (Windows 11) or acrylic (Windows 10) to the main window.
#[cfg(windows)]
pub fn apply_window_effect(app: &AppHandle) {
    use quickbar_core::shell::{window_effect_for, WindowEffect};
    use tauri::window::{Effect, EffectsBuilder};
    use tauri::Manager;

    let output = super::command("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "/v",
            "CurrentBuildNumber",
        ])
        .output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let Some(effect) = text.ok().and_then(|text| window_effect_for(&text)) else {
        return;
    };
    let effect = match effect {
        WindowEffect::Mica => Effect::Mica,
        WindowEffect::Acrylic => Effect::Acrylic,
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.set_effects(EffectsBuilder::new().effect(effect).build()) {
        Ok(()) => EFFECTS_ACTIVE.store(true, Ordering::Relaxed),
        Err(e) => log::warn!("window effect: {e}"),
    }
}

/// Applies mica (Windows 11) or acrylic (Windows 10) to the main window.
#[cfg(not(windows))]
pub fn apply_window_effect(_app: &AppHandle) {}

/// Shows `text` as a balloon from a temporary tray icon, with a warning icon.
#[cfg(windows)]
pub fn notify(title: &str, text: &str) {
    balloon(title, text, "Warning");
}

/// Shows `text` as a balloon with an information icon: the update messages.
#[cfg(windows)]
pub fn notify_info(title: &str, text: &str) {
    balloon(title, text, "Info");
}

/// `icon` is a `ToolTipIcon` name: "Warning" or "Info".
#[cfg(windows)]
fn balloon(title: &str, text: &str, icon: &str) {
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
        $i = $env:QB_NOTIFY_ICON; \
        $n = New-Object System.Windows.Forms.NotifyIcon; \
        $n.Icon = if ($i -eq 'Info') { [System.Drawing.SystemIcons]::Information } \
        else { [System.Drawing.SystemIcons]::Warning }; $n.Visible = $true; \
        $n.ShowBalloonTip(8000, $env:QB_NOTIFY_TITLE, $env:QB_NOTIFY_TEXT, \
        [System.Windows.Forms.ToolTipIcon]$i); Start-Sleep -Seconds 9; $n.Dispose()";
    let started = super::command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            SCRIPT,
        ])
        .env("QB_NOTIFY_TITLE", title)
        .env("QB_NOTIFY_TEXT", text)
        .env("QB_NOTIFY_ICON", icon)
        .spawn();
    if let Err(e) = started {
        log::warn!("notification: {e}");
    }
}

/// Shows `text` as a balloon from a temporary tray icon (Windows only).
#[cfg(not(windows))]
pub fn notify(_title: &str, _text: &str) {}

/// Shows `text` as a balloon with an information icon (Windows only).
#[cfg(not(windows))]
pub fn notify_info(_title: &str, _text: &str) {}
