//! Installed apps: Start menu shortcuts and `Get-StartApps` entries, merged
//! into one searchable list.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::icons::IconStore;
use crate::item::{Action, Kind, ResultItem};
use crate::matcher::{score, Match, Query, Target};
use crate::provider::{Candidate, Provider, BY_ID};
use crate::text::fold;

/// Where an entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// A `.lnk`, `.url`, or `.appref-ms` file in a Start menu folder.
    Shortcut,
    /// A row of `Get-StartApps`.
    StartApps,
}

/// How an app starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppLaunch {
    /// Open the shortcut file.
    Shortcut(PathBuf),
    /// Start the app with this AppUserModelID through `shell:AppsFolder`.
    AppsFolder(String),
}

impl AppLaunch {
    /// What the shell reads the app's icon from: the shortcut file, or the
    /// app in `shell:AppsFolder`.
    pub fn icon_source(&self) -> String {
        match self {
            AppLaunch::Shortcut(path) => path.to_string_lossy().into_owned(),
            AppLaunch::AppsFolder(app_id) => format!("shell:AppsFolder\\{app_id}"),
        }
    }
}

/// One installed app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// `app:<folded name>`, stable across refreshes.
    pub id: String,
    pub name: String,
    pub launch: AppLaunch,
    pub source: AppSource,
}

/// The Start menu folders to scan, from the `ProgramData` and `AppData`
/// folders of the machine (the shell reads them from the environment).
pub fn start_menu_roots(
    program_data: Option<OsString>,
    app_data: Option<OsString>,
) -> Vec<PathBuf> {
    [program_data, app_data]
        .into_iter()
        .flatten()
        .map(|base| {
            Path::new(&base)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        })
        .collect()
}

/// Every shortcut under `roots`, recursively, that does not look like an
/// uninstaller.
pub fn scan_shortcuts(roots: &[PathBuf]) -> Vec<AppEntry> {
    let mut found = Vec::new();
    for root in roots {
        walk(root, &mut found);
    }
    found
}

/// Names that contain one of these (folded) are uninstallers, not apps.
const UNINSTALLER_WORDS: [&str; 3] = ["uninstall", "uninst", "remove"];

/// Whether a folded app name looks like an uninstaller.
fn is_uninstaller(folded: &str) -> bool {
    UNINSTALLER_WORDS.iter().any(|word| folded.contains(word))
}

const SHORTCUT_EXTENSIONS: [&str; 3] = ["lnk", "url", "appref-ms"];

/// Adds the shortcuts under `dir`, in path order. An unreadable folder is
/// skipped: the rest of the Start menu still lists.
fn walk(dir: &Path, found: &mut Vec<AppEntry>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(&path, found),
            Ok(kind) if kind.is_file() => found.extend(shortcut_entry(path)),
            // A link is not followed: it could loop back into the menu.
            _ => {}
        }
    }
}

fn shortcut_entry(path: PathBuf) -> Option<AppEntry> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    if !SHORTCUT_EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let folded = fold(&name);
    if is_uninstaller(&folded) {
        return None;
    }
    Some(AppEntry {
        id: format!("app:{folded}"),
        name,
        launch: AppLaunch::Shortcut(path),
        source: AppSource::Shortcut,
    })
}

/// The apps in the output of `Get-StartApps | ConvertTo-Json -Compress`;
/// anything unreadable gives an empty list.
pub fn parse_start_apps(json: &str) -> Vec<AppEntry> {
    let json = json.trim_start_matches('\u{feff}');
    // `ConvertTo-Json` writes a bare object when there is exactly one app.
    let rows = match serde_json::from_str::<serde_json::Value>(json) {
        Ok(serde_json::Value::Array(rows)) => rows,
        Ok(row @ serde_json::Value::Object(_)) => vec![row],
        _ => return Vec::new(),
    };
    rows.iter().filter_map(start_apps_entry).collect()
}

fn start_apps_entry(row: &serde_json::Value) -> Option<AppEntry> {
    let text = |key: &str| row.get(key)?.as_str().filter(|text| !text.is_empty());
    let (name, app_id) = (text("Name")?, text("AppID")?);
    let folded = fold(name);
    if is_uninstaller(&folded) {
        return None;
    }
    Some(AppEntry {
        id: format!("app:{folded}"),
        name: name.into(),
        launch: AppLaunch::AppsFolder(app_id.into()),
        source: AppSource::StartApps,
    })
}

