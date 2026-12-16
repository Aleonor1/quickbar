//! One registration line per provider. Shared file: each provider story adds
//! its own line here.

use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use quickbar_core::calc::CalcProvider;
use quickbar_core::commands::CommandsProvider;
use quickbar_core::engine::Engine;
use quickbar_core::everything::EverythingProvider;
use quickbar_core::files::FileProvider;
use quickbar_core::icons::IconStore;
use quickbar_core::settings::Settings;
use quickbar_core::system::SystemProvider;
use quickbar_core::web::WebProvider;
use quickbar_core::windows::WindowsProvider;
use tauri::{AppHandle, Manager};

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
    // QB-15: icons cached in %LOCALAPPDATA%\dev.quickbar.app\icons.
    let icon_dir = app.path().app_local_data_dir().ok();
    let icons = Arc::new(IconStore::new(icon_dir.map(|dir| dir.join("icons"))));
    let apps = Arc::new(AppsProvider::with_icons(icons.clone()));
    engine.add_provider(Box::new(apps.clone()));
    // QB-19: open windows, snapshotted on a thread of their own at every show.
    // QB-20: their rows carry the icon of their program, read by the icon thread above.
    let windows = Arc::new(WindowsProvider::with_icons(
        std::process::id(),
        icons.clone(),
    ));
    engine.add_provider(Box::new(windows.clone()));
    let icon_work = platform::icons::start(apps.clone(), windows.clone(), icons, app.clone());
    platform::apps::start(apps, icon_work.clone(), app.clone());
    platform::windows::start(windows, icon_work, app);

    // Files: the shell keeps a handle for the background indexer.
    let files = Arc::new(FileProvider::new(
        Box::new(files_watch::now),
        dirs::home_dir(),
    ));
    engine.add_provider(Box::new(files.clone()));
    files_watch::start(files, settings, app.clone());

    // QB-21: files anywhere on the PC from Everything, after the own index.
    if settings.use_everything {
        let everything = Arc::new(EverythingProvider::new(
            files_watch::roots(settings),
            Box::new(files_watch::now),
            dirs::home_dir(),
        ));
        engine.add_provider(Box::new(everything.clone()));
        platform::everything::start(everything, settings, app);
    }

    // QB-3 calculator
    engine.add_provider(Box::new(CalcProvider));
}
