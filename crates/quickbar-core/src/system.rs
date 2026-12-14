//! System commands: lock, sleep, restart, shut down, sign out, empty the
//! Recycle Bin.

use crate::item::{Action, Kind, ResultItem, SystemCommand};
use crate::matcher::{score, Match, Query, Target};
use crate::provider::{Candidate, Provider, BY_ID};

/// One command: id, title, extra search words, what it is, and the copy that
/// asks first when it is destructive.
type Spec = (
    &'static str,
    &'static str,
    &'static [&'static str],
    SystemCommand,
    Option<&'static str>,
);

const COMMANDS: [Spec; 6] = [
    (
        "sys:lock",
        "Lock",
        &["lock screen"],
        SystemCommand::Lock,
        None,
    ),
    (
        "sys:sleep",
        "Sleep",
        &["suspend"],
        SystemCommand::Sleep,
        None,
    ),
    (
        "sys:restart",
        "Restart",
        &["reboot"],
        SystemCommand::Restart,
        Some("Press Enter again to restart"),
    ),
    (
        "sys:shutdown",
        "Shut down",
        &["shutdown", "power off"],
        SystemCommand::ShutDown,
        Some("Press Enter again to shut down"),
    ),
    (
        "sys:signout",
        "Sign out",
        &["log off", "logout"],
        SystemCommand::SignOut,
        Some("Press Enter again to sign out"),
    ),
    (
        "sys:recyclebin",
        "Empty Recycle Bin",
        &["trash"],
        SystemCommand::EmptyRecycleBin,
        Some("Press Enter again to empty the Recycle Bin"),
    ),
];

/// A command with its title and keywords folded once.
struct Entry {
    item: ResultItem,
    action: Action,
    confirm: Option<String>,
    targets: Vec<Target>,
}

impl Entry {
    fn candidate(&self, matched: Match) -> Candidate {
        Candidate {
            confirm: self.confirm.clone(),
            ..Candidate::new(self.item.clone(), self.action.clone(), matched)
        }
    }
}

/// Lists the six system commands, each found by its title or any keyword.
pub struct SystemProvider {
    entries: Vec<Entry>,
}

impl SystemProvider {
    pub fn new() -> Self {
        let entries = COMMANDS
            .iter()
            .map(|(id, title, keywords, command, confirm)| Entry {
                item: ResultItem {
                    id: (*id).into(),
                    title: (*title).into(),
                    subtitle: "System".into(),
                    kind: Kind::System,
                    icon: None,
                },
                action: Action::System { command: *command },
                confirm: confirm.map(Into::into),
                targets: std::iter::once(*title)
                    .chain(keywords.iter().copied())
                    .map(Target::new)
                    .collect(),
            })
            .collect();
        SystemProvider { entries }
    }
}