/// One entry per folded name; a shortcut wins over a `Get-StartApps` entry.
pub fn merge(shortcuts: Vec<AppEntry>, start_apps: Vec<AppEntry>) -> Vec<AppEntry> {
    let mut seen = HashSet::new();
    shortcuts
        .into_iter()
        .chain(start_apps)
        .filter(|entry| seen.insert(entry.id.clone()))
        .collect()
}

/// Decides what the background indexer publishes: the fresh shortcuts merged
/// with the last `Get-StartApps` list that succeeded, so a failed or slow
/// refresh never drops Store apps.
#[derive(Debug, Default)]
pub struct AppsIndexer {
    start_apps: Vec<AppEntry>,
}

impl AppsIndexer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The list to publish for `shortcuts`. `start_apps` is the result of
    /// this cycle's `Get-StartApps` run: `Some` replaces the kept list,
    /// `None` (not run yet, or it failed) keeps the previous one. Before any
    /// success the result is the shortcuts alone.
    pub fn publish(
        &mut self,
        shortcuts: Vec<AppEntry>,
        start_apps: Option<Vec<AppEntry>>,
    ) -> Vec<AppEntry> {
        if let Some(fresh) = start_apps {
            self.start_apps = fresh;
        }
        merge(shortcuts, self.start_apps.clone())
    }
}

/// The apps provider: an in-memory index a background thread replaces.
pub struct AppsProvider {
    index: RwLock<Vec<Indexed>>,
    icons: Arc<IconStore>,
}

struct Indexed {
    target: Target,
    item: ResultItem,
    action: Action,
    alt_action: Option<Action>,
    icon_source: String,
}

impl AppsProvider {
    pub fn new() -> Self {
        Self::with_icons(Arc::default())
    }

    /// A provider whose results carry the icons in `icons`.
    pub fn with_icons(icons: Arc<IconStore>) -> Self {
        AppsProvider {
            index: RwLock::new(Vec::new()),
            icons,
        }
    }

    /// The icon source of every app in the index, in index order.
    pub fn icon_sources(&self) -> Vec<String> {
        let index = self.index.read().unwrap();
        index.iter().map(|app| app.icon_source.clone()).collect()
    }

    /// Swaps in a new list at once: a search sees the old list or the new.
    pub fn replace(&self, entries: Vec<AppEntry>) {
        let index = entries.into_iter().map(Indexed::new).collect();
        *self.index.write().unwrap() = index;
    }
}

impl Indexed {
    fn new(entry: AppEntry) -> Self {
        let icon_source = entry.launch.icon_source();
        let (action, alt_action) = match entry.launch {
            AppLaunch::Shortcut(path) => {
                let path = path.to_string_lossy().into_owned();
                (
                    Action::Open {
                        target: path.clone(),
                    },
                    Some(Action::Reveal { path }),
                )
            }
            AppLaunch::AppsFolder(app_id) => (
                Action::Launch {
                    program: "explorer.exe".into(),
                    args: vec![format!("shell:AppsFolder\\{app_id}")],
                },
                None,
            ),
        };
        Indexed {
            target: Target::new(&entry.name),
            item: ResultItem {
                id: entry.id,
                title: entry.name,
                subtitle: "Application".into(),
                kind: Kind::App,
                icon: None,
            },
            action,
            alt_action,
            icon_source,
        }
    }

    /// The one place a result is built, for a search and a lookup alike: the
    /// icon is whatever the store holds now (`None` shows the glyph).
    fn candidate(&self, matched: Match, icons: &IconStore) -> Candidate {
        let item = ResultItem {
            icon: icons.get(&self.icon_source),
            ..self.item.clone()
        };
        let mut candidate = Candidate::new(item, self.action.clone(), matched);
        candidate.alt_action = self.alt_action.clone();
        candidate
    }
}

