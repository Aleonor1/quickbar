//! Platform-independent core of quickbar.
//!
//! Every piece of logic that can run without Windows lives here, so it is
//! unit tested and measured by coverage on any machine. The `src-tauri`
//! crate only wires this core to the window, the hotkey, and the OS.

pub mod apps;
pub mod calc;
pub mod clipboard;
pub mod commands;
pub mod engine;
pub mod everything;
pub mod files;
pub mod frecency;
pub mod hotkey;
pub mod icons;
pub mod item;
pub mod matcher;
pub mod os;
pub mod provider;
pub mod settings;
pub mod shell;
pub mod system;
pub mod text;
pub mod update;
pub mod web;
pub mod windows;

/// The product name shown in the UI and used for the app data folder.
pub const APP_NAME: &str = "quickbar";

/// Returns the version of the core crate, as built.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh, empty folder for one test.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quickbar-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn version_matches_the_package() {
        assert_eq!(version(), "0.2.0");
        assert_eq!(APP_NAME, "quickbar");
    }
}
