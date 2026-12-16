//! Performs an action the core decided on. Glue only: what runs comes from
//! the core's `Outcome` and `os::command_for`.

use quickbar_core::hotkey;
use quickbar_core::item::{Action, InternalCommand};
use quickbar_core::os::{command_for, CommandLine};
use quickbar_core::settings::Settings;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

use crate::{platform, tray, window, AppState};

/// Performs `action`: `Ok` with an optional message for the footer, or `Err`
/// with the message to show.
pub fn perform(
    app: &AppHandle,
    state: &AppState,
    action: &Action,
) -> Result<Option<String>, String> {
    if let Some(line) = command_for(action) {
        return spawn(&line).map(|()| None);
    }
    match action {
        Action::Open { target } => open(app, target),
        Action::CopyText { text } => app
            .clipboard()
            .write_text(text.as_str())
            .map(|()| None)
            .map_err(|e| format!("Could not copy: {e}")),
        Action::Internal { command } => internal(app, state, *command),
        // Sleeping returns only after the PC wakes, so it runs after a short
        // delay on its own thread: the bar hides first and is gone at wake.
        Action::System {
            command: quickbar_core::item::SystemCommand::Sleep,
        } => {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                if let Err(e) = platform::power::sleep() {
                    log::error!("{e}");
                }
            });
            Ok(None)
        }
        Action::System {
            command: quickbar_core::item::SystemCommand::EmptyRecycleBin,
        } => platform::power::empty_recycle_bin().map(|()| None),
        // Before the bar hides: quickbar is still the foreground process.
        Action::SwitchWindow { handle } => platform::windows::switch_to(*handle).map(|()| None),
        // The other system commands and the launch and reveal actions have a
        // command line, handled above.
        _ => Err("Not supported on this system".into()),
    }
}

fn spawn(line: &CommandLine) -> Result<(), String> {
    platform::command(&line.program)
        .args(&line.args)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not start {}: {e}", line.program))
}

fn open(app: &AppHandle, target: &str) -> Result<Option<String>, String> {
    app.opener()
        .open_path(target, None::<&str>)
        .map(|()| None)
        .map_err(|e| format!("Could not open {target}: {e}"))
}

fn internal(
    app: &AppHandle,
    state: &AppState,
    command: InternalCommand,
) -> Result<Option<String>, String> {
    match command {
        InternalCommand::Quit => {
            app.exit(0);
            Ok(None)
        }
        InternalCommand::OpenSettings => open(app, &state.settings_path.to_string_lossy()),
        InternalCommand::ReloadSettings => {
            let (settings, warning) = Settings::load(&state.settings_path);
            if let Some(warning) = &warning {
                log::warn!("{warning}");
            }
            let registered = window::set_hotkey(app, &settings.hotkey);
            tray::refresh_tooltip(app, &settings.hotkey);
            state.engine.set_settings(settings);
            hotkey::reload_result(warning, registered).map(Some)
        }
        InternalCommand::ClearClipboardHistory => {
            platform::clipboard::clear_history(app);
            Ok(None)
        }
        InternalCommand::CheckForUpdates => platform::update::check_now().map(Some),
    }
}
