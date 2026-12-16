//! The Windows command line that performs an action, as data. The shell runs
//! it; mapping it here keeps the decision testable on any OS.

use crate::item::{Action, SystemCommand};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    pub program: String,
    pub args: Vec<String>,
}

/// The command line that performs `action`, or `None` when the shell
/// performs it another way (opener, clipboard, a Windows API, quickbar
/// itself).
pub fn command_for(action: &Action) -> Option<CommandLine> {
    let (program, args): (&str, Vec<String>) = match action {
        Action::Launch { program, args } => (program, args.clone()),
        Action::Reveal { path } => ("explorer.exe", vec![format!("/select,{path}")]),
        Action::System { command } => match command {
            SystemCommand::Lock => ("rundll32.exe", vec!["user32.dll,LockWorkStation".into()]),
            SystemCommand::Restart => ("shutdown.exe", vec!["/r".into(), "/t".into(), "0".into()]),
            SystemCommand::ShutDown => ("shutdown.exe", vec!["/s".into(), "/t".into(), "0".into()]),
            SystemCommand::SignOut => ("shutdown.exe", vec!["/l".into()]),
            SystemCommand::Sleep | SystemCommand::EmptyRecycleBin => return None,
        },
        Action::Open { .. }
        | Action::CopyText { .. }
        | Action::Internal { .. }
        | Action::SwitchWindow { .. } => return None,
    };
    Some(CommandLine {
        program: program.into(),
        args,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{InternalCommand, SystemCommand};

    fn line(program: &str, args: &[&str]) -> Option<CommandLine> {
        Some(CommandLine {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
        })
    }

    fn system(command: SystemCommand) -> Option<CommandLine> {
        command_for(&Action::System { command })
    }

    #[test]
    fn launch_maps_to_itself() {
        let action = Action::Launch {
            program: "explorer.exe".into(),
            args: vec!["shell:AppsFolder\\Calc!App".into()],
        };
        assert_eq!(
            command_for(&action),
            line("explorer.exe", &["shell:AppsFolder\\Calc!App"])
        );
    }

    #[test]
    fn reveal_selects_the_path_in_explorer() {
        let action = Action::Reveal {
            path: "C:\\Users\\me\\a b.txt".into(),
        };
        assert_eq!(
            command_for(&action),
            line("explorer.exe", &["/select,C:\\Users\\me\\a b.txt"])
        );
    }

    #[test]
    fn system_commands_map_to_windows_tools() {
        assert_eq!(
            system(SystemCommand::Lock),
            line("rundll32.exe", &["user32.dll,LockWorkStation"])
        );
        assert_eq!(
            system(SystemCommand::Restart),
            line("shutdown.exe", &["/r", "/t", "0"])
        );
        assert_eq!(
            system(SystemCommand::ShutDown),
            line("shutdown.exe", &["/s", "/t", "0"])
        );
        assert_eq!(
            system(SystemCommand::SignOut),
            line("shutdown.exe", &["/l"])
        );
        assert_eq!(system(SystemCommand::Sleep), None);
        assert_eq!(system(SystemCommand::EmptyRecycleBin), None);
    }

    #[test]
    fn shell_handled_actions_have_no_command_line() {
        let open = Action::Open {
            target: "https://example.com".into(),
        };
        let copy = Action::CopyText { text: "87".into() };
        let quit = Action::Internal {
            command: InternalCommand::Quit,
        };
        assert_eq!(command_for(&open), None);
        assert_eq!(command_for(&copy), None);
        assert_eq!(command_for(&quit), None);
    }

    #[test]
    fn switching_to_a_window_has_no_command_line() {
        assert_eq!(command_for(&Action::SwitchWindow { handle: 42 }), None);
    }
}
