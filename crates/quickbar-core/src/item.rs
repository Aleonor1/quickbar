//! What a result is and what running it does. These types cross the IPC
//! boundary, so their JSON shape is the contract with `ui/src/ipc.ts`.

use std::sync::Arc;

use serde::Serialize;

/// The kind of a result; the UI picks a glyph from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    App,
    File,
    Folder,
    Calculator,
    Web,
    System,
    Clipboard,
    Command,
    /// An open window (QB-19).
    Window,
}

/// One row of the result list, as the UI renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: Kind,
    /// The app's own icon as a `data:` URL; `None` shows the kind's glyph.
    /// Shared, so a result costs no copy of the image.
    pub icon: Option<Arc<str>>,
}

/// What running a result does. The shell performs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Launch { program: String, args: Vec<String> },
    Open { target: String },
    Reveal { path: String },
    CopyText { text: String },
    System { command: SystemCommand },
    Internal { command: InternalCommand },
    SwitchWindow { handle: u64 },
}

/// Commands that act on the operating system session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemCommand {
    Lock,
    Sleep,
    Restart,
    ShutDown,
    SignOut,
    EmptyRecycleBin,
}

/// Commands that act on quickbar itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InternalCommand {
    Quit,
    OpenSettings,
    ReloadSettings,
    ClearClipboardHistory,
    CheckForUpdates,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_result_item_serializes_in_the_shape_the_ui_reads() {
        let item = ResultItem {
            id: "cmd:quit".into(),
            title: "Quit quickbar".into(),
            subtitle: "quickbar".into(),
            kind: Kind::Command,
            icon: None,
        };
        assert_eq!(
            serde_json::to_value(&item).unwrap(),
            json!({"id": "cmd:quit", "title": "Quit quickbar", "subtitle": "quickbar", "kind": "command", "icon": null})
        );
    }

    #[test]
    fn an_icon_serializes_as_its_data_url_string() {
        let item = ResultItem {
            id: "app:notepad".into(),
            title: "Notepad".into(),
            subtitle: "Application".into(),
            kind: Kind::App,
            icon: Some(Arc::from("data:image/png;base64,iVBORw0KGgo=")),
        };
        assert_eq!(
            serde_json::to_value(&item).unwrap()["icon"],
            json!("data:image/png;base64,iVBORw0KGgo=")
        );
    }

    #[test]
    fn a_window_result_and_its_switch_action_serialize_as_the_ui_reads() {
        assert_eq!(serde_json::to_value(Kind::Window).unwrap(), json!("window"));
        let action = Action::SwitchWindow { handle: 0x1a2b };
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            json!({"type": "switchWindow", "handle": 6699})
        );
    }

    #[test]
    fn actions_serialize_with_a_type_tag() {
        let action = Action::System {
            command: SystemCommand::ShutDown,
        };
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            json!({"type": "system", "command": "shutDown"})
        );
        let action = Action::CopyText { text: "87".into() };
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            json!({"type": "copyText", "text": "87"})
        );
        let action = Action::Internal {
            command: InternalCommand::ClearClipboardHistory,
        };
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            json!({"type": "internal", "command": "clearClipboardHistory"})
        );
    }

    #[test]
    fn check_for_updates_serializes_in_camel_case() {
        let action = Action::Internal {
            command: InternalCommand::CheckForUpdates,
        };
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            json!({"type": "internal", "command": "checkForUpdates"})
        );
    }
}
