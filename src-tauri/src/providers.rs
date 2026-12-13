//! One registration line per provider. Shared file: each provider story adds
//! its own line here.

use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use quickbar_core::calc::CalcProvider;
use quickbar_core::commands::CommandsProvider;
use quickbar_core::engine::Engine;
use quickbar_core::files::FileProvider;
use quickbar_core::settings::Settings;
use quickbar_core::system::SystemProvider;
use quickbar_core::web::WebProvider;
use tauri::AppHandle;

use crate::files_watch;
use crate::platform;

pub fn register(engine: &mut Engine, settings: &Settings, app: &AppHandle) {
    // Not every provider needs these; taking them keeps this signature stable.
    let _ = (settings, app);
    engine.add_provider(Box::new(CommandsProvider::new()));
    // QB-4: system commands, and the web search fallback.
    engine.add_provider(Box::new(SystemProvider::new()));
    engine.add_provider(Box::new(WebProvider::new(
        &settings.web_search_name,
        &settings.web_search_url,
    )));
    crate::platform::clipboard::register(engine, settings, app);

    // Apps: the index fills in the background; the shell keeps a handle to it.
    let apps = Arc::new(AppsProvider::new());
    engine.add_provider(Box::new(apps.clone()));
    platform::apps::start(apps, app.clone());

    // Files: the shell keeps a handle for the background indexer.
    let files = Arc::new(FileProvider::new(
        Box::new(files_watch::now),
        dirs::home_dir(),
    ));
    engine.add_provider(Box::new(files.clone()));
    files_watch::start(files, settings, app.clone());

    // QB-3 calculator
    engine.add_provider(Box::new(CalcProvider));
}