impl Default for AppsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for AppsProvider {
    fn id(&self) -> &'static str {
        "apps"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        for app in self.index.read().unwrap().iter() {
            if let Some(matched) = score(query, &app.target) {
                out.push(app.candidate(matched, &self.icons));
            }
        }
    }

    /// A scan of the ids only: a few hundred apps, no matching.
    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        let index = self.index.read().unwrap();
        let app = index.iter().find(|app| app.item.id == id)?;
        Some(app.candidate(BY_ID, &self.icons))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::icons::tests::sample_png;
    use crate::icons::IconWork;
    use crate::matcher::Tier;
    use crate::settings::Settings;
    use crate::tests::temp_dir;
    use std::cell::Cell;
    use std::fs;

    const CALC_ID: &str = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";

    fn shortcut(name: &str) -> AppEntry {
        AppEntry {
            id: format!("app:{}", fold(name)),
            name: name.into(),
            launch: AppLaunch::Shortcut(PathBuf::from(format!("C:\\Menu\\{name}.lnk"))),
            source: AppSource::Shortcut,
        }
    }

    fn store(name: &str, app_id: &str) -> AppEntry {
        AppEntry {
            id: format!("app:{}", fold(name)),
            name: name.into(),
            launch: AppLaunch::AppsFolder(app_id.into()),
            source: AppSource::StartApps,
        }
    }

    fn names(entries: &[AppEntry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn engine_with(entries: Vec<AppEntry>) -> Engine {
        let provider = AppsProvider::new();
        provider.replace(entries);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(provider));
        engine
    }

    #[test]
    fn scans_shortcuts_recursively_and_skips_the_rest() {
        let root = temp_dir("apps-scan");
        fs::create_dir_all(root.join("sub")).unwrap();
        for file in [
            "A.lnk",
            "Éditeur.lnk",
            "sub/B.url",
            "C.appref-ms",
            "D.LNK",
            "notes.txt",
            "Uninstall A.lnk",
            "sub/Désinstaller Uninst B.LNK",
            "Remove Tool.lnk",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        let found = scan_shortcuts(std::slice::from_ref(&root));
        assert_eq!(names(&found), ["A", "C", "D", "B", "Éditeur"]);
        assert_eq!(found[0].id, "app:a");
        assert_eq!(found[2].launch, AppLaunch::Shortcut(root.join("D.LNK")));
        assert_eq!(found[4].id, "app:editeur");
        assert_eq!(found[0].source, AppSource::Shortcut);
        assert_eq!(found[0].launch, AppLaunch::Shortcut(root.join("A.lnk")));
        assert_eq!(
            found[1].launch,
            AppLaunch::Shortcut(root.join("C.appref-ms"))
        );
        assert_eq!(found[3].launch, AppLaunch::Shortcut(root.join("sub/B.url")));
    }

    #[test]
    fn scanning_a_missing_root_finds_nothing_and_scans_every_root() {
        let first = temp_dir("apps-scan-first");
        let second = temp_dir("apps-scan-second");
        fs::write(first.join("One.lnk"), "").unwrap();
        fs::write(second.join("Two.lnk"), "").unwrap();
        let missing = first.join("missing");
        assert_eq!(
            names(&scan_shortcuts(&[missing, first, second])),
            ["One", "Two"]
        );
        assert!(scan_shortcuts(&[]).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let root = temp_dir("apps-scan-link");
        fs::write(root.join("Real.lnk"), "").unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        assert_eq!(names(&scan_shortcuts(&[root])), ["Real"]);
    }

    #[test]
    fn an_uninstaller_name_is_skipped_whatever_its_case_or_accents() {
        let root = temp_dir("apps-scan-fold");
        for file in [
            "UNINSTALL.lnk",
            "Ünïnst.lnk",
            "REMOVE me.url",
            "Reminder.lnk",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        assert_eq!(names(&scan_shortcuts(&[root])), ["Reminder"]);
    }

    #[test]
    fn parses_a_recorded_array() {
        let json = format!(
            r#"[{{"Name":"Calculator","AppID":"{CALC_ID}"}},{{"Name":"Șah Mat","AppID":"C:\\Games\\sah.exe"}}]"#
        );
        assert_eq!(
            parse_start_apps(&json),
            [
                store("Calculator", CALC_ID),
                store("Șah Mat", "C:\\Games\\sah.exe")
            ]
        );
        assert_eq!(parse_start_apps(&json)[1].id, "app:sah mat");
    }

    #[test]
    fn parses_a_single_object_and_a_byte_order_mark() {
        let json = format!("\u{feff}{{\"Name\":\"Calculator\",\"AppID\":\"{CALC_ID}\"}}");
        assert_eq!(parse_start_apps(&json), [store("Calculator", CALC_ID)]);
    }

    #[test]
    fn skips_entries_without_a_name_or_an_app_id() {
        let json = r#"[{"Name":"No id"},{"AppID":"x!y"},{"Name":"","AppID":"x!y"},
            {"Name":"Blank id","AppID":""},{"Name":7,"AppID":"x!y"},"text",null,
            {"Name":"Kept","AppID":"k!app"}]"#;
        assert_eq!(parse_start_apps(json), [store("Kept", "k!app")]);
    }

    #[test]
    fn an_uninstaller_row_of_get_start_apps_is_not_listed() {
        let json = r#"[{"Name":"Uninstall Foo","AppID":"foo!u"},{"Name":"Désinstaller UNINST","AppID":"x!y"},
            {"Name":"Foo","AppID":"foo!app"}]"#;
        assert_eq!(parse_start_apps(json), [store("Foo", "foo!app")]);
    }

    #[test]
    fn the_first_pass_publishes_shortcuts_only() {
        let mut indexer = AppsIndexer::new();
        let list = indexer.publish(vec![shortcut("Notepad")], None);
        assert_eq!(names(&list), ["Notepad"]);
    }

    #[test]
    fn a_successful_refresh_replaces_the_store_apps() {
        let mut indexer = AppsIndexer::new();
        indexer.publish(
            vec![shortcut("Notepad")],
            Some(vec![store("Calculator", CALC_ID)]),
        );
        let list = indexer.publish(
            vec![shortcut("Notepad"), shortcut("Paint")],
            Some(vec![store("Clock", "clock!app")]),
        );
        assert_eq!(names(&list), ["Notepad", "Paint", "Clock"]);
    }

    #[test]
    fn a_failed_refresh_keeps_the_previous_store_apps() {
        let mut indexer = AppsIndexer::new();
        indexer.publish(
            vec![shortcut("Notepad")],
            Some(vec![store("Calculator", CALC_ID)]),
        );
        let list = indexer.publish(vec![shortcut("Paint")], None);
        assert_eq!(names(&list), ["Paint", "Calculator"]);
        // An empty but successful list is a real result: it clears them.
        let list = indexer.publish(vec![shortcut("Paint")], Some(Vec::new()));
        assert_eq!(names(&list), ["Paint"]);
    }

    #[test]
    fn empty_and_invalid_output_give_an_empty_list() {
        assert!(parse_start_apps("").is_empty());
        assert!(parse_start_apps("  \r\n").is_empty());
        assert!(parse_start_apps("{not json").is_empty());
        assert!(parse_start_apps("42").is_empty());
    }

    #[test]
    fn merge_keeps_one_entry_per_folded_name_and_prefers_the_shortcut() {
        let merged = merge(
            vec![shortcut("Google Chrome"), shortcut("Notepad")],
            vec![
                store("google chrome", "chrome.exe"),
                store("Calculator", CALC_ID),
                store("Calculator", "other!app"),
            ],
        );
        assert_eq!(names(&merged), ["Google Chrome", "Notepad", "Calculator"]);
        assert_eq!(merged[0].source, AppSource::Shortcut);
        assert_eq!(merged[2].launch, AppLaunch::AppsFolder(CALC_ID.into()));
    }

    #[test]
    fn start_menu_roots_come_from_both_machine_and_user_folders() {
        let roots = start_menu_roots(Some("C:\\ProgramData".into()), Some("C:\\Roaming".into()));
        let tail = |base: &str| {
            Path::new(base)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        };
        assert_eq!(roots, [tail("C:\\ProgramData"), tail("C:\\Roaming")]);
        assert_eq!(start_menu_roots(None, Some("C:\\Roaming".into())).len(), 1);
        assert!(start_menu_roots(None, None).is_empty());
    }

    #[test]
    fn a_new_provider_is_the_apps_provider_and_lists_nothing() {
        let provider = AppsProvider::default();
        assert_eq!(provider.id(), "apps");
        let mut found = Vec::new();
        provider.search(&Query::new("a"), &mut found);
        assert!(found.is_empty());
    }

    #[test]
    fn chr_ranks_prefix_then_word_prefix_then_fuzzy() {
        let engine = engine_with(vec![
            shortcut("Google Chrome"),
            shortcut("Chrome Remote Desktop"),
            shortcut("Character Map"),
        ]);
        let titles: Vec<String> = engine
            .search("chr")
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(
            titles,
            ["Chrome Remote Desktop", "Google Chrome", "Character Map"]
        );
    }

    #[test]
    fn the_matched_tiers_are_prefix_word_prefix_and_fuzzy() {
        let provider = AppsProvider::new();
        provider.replace(vec![
            shortcut("Google Chrome"),
            shortcut("Chrome Remote Desktop"),
            shortcut("Character Map"),
        ]);
        let mut found = Vec::new();
        provider.search(&Query::new("chr"), &mut found);
        let tiers: Vec<Tier> = found.iter().map(|c| c.matched.tier).collect();
        assert_eq!(tiers, [Tier::WordPrefix, Tier::Prefix, Tier::Fuzzy]);
    }

    #[test]
    fn a_picked_app_ranks_first_for_the_same_query() {
        let engine = engine_with(vec![
            shortcut("Google Chrome"),
            shortcut("Chrome Remote Desktop"),
            shortcut("Character Map"),
        ]);
        assert_eq!(engine.search("chr")[0].title, "Chrome Remote Desktop");
        engine.execute("app:google chrome", false, 1_000);
        assert_eq!(engine.search("chr")[0].title, "Google Chrome");
    }

    #[test]
    fn a_shortcut_opens_the_file_and_reveals_it_as_the_alternate() {
        let engine = engine_with(vec![shortcut("Notepad")]);
        let item = &engine.search("note")[0];
        assert_eq!(item.id, "app:notepad");
        assert_eq!(item.subtitle, "Application");
        assert_eq!(item.kind, Kind::App);
        let path = "C:\\Menu\\Notepad.lnk".to_string();
        assert_eq!(
            engine.execute("app:notepad", false, 1),
            Outcome::Run {
                action: Action::Open {
                    target: path.clone()
                },
                hide: true
            }
        );
        assert_eq!(
            engine.execute("app:notepad", true, 2),
            Outcome::Run {
                action: Action::Reveal { path },
                hide: true
            }
        );
    }

    #[test]
    fn a_store_app_launches_through_the_apps_folder() {
        let engine = engine_with(vec![store("Calculator", CALC_ID)]);
        engine.search("calc");
        let launch = Action::Launch {
            program: "explorer.exe".into(),
            args: vec![format!("shell:AppsFolder\\{CALC_ID}")],
        };
        let run = Outcome::Run {
            action: launch,
            hide: true,
        };
        assert_eq!(engine.execute("app:calculator", false, 1), run);
        // No alternate action: Shift+Enter runs the same launch.
        assert_eq!(engine.execute("app:calculator", true, 2), run);
    }

    #[test]
    fn finds_an_app_by_its_id_as_a_search_does() {
        let provider = AppsProvider::new();
        provider.replace(vec![shortcut("Notepad"), store("Calculator", CALC_ID)]);
        for (name, id) in [("Notepad", "app:notepad"), ("Calculator", "app:calculator")] {
            let mut found = Vec::new();
            provider.search(&Query::new(name), &mut found);
            let expected = found.pop().map(|c| Candidate {
                matched: BY_ID,
                ..c
            });
            assert_eq!(expected.as_ref().map(|c| c.item.id.as_str()), Some(id));
            assert_eq!(provider.lookup(id, &fold(name)), expected);
        }
        assert!(provider
            .lookup("app:notepad", "note")
            .unwrap()
            .alt_action
            .is_some());
        assert_eq!(provider.lookup("app:paint", "paint"), None);
        provider.replace(Vec::new());
        assert_eq!(provider.lookup("app:notepad", "note"), None);
    }

    #[test]
    fn the_icon_source_is_the_shortcut_path_or_the_apps_folder_name() {
        assert_eq!(
            shortcut("Notepad").launch.icon_source(),
            "C:\\Menu\\Notepad.lnk"
        );
        assert_eq!(
            store("Calculator", CALC_ID).launch.icon_source(),
            format!("shell:AppsFolder\\{CALC_ID}")
        );
        let provider = AppsProvider::new();
        provider.replace(vec![shortcut("Notepad"), store("Calculator", CALC_ID)]);
        assert_eq!(
            provider.icon_sources(),
            [
                "C:\\Menu\\Notepad.lnk".to_string(),
                format!("shell:AppsFolder\\{CALC_ID}")
            ]
        );
        provider.replace(Vec::new());
        assert!(provider.icon_sources().is_empty());
    }

    #[test]
    fn an_app_carries_its_stored_icon_in_search_and_lookup_alike() {
        let icons = Arc::new(IconStore::new(None));
        icons.put("C:\\Menu\\Notepad.lnk", &sample_png(10)).unwrap();
        icons
            .put(&format!("shell:AppsFolder\\{CALC_ID}"), &sample_png(20))
            .unwrap();
        let provider = AppsProvider::with_icons(icons.clone());
        provider.replace(vec![
            shortcut("Notepad"),
            store("Calculator", CALC_ID),
            shortcut("Paint"),
        ]);
        let expected = [
            ("Notepad", "app:notepad", icons.get("C:\\Menu\\Notepad.lnk")),
            (
                "Calculator",
                "app:calculator",
                icons.get(&format!("shell:AppsFolder\\{CALC_ID}")),
            ),
            ("Paint", "app:paint", None),
        ];
        for (name, id, icon) in expected {
            let mut found = Vec::new();
            provider.search(&Query::new(name), &mut found);
            assert_eq!(found.len(), 1, "{name}");
            let searched = found.pop().unwrap().item;
            let looked_up = provider.lookup(id, &fold(name)).unwrap().item;
            assert_eq!(searched.icon, icon, "{name}");
            assert_eq!(looked_up, searched, "{name}");
        }
        let notepad = provider.lookup("app:notepad", "note").unwrap().item;
        assert!(notepad
            .icon
            .unwrap()
            .starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_ne!(
            icons.get("C:\\Menu\\Notepad.lnk"),
            icons.get(&format!("shell:AppsFolder\\{CALC_ID}"))
        );
    }

    #[test]
    fn an_icon_stored_after_the_index_shows_on_the_next_search() {
        let icons = Arc::new(IconStore::new(None));
        let provider = AppsProvider::with_icons(icons.clone());
        provider.replace(vec![shortcut("Notepad")]);
        let icon = || {
            let mut found = Vec::new();
            provider.search(&Query::new("note"), &mut found);
            found.pop().unwrap().item.icon
        };
        assert_eq!(icon(), None);
        icons.put("C:\\Menu\\Notepad.lnk", &sample_png(10)).unwrap();
        assert_eq!(icon(), icons.get("C:\\Menu\\Notepad.lnk"));
        assert!(icon().is_some());
    }

    #[test]
    fn search_and_the_empty_query_never_ask_for_an_icon() {
        let icons = Arc::new(IconStore::new(None));
        let apps = Arc::new(AppsProvider::with_icons(icons.clone()));
        apps.replace(vec![shortcut("Notepad"), store("Calculator", CALC_ID)]);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(apps.clone()));
        let asked = Cell::new(0);
        let extract = |_: &str| {
            asked.set(asked.get() + 1);
            Ok(sample_png(1))
        };
        IconWork::new().run(&icons, &apps.icon_sources(), extract, || {}, |_| {});
        assert_eq!(asked.get(), 2);
        assert!(engine.search("note")[0].icon.is_some());
        engine.execute("app:notepad", false, 1);
        engine.search("calc");
        engine.execute("app:calculator", false, 2);
        let recent = engine.search("");
        assert_eq!(recent.len(), 2);
        assert!(recent.iter().all(|item| item.icon.is_some()));
        for query in ["n", "notepad", "zzz", " ", ""] {
            engine.search(query);
        }
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn replace_swaps_the_index_without_a_mixed_or_failed_search() {
        let provider = Arc::new(AppsProvider::new());
        let list = |prefix: &str| -> Vec<AppEntry> {
            (0..50)
                .map(|n| shortcut(&format!("x{prefix}{n}")))
                .collect()
        };
        provider.replace(list("a"));
        let writer = {
            let provider = Arc::clone(&provider);
            std::thread::spawn(move || {
                for round in 0..300 {
                    provider.replace(list(if round % 2 == 0 { "b" } else { "a" }));
                }
            })
        };
        let query = Query::new("x");
        for _ in 0..300 {
            let mut found = Vec::new();
            provider.search(&query, &mut found);
            assert_eq!(found.len(), 50);
            let first = &found[0].item.id[5..6];
            assert!(found.iter().all(|c| &c.item.id[5..6] == first));
        }
        writer.join().unwrap();
    }
}
