//! One registration line per provider. Shared file: each provider story adds
//! its own line here.

use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use quickbar_core::calc::CalcProvider;
use quickbar_core::commands::CommandsProvider;
use quickbar_core::engine::Engine;
use quickbar_core::settings::Settings;
use tauri::AppHandle;

use crate::platform;

pub fn register(engine: &mut Engine, settings: &Settings, app: &AppHandle) {
    // Not every provider needs these; taking them keeps this signature stable.
    let _ = (settings, app);
    engine.add_provider(Box::new(CommandsProvider::new()));
    crate::platform::clipboard::register(engine, settings, app);

    // Apps: the index fills in the background; the shell keeps a handle to it.
    let apps = Arc::new(AppsProvider::new());
    engine.add_provider(Box::new(apps.clone()));
    platform::apps::start(apps, app.clone());

    // QB-3 calculator
    engine.add_provider(Box::new(CalcProvider));
}
