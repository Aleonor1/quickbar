//! Performs an action the core decided on. Glue only: what runs comes from
//! the core's `Outcome` and `os::command_for`.

use quickbar_core::item::{Action, InternalCommand};
use quickbar_core::os::{command_for, CommandLine};
use quickbar_core::settings::Settings;
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

use crate::{platform, window, AppState};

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
        Action::System {
            command: quickbar_core::item::SystemCommand::Sleep,
        } => platform::power::sleep().map(|()| None),
        Action::System {
            command: quickbar_core::item::SystemCommand::EmptyRecycleBin,
        } => platform::power::empty_recycle_bin().map(|()| None),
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
            let hotkey = window::set_hotkey(app, &settings.hotkey);
            state.engine.set_settings(settings);
            let problems: Vec<String> = warning.into_iter().chain(hotkey.err()).collect();
            if problems.is_empty() {
                Ok(Some("Settings reloaded".into()))
            } else {
                Err(problems.join(" "))
            }
        }
        // Clipboard history arrives with QB-6, which clears it here.
        InternalCommand::ClearClipboardHistory => Ok(None),
    }
}
