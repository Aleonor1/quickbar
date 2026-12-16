//! The one place the shell names the event it sends the UI when an index
//! changed, so the six emitters cannot drift apart.

use tauri::{AppHandle, Emitter};

/// The UI re-runs the current query when it hears this.
pub const INDEX_UPDATED: &str = "quickbar://index-updated";

/// Tells the UI a provider's index changed; a failure is logged and never
/// blocks the caller.
pub fn notify_index_updated(app: &AppHandle) {
    if let Err(e) = app.emit(INDEX_UPDATED, ()) {
        log::warn!("index-updated: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `ui/src/ipc.ts` listens to `quickbar://${event}` for each `BackendEvent`.
    // A rename on either side fails here.
    #[test]
    fn the_shells_index_event_is_the_one_the_ui_listens_for() {
        let ipc = include_str!("../../ui/src/ipc.ts");
        let name = INDEX_UPDATED
            .strip_prefix("quickbar://")
            .expect("the event lives in the quickbar:// scheme");
        assert!(
            ipc.contains("listen(`quickbar://${event}`"),
            "the UI no longer listens as quickbar://<event>"
        );
        let type_line = ipc
            .lines()
            .find(|line| line.starts_with("export type BackendEvent"))
            .expect("ipc.ts declares BackendEvent");
        assert!(
            type_line.contains(&format!("\"{name}\"")),
            "the UI has no `{name}` event: {type_line}"
        );
    }
}
