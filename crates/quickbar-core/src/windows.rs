//! Open windows as results (QB-19): the taskbar's rule for which windows a
//! user can switch to, and a provider over the list the shell's snapshot
//! thread publishes. `search` reads that list only, so a keystroke never asks
//! Windows for anything.

use std::sync::RwLock;

use crate::item::{Action, Kind, ResultItem};
use crate::matcher::{score, Query, Target};
use crate::provider::{Candidate, Provider};

/// The footer message when the window closed after the bar opened.
pub const WINDOW_CLOSED: &str = "That window is closed. Search again.";
/// The footer message when Windows refuses to bring the window to the front.
pub const SWITCH_REFUSED: &str = "Windows did not let quickbar switch to that window.";

/// What the shell reads about one top-level window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowFacts {
    /// The window handle (`HWND`).
    pub handle: u64,
    pub title: String,
    pub class_name: String,
    /// The full path of the window's program; empty when its process could
    /// not be opened.
    pub exe_path: String,
    pub pid: u32,
    pub visible: bool,
    /// The window has an owner window (`GW_OWNER`).
    pub owned: bool,
    /// `WS_EX_TOOLWINDOW`.
    pub tool_window: bool,
    /// `WS_EX_APPWINDOW`.
    pub app_window: bool,
    /// Hidden by the window manager: a suspended Store app, or a window on
    /// another virtual desktop.
    pub cloaked: bool,
    /// Its program took it off the taskbar (`ITaskList_Deleted`).
    pub task_list_deleted: bool,
}

/// Whether the taskbar would list `window`, the rule of the PowerToys Command
/// Palette's window walker: visible; an app window, or else neither owned nor
/// a tool window; not taken off the taskbar; not cloaked; not a bare Store app
/// core window; not one of quickbar's own (`own_pid`); a title to show.
pub fn is_switchable(window: &WindowFacts, own_pid: u32) -> bool {
    window.visible
        && (window.app_window || (!window.owned && !window.tool_window))
        && !window.task_list_deleted
        && !window.cloaked
        && window.class_name != "Windows.UI.Core.CoreWindow"
        && window.pid != own_pid
        && !window.title.trim().is_empty()
}

/// Whether `exe_path` is the frame host that draws Microsoft Store app
/// windows: the app's own program is the process of the frame's child window
/// for which [`is_store_app_child`] holds.
pub fn is_frame_host(exe_path: &str) -> bool {
    file_name(exe_path).eq_ignore_ascii_case("ApplicationFrameHost.exe")
}

/// Whether a window of class `class_name` is a Store app's own content window
/// inside its frame.
pub fn is_store_app_child(class_name: &str) -> bool {
    class_name.starts_with("Windows.UI.Core.")
}

/// The last part of a Windows path, `EXCEL.EXE` for `C:\...\EXCEL.EXE`; the
/// core runs on any OS, so the separators are split here, not by `Path`.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The open windows a user can switch to, in z-order, from the latest
/// snapshot the shell published.
pub struct WindowsProvider {
    own_pid: u32,
    windows: RwLock<Vec<Listed>>,
}

struct Listed {
    handle: u64,
    title: Target,
    program: Target,
    item: ResultItem,
}

impl WindowsProvider {
    /// A provider with no windows yet. The windows of `own_pid` (quickbar's
    /// process) are never listed.
    pub fn new(own_pid: u32) -> Self {
        WindowsProvider {
            own_pid,
            windows: RwLock::new(Vec::new()),
        }
    }

    /// Swaps in a new snapshot at once, top window first, keeping the windows
    /// the taskbar would list: a search sees the old list or the new.
    pub fn publish(&self, windows: Vec<WindowFacts>) {
        let listed = windows
            .into_iter()
            .filter(|window| is_switchable(window, self.own_pid))
            .map(Listed::new)
            .collect();
        *self.windows.write().unwrap() = listed;
    }
}

