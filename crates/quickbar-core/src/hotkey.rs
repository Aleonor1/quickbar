//! Which global hotkey opens the bar. The shell implements [`Hotkeys`] over
//! the OS; every decision about which hotkey is active lives here.

use crate::settings::Settings;

/// The global shortcuts this app has registered with the OS.
pub trait Hotkeys {
    fn register(&self, hotkey: &str) -> Result<(), String>;
    /// Failures are the implementation's to log: the new hotkey already works.
    fn unregister(&self, hotkey: &str);
    fn is_registered(&self, hotkey: &str) -> bool;
}

/// Makes `wanted` the hotkey that opens the bar. `current` is the one that
/// opens it now (empty for none) and becomes `wanted` on success. `wanted` is
/// registered before `current` is dropped, so when it cannot be registered (a
/// typo, taken by another app) `current` keeps working and the error says so.
pub fn set(keys: &dyn Hotkeys, current: &mut String, wanted: &str) -> Result<(), String> {
    // The same keys, perhaps spelled differently: dropping `current` would
    // drop `wanted` too.
    if current == wanted || keys.is_registered(wanted) {
        *current = wanted.to_string();
        return Ok(());
    }
    if let Err(e) = keys.register(wanted) {
        let mut message = format!("Hotkey {wanted} not registered: {e}.");
        if !current.is_empty() {
            message.push_str(&format!(" {current} still opens quickbar."));
        }
        return Err(message);
    }
    if !current.is_empty() {
        keys.unregister(current);
    }
    *current = wanted.to_string();
    Ok(())
}

/// Registers `wanted` at startup, or the default hotkey when `wanted` cannot
/// be registered. The error is for the log.
pub fn start(keys: &dyn Hotkeys, current: &mut String, wanted: &str) -> Result<(), String> {
    let Err(first) = set(keys, current, wanted) else {
        return Ok(());
    };
    let default = Settings::default().hotkey;
    if wanted == default {
        return Err(first);
    }
    match set(keys, current, &default) {
        Ok(()) => Err(format!("{first} {default} opens quickbar instead.")),
        Err(second) => Err(format!("{first} {second}")),
    }
}

