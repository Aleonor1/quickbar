//! quickbar's own commands: quit, open settings, reload settings.

use crate::item::{Action, InternalCommand, Kind, ResultItem};
use crate::matcher::{score, Query, Target};
use crate::provider::{Candidate, Provider, BY_ID};

/// Lists quickbar's own commands, with their titles folded once.
pub struct CommandsProvider {
    commands: Vec<(Target, ResultItem, Action)>,
}

impl CommandsProvider {
    pub fn new() -> Self {
        let commands = [
            ("cmd:quit", "Quit quickbar", InternalCommand::Quit),
            (
                "cmd:settings",
                "Open quickbar settings",
                InternalCommand::OpenSettings,
            ),
            (
                "cmd:reload",
                "Reload quickbar settings",
                InternalCommand::ReloadSettings,
            ),
        ];
        let commands = commands
            .into_iter()
            .map(|(id, title, command)| {
                let item = ResultItem {
                    id: id.into(),
                    title: title.into(),
                    subtitle: "quickbar command".into(),
                    kind: Kind::Command,
                    icon: None,
                };
                (Target::new(title), item, Action::Internal { command })
            })
            .collect();
        CommandsProvider { commands }
    }
}

impl Default for CommandsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for CommandsProvider {
    fn id(&self) -> &'static str {
        "commands"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        for (target, item, action) in &self.commands {
            if let Some(matched) = score(query, target) {
                out.push(Candidate::new(item.clone(), action.clone(), matched));
            }
        }
    }

    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        let (_, item, action) = self.commands.iter().find(|(_, item, _)| item.id == id)?;
        Some(Candidate::new(item.clone(), action.clone(), BY_ID))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::Tier;

    fn search(text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        CommandsProvider::new().search(&Query::new(text), &mut out);
        out
    }

    fn internal(command: InternalCommand) -> Action {
        Action::Internal { command }
    }

    #[test]
    fn quit_lists_quit_quickbar() {
        let found = search("quit");
        let quit = &found[0];
        // "q-u-i-t" is also a subsequence of the two settings titles.
        assert!(found[1..].iter().all(|c| c.matched.tier == Tier::Fuzzy));
        assert_eq!(quit.item.id, "cmd:quit");
        assert_eq!(quit.item.title, "Quit quickbar");
        assert_eq!(quit.item.kind, Kind::Command);
        assert_eq!(quit.action, internal(InternalCommand::Quit));
        assert_eq!(quit.matched.tier, Tier::Prefix);
        assert!(quit.remember);
    }

    #[test]
    fn lists_the_settings_commands() {
        let found = search("quickbar settings");
        let ids: Vec<&str> = found.iter().map(|c| c.item.id.as_str()).collect();
        assert_eq!(ids, ["cmd:settings", "cmd:reload"]);
        assert_eq!(found[0].item.title, "Open quickbar settings");
        assert_eq!(found[0].action, internal(InternalCommand::OpenSettings));
        assert_eq!(found[1].item.title, "Reload quickbar settings");
        assert_eq!(found[1].action, internal(InternalCommand::ReloadSettings));
    }

    #[test]
    fn finds_each_command_by_its_id_as_a_search_does() {
        let provider = CommandsProvider::new();
        for (title, id) in [
            ("Quit quickbar", "cmd:quit"),
            ("Open quickbar settings", "cmd:settings"),
            ("Reload quickbar settings", "cmd:reload"),
        ] {
            let searched = search(title).into_iter().find(|c| c.item.id == id);
            let expected = searched.map(|c| Candidate {
                matched: BY_ID,
                ..c
            });
            assert!(expected.is_some());
            assert_eq!(provider.lookup(id, "quickbar"), expected);
        }
        assert_eq!(provider.lookup("cmd:nope", "nope"), None);
        assert_eq!(provider.lookup("sys:lock", "lock"), None);
    }

    #[test]
    fn matches_nothing_for_an_unrelated_query() {
        assert!(search("xyz").is_empty());
        assert_eq!(CommandsProvider::default().id(), "commands");
    }
}