impl Listed {
    fn new(window: WindowFacts) -> Self {
        let name = file_name(&window.exe_path);
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        // A program that could not be read leaves "Window" alone, not a
        // dangling separator.
        let subtitle = if name.is_empty() {
            "Window".to_string()
        } else {
            format!("Window \u{b7} {name}")
        };
        Listed {
            handle: window.handle,
            title: Target::new(&window.title),
            program: Target::new(stem),
            item: ResultItem {
                id: format!("win:{:x}", window.handle),
                title: window.title,
                subtitle,
                kind: Kind::Window,
                icon: None,
            },
        }
    }
}

impl Provider for WindowsProvider {
    fn id(&self) -> &'static str {
        "windows"
    }

    /// Matches the title and the program's file name without its extension
    /// (`chrome` for `chrome.exe`) and keeps the better match. A window is
    /// boosted, so it ranks above an app of the same match tier, and never
    /// remembered: its handle changes every run. No lookup either, so windows
    /// are never recent items.
    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        let windows = self.windows.read().unwrap();
        for (z, window) in windows.iter().enumerate() {
            let by_title = score(query, &window.title);
            let by_program = score(query, &window.program);
            let best = by_title
                .into_iter()
                .chain(by_program)
                .max_by_key(|matched| (matched.tier, matched.score));
            if let Some(matched) = best {
                let action = Action::SwitchWindow {
                    handle: window.handle,
                };
                out.push(Candidate {
                    // The top window first.
                    order: (windows.len() - z) as u32,
                    remember: false,
                    boost: true,
                    ..Candidate::new(window.item.clone(), action, matched)
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::frecency::Usage;
    use crate::matcher::Tier;
    use crate::provider::tests::item;
    use crate::settings::Settings;
    use crate::tests::temp_dir;
    use std::sync::Arc;

    const OWN_PID: u32 = 7;
    const EXCEL: &str = r"C:\Program Files\Microsoft Office\root\Office16\EXCEL.EXE";
    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

    fn window(handle: u64, title: &str, exe_path: &str) -> WindowFacts {
        WindowFacts {
            handle,
            title: title.into(),
            class_name: "XLMAIN".into(),
            exe_path: exe_path.into(),
            pid: 4242,
            visible: true,
            ..WindowFacts::default()
        }
    }

    fn book1() -> WindowFacts {
        window(0x1A2B, "Book1 - Excel", EXCEL)
    }

    fn published(windows: Vec<WindowFacts>) -> WindowsProvider {
        let provider = WindowsProvider::new(OWN_PID);
        provider.publish(windows);
        provider
    }

    fn found(provider: &WindowsProvider, query: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.search(&Query::new(query), &mut out);
        out
    }

    fn found_ids(provider: &WindowsProvider, query: &str) -> Vec<String> {
        found(provider, query)
            .into_iter()
            .map(|c| c.item.id)
            .collect()
    }

    #[test]
    fn the_taskbar_rule_keeps_a_plain_window_and_drops_the_others() {
        let kept = |window: WindowFacts| is_switchable(&window, OWN_PID);
        assert!(kept(book1()));
        assert!(!kept(WindowFacts {
            visible: false,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            owned: true,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            tool_window: true,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            task_list_deleted: true,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            cloaked: true,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            class_name: "Windows.UI.Core.CoreWindow".into(),
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            pid: OWN_PID,
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            title: String::new(),
            ..book1()
        }));
        assert!(!kept(WindowFacts {
            title: " \t ".into(),
            ..book1()
        }));
    }

    #[test]
    fn an_app_window_is_kept_even_when_owned_or_a_tool_window() {
        let kept = |window: WindowFacts| is_switchable(&window, OWN_PID);
        assert!(kept(WindowFacts {
            owned: true,
            app_window: true,
            ..book1()
        }));
        assert!(kept(WindowFacts {
            tool_window: true,
            app_window: true,
            ..book1()
        }));
        // The other rules still hold for an app window.
        assert!(!kept(WindowFacts {
            app_window: true,
            cloaked: true,
            ..book1()
        }));
    }

    #[test]
    fn a_store_app_frame_takes_its_program_from_its_core_window_child() {
        assert!(is_frame_host(
            r"C:\Windows\System32\ApplicationFrameHost.exe"
        ));
        assert!(is_frame_host(
            r"C:\WINDOWS\system32\applicationframehost.exe"
        ));
        assert!(!is_frame_host(EXCEL));
        assert!(!is_frame_host(""));
        assert!(is_store_app_child("Windows.UI.Core.CoreWindow"));
        assert!(!is_store_app_child("ApplicationFrameInputSinkWindow"));
    }

    #[test]
    fn excel_matches_the_excel_window_at_the_tier_of_its_program_name() {
        let provider = published(vec![book1()]);
        let excel = found(&provider, "excel");
        assert_eq!(excel.len(), 1);
        assert_eq!(excel[0].matched.tier, Tier::Exact);
        // The title alone matches "excel" at a lower tier.
        let by_title = score(&Query::new("excel"), &Target::new("Book1 - Excel")).unwrap();
        assert!(by_title.tier < Tier::Exact);
        // The title matches what the program name does not.
        let book = found(&provider, "book");
        assert_eq!(book.len(), 1);
        assert_eq!(book[0].matched.tier, Tier::Prefix);
        assert!(found(&provider, "notepad").is_empty());
    }

    #[test]
    fn the_better_of_the_title_and_the_program_name_match_is_kept() {
        let provider = published(vec![window(0x5, "Excel tips - Google Chrome", CHROME)]);
        // The title starts with "excel"; chrome.exe does not match it.
        assert_eq!(found(&provider, "excel")[0].matched.tier, Tier::Prefix);
        // chrome.exe is an exact match; the title only has a word "chrome".
        assert_eq!(found(&provider, "chrome")[0].matched.tier, Tier::Exact);
    }

    #[test]
    fn a_window_result_switches_to_its_handle_and_is_boosted_but_not_remembered() {
        let provider = published(vec![book1()]);
        let found = found(&provider, "book");
        let candidate = &found[0];
        assert_eq!(
            candidate.item,
            ResultItem {
                id: "win:1a2b".into(),
                title: "Book1 - Excel".into(),
                subtitle: "Window \u{b7} EXCEL.EXE".into(),
                kind: Kind::Window,
                icon: None,
            }
        );
        assert_eq!(candidate.action, Action::SwitchWindow { handle: 0x1A2B });
        assert_eq!(candidate.alt_action, None);
        assert!(candidate.boost);
        assert!(!candidate.remember);
        assert!(!candidate.pinned);
        assert!(!candidate.fallback);
        assert_eq!(candidate.confirm, None);
        // Windows are never recent items: no lookup by id.
        assert_eq!(provider.lookup("win:1a2b", "book"), None);
    }

    #[test]
    fn a_window_whose_program_cannot_be_read_matches_by_title_and_says_window() {
        let provider = published(vec![window(0xFF, "Administrator: PowerShell", "")]);
        let found = found(&provider, "admin");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].item.subtitle, "Window");
        assert!(found_ids(&provider, "exe").is_empty());
    }

    #[test]
    fn matching_windows_come_out_in_z_order_top_first() {
        let book2 = window(0x3C4D, "Book2 - Excel", EXCEL);
        let provider = published(vec![book1(), book2.clone()]);
        let orders: Vec<(String, u32)> = found(&provider, "excel")
            .into_iter()
            .map(|c| (c.item.id, c.order))
            .collect();
        assert_eq!(
            orders,
            [("win:1a2b".to_string(), 2), ("win:3c4d".to_string(), 1)]
        );
        // The engine breaks the tie by that order.
        let windows = Arc::new(published(vec![book1(), book2.clone()]));
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&windows)));
        assert_eq!(ids(&engine.search("excel")), ["win:1a2b", "win:3c4d"]);
        // Book2 brought to the front.
        windows.publish(vec![book2, book1()]);
        assert_eq!(ids(&engine.search("excel")), ["win:3c4d", "win:1a2b"]);
    }

    #[test]
    fn search_lists_only_the_published_snapshot_and_a_new_one_replaces_it() {
        let provider = WindowsProvider::new(OWN_PID);
        assert!(found(&provider, "excel").is_empty());
        let own = WindowFacts {
            pid: OWN_PID,
            ..window(0x10, "quickbar", "C:\\quickbar\\quickbar.exe")
        };
        let hidden = WindowFacts {
            visible: false,
            ..window(0x11, "Hidden - Excel", EXCEL)
        };
        let book2 = window(0x3C4D, "Book2 - Excel", EXCEL);
        provider.publish(vec![own, book1(), hidden, book2.clone()]);
        assert_eq!(found_ids(&provider, "excel"), ["win:1a2b", "win:3c4d"]);
        assert!(found(&provider, "quickbar").is_empty());
        // Book1 closed: the next snapshot no longer has it.
        provider.publish(vec![book2]);
        assert_eq!(found_ids(&provider, "excel"), ["win:3c4d"]);
        assert!(found(&provider, "book1").is_empty());
    }

    /// Apps matched by title with the real matcher, id `app:<title>`.
    struct Apps(Vec<&'static str>);

    impl Provider for Apps {
        fn id(&self) -> &'static str {
            "apps"
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            for title in &self.0 {
                if let Some(matched) = score(query, &Target::new(title)) {
                    let id = format!("app:{title}");
                    let action = Action::Open {
                        target: title.to_string(),
                    };
                    out.push(Candidate::new(item(&id, title), action, matched));
                }
            }
        }
    }

    fn ids(results: &[ResultItem]) -> Vec<&str> {
        results.iter().map(|r| r.id.as_str()).collect()
    }

    /// `apps` and the windows provider over Book1 and a Chrome window, shared
    /// as the shell shares it with its snapshot thread.
    fn excel_engine(apps: Vec<&'static str>) -> Engine {
        let windows = Arc::new(WindowsProvider::new(OWN_PID));
        windows.publish(vec![
            book1(),
            window(0x3C4D, "Inbox - Google Chrome", CHROME),
        ]);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Apps(apps)));
        engine.add_provider(Box::new(windows));
        engine
    }

    #[test]
    fn the_open_excel_window_ranks_above_the_used_excel_app_until_the_app_is_picked() {
        let engine = excel_engine(vec!["Excel"]);
        // The app was used, for another query: a frecency weight, no pick.
        let mut usage = Usage::default();
        usage.record("app:Excel", "exc", 10);
        engine.set_usage(usage);
        assert_eq!(ids(&engine.search("excel")), ["win:1a2b", "app:Excel"]);
        // Choosing the app for "excel" teaches quickbar to list it first.
        assert!(matches!(
            engine.execute("app:Excel", false, 20),
            Outcome::Run { .. }
        ));
        assert_eq!(ids(&engine.search("excel")), ["app:Excel", "win:1a2b"]);
    }

    #[test]
    fn a_window_that_matches_at_a_lower_tier_stays_below_a_better_match() {
        let engine = excel_engine(vec!["Book"]);
        // "Book" is exact; "Book1 - Excel" only starts with "book".
        assert_eq!(ids(&engine.search("book")), ["app:Book", "win:1a2b"]);
    }

    #[test]
    fn running_a_window_switches_to_it_hides_the_bar_and_learns_nothing() {
        let engine = excel_engine(vec!["Excel"]);
        engine.search("book");
        assert_eq!(
            engine.execute("win:1a2b", false, 30),
            Outcome::Run {
                action: Action::SwitchWindow { handle: 0x1A2B },
                hide: true
            }
        );
        let path = temp_dir("windows-usage").join("usage.json");
        engine.save_usage(&path).unwrap();
        let (usage, _) = Usage::load(&path);
        assert_eq!(usage.picks("win:1a2b", "book"), 0);
        assert_eq!(usage.weight("win:1a2b", 30), 0.0);
        // The empty query never lists a window, even one a usage file names.
        assert!(engine.search("").is_empty());
        let mut usage = Usage::default();
        usage.record("win:1a2b", "book", 40);
        engine.set_usage(usage);
        assert!(engine.search("").is_empty());
    }

    #[test]
    fn the_footer_messages_say_what_happened() {
        assert_eq!(WINDOW_CLOSED, "That window is closed. Search again.");
        assert_eq!(
            SWITCH_REFUSED,
            "Windows did not let quickbar switch to that window."
        );
    }
}
