//! The user's `settings.json`: every key optional, defaults for the rest.

use std::fs;
use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: String,
    pub max_results: usize,
    pub web_search_name: String,
    pub web_search_url: String,
    /// Empty means Desktop, Documents, and Downloads of the current user.
    pub file_roots: Vec<String>,
    pub file_excludes: Vec<String>,
    pub file_max_entries: usize,
    /// Ask Everything for whole-disk file results while it runs (QB-21).
    pub use_everything: bool,
    pub clipboard_history_size: usize,
    /// How many of the newest copies the empty bar lists; 0 lists none.
    pub clipboard_on_empty_bar: usize,
    pub launch_at_login: bool,
    pub hide_on_blur: bool,
    /// Check GitHub Releases at start and daily, and install a newer version.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: "Alt+Space".into(),
            max_results: 8,
            web_search_name: "Google".into(),
            web_search_url: "https://www.google.com/search?q={query}".into(),
            file_roots: Vec::new(),
            file_excludes: ["node_modules", ".git", "$RECYCLE.BIN", "AppData", ".cache"]
                .map(String::from)
                .to_vec(),
            file_max_entries: 200_000,
            use_everything: true,
            clipboard_history_size: 50,
            clipboard_on_empty_bar: 10,
            launch_at_login: true,
            hide_on_blur: true,
            auto_update: true,
        }
    }
}

impl Settings {
    /// Reads `path`. A missing file gives the defaults; an unreadable or
    /// invalid one gives the defaults plus a warning for the log.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        load_json(path)
    }

    /// Writes the defaults to `path` when no file is there yet.
    pub fn save_default_if_missing(path: &Path) -> io::Result<()> {
        if path.exists() {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(&Settings::default()).map_err(io::Error::other)?;
        fs::write(path, text)
    }
}

