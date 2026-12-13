//! Thin Tauri shell: window, hotkey, and OS glue. All logic lives in
//! `quickbar-core`.

mod commands;
mod executor;
mod platform;
mod providers;
mod tray;
mod window;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use quickbar_core::engine::Engine;
use quickbar_core::frecency::Usage;
use quickbar_core::settings::Settings;
use tauri::Manager;

/// Shared by every command and event handler.
pub struct AppState {
    pub engine: Arc<Engine>,
    pub settings_path: PathBuf,
    pub usage_path: PathBuf,
    /// The hotkey registered now; empty until one is.
    pub hotkey: Mutex<String>,
}

#[tauri::command]
fn core_version() -> String {
    quickbar_core::version().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(window::on_hotkey)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            core_version,
            commands::search,
            commands::execute,
            commands::hide_window,
            commands::resize_window,
        ])
        .on_window_event(window::on_event)
        .on_page_load(platform::shell::on_page_load)
        .setup(|app| {
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let usage_path = app.path().app_data_dir()?.join("usage.json");
            if let Err(e) = Settings::save_default_if_missing(&settings_path) {
                log::warn!("write default settings: {e}");
            }
            let (settings, warning) = Settings::load(&settings_path);
            let (usage, usage_warning) = Usage::load(&usage_path);
            for warning in warning.iter().chain(&usage_warning) {
                log::warn!("{warning}");
            }
            let mut engine = Engine::new(settings.clone());
            engine.set_usage(usage);
            providers::register(&mut engine, &settings, app.handle());
            app.manage(AppState {
                engine: Arc::new(engine),
                settings_path,
                usage_path,
                hotkey: Mutex::default(),
            });
            // A hotkey that cannot be registered falls back to the default.
            if window::set_hotkey(app.handle(), &settings.hotkey).is_err() {
                let _ = window::set_hotkey(app.handle(), &Settings::default().hotkey);
            }
            tray::init(app.handle(), &settings.hotkey, settings.launch_at_login);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running quickbar");
}