/// What a settings reload reports in the footer: "Settings reloaded", or
/// every problem found (the file's warning, then the hotkey's).
pub fn reload_result(
    warning: Option<String>,
    hotkey: Result<(), String>,
) -> Result<String, String> {
    let problems: Vec<String> = warning.into_iter().chain(hotkey.err()).collect();
    if problems.is_empty() {
        Ok("Settings reloaded".into())
    } else {
        Err(problems.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records every call; refuses the hotkeys in `refused`. Like the OS, it
    /// matches a hotkey whatever its letter case.
    #[derive(Default)]
    struct Fake {
        refused: Vec<&'static str>,
        registered: RefCell<Vec<String>>,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn refusing(refused: &[&'static str]) -> Self {
            Fake {
                refused: refused.to_vec(),
                ..Fake::default()
            }
        }

        fn with(registered: &str) -> Self {
            let fake = Fake::default();
            fake.registered.borrow_mut().push(registered.into());
            fake
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Hotkeys for Fake {
        fn register(&self, hotkey: &str) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("register {hotkey}"));
            if self.refused.contains(&hotkey) {
                return Err("refused".into());
            }
            self.registered.borrow_mut().push(hotkey.into());
            Ok(())
        }

        fn unregister(&self, hotkey: &str) {
            self.calls.borrow_mut().push(format!("unregister {hotkey}"));
            self.registered
                .borrow_mut()
                .retain(|r| !r.eq_ignore_ascii_case(hotkey));
        }

        fn is_registered(&self, hotkey: &str) -> bool {
            self.registered
                .borrow()
                .iter()
                .any(|r| r.eq_ignore_ascii_case(hotkey))
        }
    }

    #[test]
    fn registers_the_new_hotkey_before_dropping_the_old() {
        let keys = Fake::with("Alt+Space");
        let mut current = String::from("Alt+Space");
        assert_eq!(set(&keys, &mut current, "Ctrl+Alt+Q"), Ok(()));
        assert_eq!(current, "Ctrl+Alt+Q");
        assert_eq!(
            keys.calls(),
            ["register Ctrl+Alt+Q", "unregister Alt+Space"]
        );
    }

    #[test]
    fn a_hotkey_that_cannot_be_registered_keeps_the_current_one() {
        let keys = Fake {
            refused: vec!["Ctrl+Nope"],
            ..Fake::with("Alt+Space")
        };
        let mut current = String::from("Alt+Space");
        assert_eq!(
            set(&keys, &mut current, "Ctrl+Nope"),
            Err("Hotkey Ctrl+Nope not registered: refused. Alt+Space still opens quickbar.".into())
        );
        assert_eq!(current, "Alt+Space");
        assert_eq!(keys.calls(), ["register Ctrl+Nope"]);
        assert!(keys.is_registered("Alt+Space"));
    }

    #[test]
    fn with_no_current_hotkey_the_error_names_none() {
        let keys = Fake::refusing(&["Ctrl+Nope"]);
        let mut current = String::new();
        assert_eq!(
            set(&keys, &mut current, "Ctrl+Nope"),
            Err("Hotkey Ctrl+Nope not registered: refused.".into())
        );
        assert_eq!(current, "");
    }

    #[test]
    fn the_hotkey_already_active_is_not_registered_again() {
        let keys = Fake::with("Alt+Space");
        let mut current = String::from("Alt+Space");
        assert_eq!(set(&keys, &mut current, "Alt+Space"), Ok(()));
        // Another spelling of the same keys: dropping the old spelling would
        // drop the new one too.
        assert_eq!(set(&keys, &mut current, "alt+space"), Ok(()));
        assert_eq!(current, "alt+space");
        assert!(keys.calls().is_empty());
        assert!(keys.is_registered("Alt+Space"));
    }

    #[test]
    fn startup_registers_the_hotkey_from_the_settings() {
        let keys = Fake::default();
        let mut current = String::new();
        assert_eq!(start(&keys, &mut current, "Ctrl+Alt+Q"), Ok(()));
        assert_eq!(current, "Ctrl+Alt+Q");
        assert_eq!(keys.calls(), ["register Ctrl+Alt+Q"]);
    }

    #[test]
    fn startup_falls_back_to_the_default_hotkey() {
        let keys = Fake::refusing(&["Ctrl+Nope"]);
        let mut current = String::new();
        assert_eq!(
            start(&keys, &mut current, "Ctrl+Nope"),
            Err(
                "Hotkey Ctrl+Nope not registered: refused. Alt+Space opens quickbar instead."
                    .into()
            )
        );
        assert_eq!(current, Settings::default().hotkey);
        assert_eq!(keys.calls(), ["register Ctrl+Nope", "register Alt+Space"]);
    }

    #[test]
    fn startup_reports_both_failures_and_tries_the_default_once() {
        let keys = Fake::refusing(&["Ctrl+Nope", "Alt+Space"]);
        let mut current = String::new();
        assert_eq!(
            start(&keys, &mut current, "Ctrl+Nope"),
            Err("Hotkey Ctrl+Nope not registered: refused. Hotkey Alt+Space not registered: refused.".into())
        );
        assert_eq!(current, "");

        let keys = Fake::refusing(&["Alt+Space"]);
        assert_eq!(
            start(&keys, &mut current, "Alt+Space"),
            Err("Hotkey Alt+Space not registered: refused.".into())
        );
        assert_eq!(keys.calls(), ["register Alt+Space"]);
    }

    #[test]
    fn a_reload_reports_every_problem_or_that_it_worked() {
        assert_eq!(reload_result(None, Ok(())), Ok("Settings reloaded".into()));
        assert_eq!(
            reload_result(Some("Bad file.".into()), Ok(())),
            Err("Bad file.".into())
        );
        assert_eq!(
            reload_result(None, Err("Bad hotkey.".into())),
            Err("Bad hotkey.".into())
        );
        assert_eq!(
            reload_result(Some("Bad file.".into()), Err("Bad hotkey.".into())),
            Err("Bad file. Bad hotkey.".into())
        );
    }
}