impl Default for SystemProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for SystemProvider {
    fn id(&self) -> &'static str {
        "system"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        for entry in &self.entries {
            let best = entry
                .targets
                .iter()
                .filter_map(|target| score(query, target))
                .max_by_key(|m| (m.tier, m.score));
            if let Some(matched) = best {
                out.push(entry.candidate(matched));
            }
        }
    }

    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        let entry = self.entries.iter().find(|e| e.item.id == id)?;
        Some(entry.candidate(BY_ID))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::os::{command_for, CommandLine};
    use crate::settings::Settings;

    fn engine() -> Engine {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(SystemProvider::new()));
        engine
    }

    fn found(text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        SystemProvider::new().search(&Query::new(text), &mut out);
        out
    }

    fn first_id(text: &str) -> String {
        engine().search(text).remove(0).id
    }

    #[test]
    fn reboot_finds_restart_lock_finds_lock_first_and_power_finds_shut_down() {
        assert_eq!(first_id("reboot"), "sys:restart");
        assert_eq!(first_id("lock"), "sys:lock");
        assert_eq!(first_id("power"), "sys:shutdown");
    }

    #[test]
    fn every_command_is_found_by_its_title_and_each_of_its_keywords() {
        let all = [
            ("sys:lock", &["lock", "lock screen"][..]),
            ("sys:sleep", &["sleep", "suspend"]),
            ("sys:restart", &["restart", "reboot"]),
            ("sys:shutdown", &["shut down", "shutdown", "power off"]),
            ("sys:signout", &["sign out", "log off", "logout"]),
            ("sys:recyclebin", &["empty recycle bin", "trash"]),
        ];
        for (id, words) in all {
            for word in words {
                assert_eq!(first_id(word), id, "{word}");
            }
        }
    }

    #[test]
    fn finds_each_command_by_its_id_as_a_search_does() {
        let provider = SystemProvider::new();
        for (id, title, ..) in COMMANDS {
            let searched = found(title).into_iter().find(|c| c.item.id == id);
            let expected = searched.map(|c| Candidate {
                matched: BY_ID,
                ..c
            });
            assert!(expected.is_some(), "{id}");
            assert_eq!(provider.lookup(id, title), expected, "{id}");
        }
        assert!(provider
            .lookup("sys:restart", "restart")
            .unwrap()
            .confirm
            .is_some());
        assert_eq!(provider.lookup("sys:nope", "nope"), None);
        assert_eq!(provider.lookup("cmd:quit", "quit"), None);
    }

    #[test]
    fn every_system_result_has_kind_system_and_a_unique_id() {
        let all = found("s");
        assert_eq!(all.len(), 6);
        assert!(all.iter().all(|c| c.item.kind == Kind::System));
        let mut ids: Vec<_> = all.iter().map(|c| c.item.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 6);
        assert!(found("zzzz").is_empty());
        assert!(found("").is_empty());
    }

    #[test]
    fn a_command_is_listed_once_even_when_its_title_and_keywords_match() {
        let found = found("restart");
        let restarts = found.iter().filter(|c| c.item.id == "sys:restart").count();
        assert_eq!(restarts, 1);
    }

    #[test]
    fn the_destructive_commands_carry_their_confirm_copy_and_the_others_none() {
        let confirms: Vec<(String, Option<String>)> = found("s")
            .into_iter()
            .map(|c| (c.item.id, c.confirm))
            .collect();
        let confirm = |id: &str| confirms.iter().find(|(i, _)| i == id).unwrap().1.clone();
        assert_eq!(confirm("sys:lock"), None);
        assert_eq!(confirm("sys:sleep"), None);
        assert_eq!(
            confirm("sys:restart").as_deref(),
            Some("Press Enter again to restart")
        );
        assert_eq!(
            confirm("sys:shutdown").as_deref(),
            Some("Press Enter again to shut down")
        );
        assert_eq!(
            confirm("sys:signout").as_deref(),
            Some("Press Enter again to sign out")
        );
        assert_eq!(
            confirm("sys:recyclebin").as_deref(),
            Some("Press Enter again to empty the Recycle Bin")
        );
    }

    #[test]
    fn each_command_runs_its_system_action() {
        let actions: Vec<(String, Action)> = found("s")
            .into_iter()
            .map(|c| (c.item.id, c.action))
            .collect();
        let action = |id: &str, command| {
            let found = &actions.iter().find(|(i, _)| i == id).unwrap().1;
            assert_eq!(found, &Action::System { command }, "{id}");
        };
        action("sys:lock", SystemCommand::Lock);
        action("sys:sleep", SystemCommand::Sleep);
        action("sys:restart", SystemCommand::Restart);
        action("sys:shutdown", SystemCommand::ShutDown);
        action("sys:signout", SystemCommand::SignOut);
        action("sys:recyclebin", SystemCommand::EmptyRecycleBin);
        assert_eq!(SystemProvider::default().id(), "system");
    }

    #[test]
    fn restart_asks_first_then_runs_shutdown_within_5_seconds() {
        let engine = engine();
        engine.search("restart");
        assert_eq!(
            engine.execute("sys:restart", false, 100),
            Outcome::Confirm {
                message: "Press Enter again to restart".into()
            }
        );
        let action = Action::System {
            command: SystemCommand::Restart,
        };
        assert_eq!(
            engine.execute("sys:restart", false, 104),
            Outcome::Run {
                action: action.clone(),
                hide: true
            }
        );
        assert_eq!(
            command_for(&action),
            Some(CommandLine {
                program: "shutdown.exe".into(),
                args: vec!["/r".into(), "/t".into(), "0".into()],
            })
        );
    }

    #[test]
    fn a_second_enter_after_5_seconds_asks_again() {
        let engine = engine();
        engine.search("restart");
        engine.execute("sys:restart", false, 100);
        assert!(matches!(
            engine.execute("sys:restart", false, 106),
            Outcome::Confirm { .. }
        ));
    }

    #[test]
    fn lock_runs_at_once() {
        let engine = engine();
        engine.search("lock");
        let action = Action::System {
            command: SystemCommand::Lock,
        };
        assert_eq!(
            engine.execute("sys:lock", false, 100),
            Outcome::Run {
                action: action.clone(),
                hide: true
            }
        );
        assert_eq!(
            command_for(&action),
            Some(CommandLine {
                program: "rundll32.exe".into(),
                args: vec!["user32.dll,LockWorkStation".into()],
            })
        );
    }
}
