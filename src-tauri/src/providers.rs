//! One registration line per provider. Shared file: each provider story adds
//! its own line here.

use quickbar_core::calc::CalcProvider;
use quickbar_core::commands::CommandsProvider;
use quickbar_core::engine::Engine;
use quickbar_core::settings::Settings;
use tauri::AppHandle;

pub fn register(engine: &mut Engine, settings: &Settings, app: &AppHandle) {
    // Not every provider needs these; taking them keeps this signature stable.
    let _ = (settings, app);
    engine.add_provider(Box::new(CommandsProvider::new()));
    crate::platform::clipboard::register(engine, settings, app);

    // QB-3 calculator
    engine.add_provider(Box::new(CalcProvider));
}