/// Sets `launchAtLogin` in the settings document `text`, keeping every other
/// key, unknown ones included. Text that is not a JSON object gives a fresh
/// default document with the value set.
pub fn with_launch_at_login(text: &str, enabled: bool) -> String {
    let parsed = serde_json::from_str(text.trim_start_matches('\u{feff}'));
    let mut doc = match parsed {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::json!(Settings::default())
            .as_object()
            .cloned()
            .unwrap_or_default(),
    };
    doc.insert("launchAtLogin".into(), enabled.into());
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// The tray icon tooltip for the configured `hotkey`.
pub fn tray_tooltip(hotkey: &str) -> String {
    format!("quickbar ({hotkey})")
}

/// The notification text when `hotkey` is not active: `valid` says the
/// hotkey parses, so another app must hold it.
pub fn hotkey_notice(hotkey: &str, valid: bool) -> String {
    if valid {
        format!("{hotkey} is in use by another app. Change it in settings.")
    } else {
        format!("{hotkey} is not a valid hotkey. Change it in settings.")
    }
}

/// The hotkey the tray names: the registered one, else the configured one
/// (nothing is registered when the configured hotkey is taken).
pub fn tray_hotkey<'a>(registered: &'a str, configured: &'a str) -> &'a str {
    if registered.is_empty() {
        configured
    } else {
        registered
    }
}

/// Reads a JSON file: the default when it is missing, the default plus a
/// warning for the log when it cannot be read or parsed.
pub(crate) fn load_json<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>) {
    let parsed = match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (T::default(), None),
        Err(e) => Err(e.to_string()),
        // Notepad can save a byte order mark, which JSON does not allow.
        Ok(text) => {
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
        }
    };
    match parsed {
        Ok(value) => (value, None),
        Err(e) => (
            T::default(),
            Some(format!("{} ignored, using defaults: {e}", path.display())),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::temp_dir;
    use std::fs;

    #[test]
    fn defaults_match_the_design() {
        let settings = Settings::default();
        assert_eq!(settings.hotkey, "Alt+Space");
        assert_eq!(settings.max_results, 8);
        assert_eq!(settings.web_search_name, "Google");
        assert_eq!(
            settings.web_search_url,
            "https://www.google.com/search?q={query}"
        );
        assert!(settings.file_roots.is_empty());
        assert_eq!(
            settings.file_excludes,
            ["node_modules", ".git", "$RECYCLE.BIN", "AppData", ".cache"]
        );
        assert_eq!(settings.file_max_entries, 200_000);
        assert!(settings.use_everything);
        assert_eq!(settings.clipboard_history_size, 50);
        assert_eq!(settings.clipboard_on_empty_bar, 10);
        assert!(settings.launch_at_login);
        assert!(settings.hide_on_blur);
        assert!(settings.auto_update);
    }

    #[test]
    fn auto_update_reads_false() {
        let path = temp_dir("settings-auto-update").join("settings.json");
        fs::write(&path, r#"{ "autoUpdate": false }"#).unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(warning, None);
        assert_eq!(
            settings,
            Settings {
                auto_update: false,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let path = temp_dir("settings-missing").join("settings.json");
        assert_eq!(Settings::load(&path), (Settings::default(), None));
    }

    #[test]
    fn invalid_json_gives_the_defaults_and_a_warning() {
        let path = temp_dir("settings-invalid").join("settings.json");
        fs::write(&path, "{ \"maxResults\": ").unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert!(warning.unwrap().contains("settings.json"));
    }

    #[test]
    fn an_unreadable_file_gives_the_defaults_and_a_warning() {
        let dir = temp_dir("settings-unreadable");
        let (settings, warning) = Settings::load(&dir);
        assert_eq!(settings, Settings::default());
        assert!(warning.is_some());
    }

    #[test]
    fn a_partial_file_is_merged_over_the_defaults() {
        let path = temp_dir("settings-partial").join("settings.json");
        fs::write(&path, r#"{ "maxResults": 5, "unknownKey": true }"#).unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(warning, None);
        assert_eq!(
            settings,
            Settings {
                max_results: 5,
                ..Settings::default()
            }
        );
    }

    // QB-18 criterion 4.
    #[test]
    fn clipboard_on_empty_bar_reads_a_count_and_falls_back_on_a_string() {
        let path = temp_dir("settings-empty-bar").join("settings.json");
        for n in [0, 25] {
            fs::write(&path, format!(r#"{{ "clipboardOnEmptyBar": {n} }}"#)).unwrap();
            let (settings, warning) = Settings::load(&path);
            assert_eq!(warning, None);
            assert_eq!(
                settings,
                Settings {
                    clipboard_on_empty_bar: n,
                    ..Settings::default()
                }
            );
        }
        fs::write(
            &path,
            r#"{ "clipboardOnEmptyBar": "ten", "maxResults": 5 }"#,
        )
        .unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert!(warning.unwrap().contains("settings.json"));
    }

    // QB-21: whole-disk search through Everything, on unless turned off.
    #[test]
    fn use_everything_reads_false() {
        let path = temp_dir("settings-use-everything").join("settings.json");
        fs::write(&path, r#"{ "useEverything": false }"#).unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(warning, None);
        assert_eq!(
            settings,
            Settings {
                use_everything: false,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn a_byte_order_mark_is_ignored() {
        let path = temp_dir("settings-bom").join("settings.json");
        fs::write(&path, "\u{feff}{ \"maxResults\": 5 }").unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(warning, None);
        assert_eq!(settings.max_results, 5);
    }

    #[test]
    fn writes_the_defaults_only_when_the_file_is_missing() {
        let path = temp_dir("settings-first-run")
            .join("config")
            .join("settings.json");
        Settings::save_default_if_missing(&path).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["hotkey"], "Alt+Space");
        assert_eq!(written["hideOnBlur"], true);
        assert_eq!(Settings::load(&path), (Settings::default(), None));

        fs::write(&path, r#"{ "maxResults": 3 }"#).unwrap();
        Settings::save_default_if_missing(&path).unwrap();
        assert_eq!(Settings::load(&path).0.max_results, 3);
    }

    #[test]
    fn reports_a_settings_path_it_cannot_create() {
        let file = temp_dir("settings-blocked").join("file");
        fs::write(&file, "").unwrap();
        assert!(Settings::save_default_if_missing(&file.join("settings.json")).is_err());
        assert!(Settings::save_default_if_missing(Path::new("")).is_err());
    }

    #[test]
    fn launch_at_login_is_set_and_every_other_key_is_kept() {
        let text = with_launch_at_login(r#"{"maxResults":5,"custom":1}"#, false);
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["launchAtLogin"], false);
        assert_eq!(doc["maxResults"], 5);
        assert_eq!(doc["custom"], 1);
        assert_eq!(doc.as_object().unwrap().len(), 3);
    }

    #[test]
    fn launch_at_login_replaces_an_existing_value() {
        let text = with_launch_at_login(r#"{"launchAtLogin":false,"hotkey":"Ctrl+K"}"#, true);
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["launchAtLogin"], true);
        assert_eq!(doc["hotkey"], "Ctrl+K");
    }

    #[test]
    fn launch_at_login_on_a_byte_order_mark_keeps_the_keys() {
        let text = with_launch_at_login("\u{feff}{\"custom\":1}", false);
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["custom"], 1);
        assert_eq!(doc["launchAtLogin"], false);
    }

    #[test]
    fn launch_at_login_on_invalid_json_gives_a_default_document() {
        for bad in ["{ \"maxResults\": ", "", "[1, 2]", "null"] {
            let text = with_launch_at_login(bad, false);
            let (settings, warning) = {
                let path = temp_dir("settings-fresh").join("settings.json");
                fs::write(&path, &text).unwrap();
                Settings::load(&path)
            };
            assert_eq!(warning, None, "{bad}");
            let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(doc["hotkey"], "Alt+Space", "{bad}");
            assert_eq!(doc["maxResults"], 8, "{bad}");
            assert_eq!(doc["launchAtLogin"], false, "{bad}");
            assert_eq!(
                settings,
                Settings {
                    launch_at_login: false,
                    ..Settings::default()
                },
                "{bad}"
            );
        }
    }

    #[test]
    fn the_tray_tooltip_names_the_hotkey() {
        assert_eq!(tray_tooltip("Alt+Space"), "quickbar (Alt+Space)");
        assert_eq!(tray_tooltip("Ctrl+Alt+Q"), "quickbar (Ctrl+Alt+Q)");
    }

    #[test]
    fn a_hotkey_that_failed_to_register_is_reported_as_in_use() {
        assert_eq!(
            hotkey_notice("Alt+Space", true),
            "Alt+Space is in use by another app. Change it in settings."
        );
    }

    #[test]
    fn a_hotkey_that_does_not_parse_is_reported_as_invalid() {
        assert_eq!(
            hotkey_notice("Ctrl+Nope", false),
            "Ctrl+Nope is not a valid hotkey. Change it in settings."
        );
    }

    #[test]
    fn the_tray_shows_the_registered_hotkey_or_else_the_configured_one() {
        assert_eq!(tray_hotkey("Ctrl+K", "Alt+Space"), "Ctrl+K");
        assert_eq!(tray_hotkey("", "Alt+Space"), "Alt+Space");
    }

    #[test]
    fn a_toggle_keeps_the_order_of_the_keys() {
        let text = with_launch_at_login(
            r#"{"zeta":1,"hotkey":"Ctrl+K","alpha":2,"launchAtLogin":true}"#,
            false,
        );
        let keys: Vec<String> =
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text)
                .unwrap()
                .keys()
                .cloned()
                .collect();
        assert_eq!(keys, ["zeta", "hotkey", "alpha", "launchAtLogin"]);
    }
}
