//! Platform-independent core of quickbar.
//!
//! Every piece of logic that can run without Windows lives here, so it is
//! unit tested and measured by coverage on any machine. The `src-tauri`
//! crate only wires this core to the window, the hotkey, and the OS.

/// The product name shown in the UI and used for the app data folder.
pub const APP_NAME: &str = "quickbar";

/// Returns the version of the core crate, as built.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_the_package() {
        assert_eq!(version(), "0.1.0");
        assert_eq!(APP_NAME, "quickbar");
    }
}
