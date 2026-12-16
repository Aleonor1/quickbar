//! The search engine: asks every provider, ranks, remembers what ran.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::Mutex;

use crate::frecency::Usage;
use crate::item::{Action, InternalCommand, ResultItem};
use crate::matcher::Query;
use crate::provider::{Candidate, Provider};
use crate::settings::Settings;

/// A second execute of a candidate with `confirm` within this many seconds
/// runs it.
pub const CONFIRM_WINDOW_SECS: u64 = 5;

/// What the shell should do after `Engine::execute`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Perform `action`, then hide the window when `hide` is set.
    Run { action: Action, hide: bool },
    /// Ask first: show `message` and wait for a second execute.
    Confirm { message: String },
    /// The id is not in the latest results.
    Unknown,
}

pub struct Engine {
    providers: Vec<Box<dyn Provider>>,
    state: Mutex<State>,
}

struct State {
    settings: Settings,
    usage: Usage,
    /// The folded query of the latest search and its results, by id.
    last_query: String,
    last: HashMap<String, Candidate>,
    /// The candidate waiting for a confirming second execute, and since when.
    pending: Option<(String, u64)>,
    /// How many searches started, and which of them `last` holds.
    started: u64,
    stored: u64,
}

/// Tie-break order between providers; any other provider comes after these.
const PROVIDER_PRIORITY: [&str; 7] = [
    "apps",
    "windows",
    "commands",
    "system",
    "files",
    "everything",
    "clipboard",
];

impl Engine {
    pub fn new(settings: Settings) -> Self {
        Engine {
            providers: Vec::new(),
            state: Mutex::new(State {
                settings,
                usage: Usage::default(),
                last_query: String::new(),
                last: HashMap::new(),
                pending: None,
                started: 0,
                stored: 0,
            }),
        }
    }

    pub fn add_provider(&mut self, provider: Box<dyn Provider>) {
        self.providers.push(provider);
    }

    pub fn settings(&self) -> Settings {
        self.state.lock().unwrap().settings.clone()
    }

    /// Replaces the settings, e.g. after "Reload quickbar settings".
    pub fn set_settings(&self, settings: Settings) {
        self.state.lock().unwrap().settings = settings;
    }

    /// Replaces the learned usage, e.g. with the store loaded at startup.
    pub fn set_usage(&self, usage: Usage) {
        self.state.lock().unwrap().usage = usage;
    }

    /// Saves the learned usage to `path`.
    pub fn save_usage(&self, path: &Path) -> io::Result<()> {
        let usage = self.state.lock().unwrap().usage.clone();
        usage.save(path)
    }

    /// The ranked results for `text`; for an empty query, what the providers
    /// list on the empty bar, then the most-used items ("recent").
    pub fn search(&self, text: &str) -> Vec<ResultItem> {
        let query = Query::new(text);
        let seq = {
            let mut state = self.state.lock().unwrap();
            state.started += 1;
            state.started
        };
        let found = if query.is_empty() {
            self.empty_bar()
        } else {
            self.ranked(&query)
        };
        let items = found.iter().map(|c| c.item.clone()).collect();
        let mut state = self.state.lock().unwrap();
        // Searches overlap off the main thread: one that finishes after a
        // newer one keeps out of what Enter runs (the UI drops it too).
        if seq < state.stored {
            return items;
        }
        state.stored = seq;
        if state.last_query != query.folded() {
            // A confirm holds only while the same query is on screen.
            state.pending = None;
        }
        state.last_query = query.folded().to_string();
        state.last = found.into_iter().map(|c| (c.item.id.clone(), c)).collect();
        items
    }

    /// Runs the result `id` from the latest search at `now` (unix seconds):
    /// its alternate action when `alt` is set and it has one.
    pub fn execute(&self, id: &str, alt: bool, now: u64) -> Outcome {
        let mut guard = self.state.lock().unwrap();
        let state = &mut *guard;
        let pending = state.pending.take();
        let Some(candidate) = state.last.get(id).cloned() else {
            return Outcome::Unknown;
        };
        if let Some(message) = candidate.confirm {
            let confirmed = pending.is_some_and(|(waiting, since)| {
                waiting == id && now.saturating_sub(since) <= CONFIRM_WINDOW_SECS
            });
            if !confirmed {
                state.pending = Some((id.to_string(), now));
                return Outcome::Confirm { message };
            }
        }
        if candidate.remember {
            state.usage.record(id, &state.last_query, now);
        }
        let action = match candidate.alt_action {
            Some(alt_action) if alt => alt_action,
            _ => candidate.action,
        };
        // Reloading settings keeps the bar open to show how it went.
        let hide = action
            != Action::Internal {
                command: InternalCommand::ReloadSettings,
            };
        // So does the update check, to show its answer (QB-22).
        let hide = hide
            && action
                != Action::Internal {
                    command: InternalCommand::CheckForUpdates,
                };
        Outcome::Run { action, hide }
    }

    /// Every provider's candidates for `query`, with the provider's priority.
    fn collect(&self, query: &Query) -> Vec<(usize, Candidate)> {
        let mut found = Vec::new();
        for provider in &self.providers {
            let priority = PROVIDER_PRIORITY
                .iter()
                .position(|p| *p == provider.id())
                .unwrap_or(PROVIDER_PRIORITY.len());
            let mut out = Vec::new();
            provider.search(query, &mut out);
            found.extend(out.into_iter().map(|c| (priority, c)));
        }
        found
    }

    fn ranked(&self, query: &Query) -> Vec<Candidate> {
        let found = self.collect(query);
        let state = self.state.lock().unwrap();
        // Every weight decays by the same factor over time, so weights taken
        // at the latest use order exactly like weights taken now.
        let now = state.usage.latest();
        let mut keyed: Vec<_> = found
            .into_iter()
            .map(|(priority, c)| {
                let picks = state.usage.picks(&c.item.id, query.folded());
                (picks, state.usage.weight(&c.item.id, now), priority, c)
            })
            .collect();
        keyed.sort_by(
            |(picks_a, weight_a, priority_a, a), (picks_b, weight_b, priority_b, b)| {
                b.pinned
                    .cmp(&a.pinned)
                    .then(picks_b.cmp(picks_a))
                    .then(b.matched.tier.cmp(&a.matched.tier))
                    .then(b.boost.cmp(&a.boost))
                    .then(weight_b.total_cmp(weight_a))
                    .then(b.matched.score.cmp(&a.matched.score))
                    .then(priority_a.cmp(priority_b))
                    .then(b.order.cmp(&a.order))
                    .then(a.item.title.cmp(&b.item.title))
            },
        );
        let (fallbacks, ranked): (Vec<_>, Vec<_>) =
            keyed.into_iter().map(|(.., c)| c).partition(|c| c.fallback);
        ranked
            .into_iter()
            .take(state.settings.max_results)
            .chain(fallbacks)
            .collect()
    }

    /// Every provider's empty-bar candidates in registration order, then the
    /// recent items not listed already.
    fn empty_bar(&self) -> Vec<Candidate> {
        let mut found = Vec::new();
        for provider in &self.providers {
            provider.empty(&mut found);
        }
        let listed: HashSet<String> = found.iter().map(|c| c.item.id.clone()).collect();
        found.extend(self.recent(&listed));
        found
    }

    /// The most-used items a typed query picked, each found again by its id
    /// and that query without a search; ids no provider has any more are
    /// skipped (and kept in usage: a Store app can come back), and so are the
    /// `listed` ids.
    fn recent(&self, listed: &HashSet<String>) -> Vec<Candidate> {
        let (wanted, max) = {
            let state = self.state.lock().unwrap();
            let usage = &state.usage;
            let wanted: Vec<(String, String)> = usage
                .most_used(usage.latest())
                .into_iter()
                .filter_map(|id| Some((id.to_string(), usage.best_query(id)?.to_string())))
                .collect();
            (wanted, state.settings.max_results)
        };
        let mut recent = Vec::new();
        for (id, query) in wanted {
            if recent.len() == max {
                break;
            }
            if listed.contains(&id) {
                continue;
            }
            recent.extend(self.providers.iter().find_map(|p| p.lookup(&id, &query)));
        }
        recent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::AppsProvider;
    use crate::calc::CalcProvider;
    use crate::clipboard::ClipboardProvider;
    use crate::commands::CommandsProvider;
    use crate::everything::EverythingProvider;
    use crate::files::{FileEntry, FileProvider};
    use crate::item::Kind;
    use crate::matcher::{score, Match, Target, Tier};
    use crate::provider::tests::item;
    use crate::system::SystemProvider;
    use crate::tests::temp_dir;
    use crate::web::WebProvider;
    use crate::windows::{WindowFacts, WindowsProvider};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc};
    use std::thread;

    /// Returns its candidates for any non-empty query, with the match given.
    struct Fixed {
        id: &'static str,
        candidates: Vec<Candidate>,
    }

    impl Provider for Fixed {
        fn id(&self) -> &'static str {
            self.id
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            if !query.is_empty() {
                out.extend(self.candidates.iter().cloned());
            }
        }
    }

    /// Matches its titles with the real matcher, and finds its ids.
    struct Titles(Vec<Candidate>);

    impl Provider for Titles {
        fn id(&self) -> &'static str {
            "apps"
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            for c in &self.0 {
                if let Some(matched) = score(query, &Target::new(&c.item.title)) {
                    out.push(Candidate {
                        matched,
                        ..c.clone()
                    });
                }
            }
        }

        fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
            self.0.iter().find(|c| c.item.id == id).cloned()
        }
    }

    /// `Titles`, counting its searches.
    struct Counted {
        titles: Titles,
        searches: Arc<AtomicUsize>,
    }

    impl Provider for Counted {
        fn id(&self) -> &'static str {
            self.titles.id()
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            self.searches.fetch_add(1, Ordering::SeqCst);
            self.titles.search(query, out);
        }

        fn lookup(&self, id: &str, query: &str) -> Option<Candidate> {
            self.titles.lookup(id, query)
        }
    }

    /// Finds `a:<query>`; a search for "slow" says it started, then waits
    /// until the test lets it finish.
    struct Gate {
        started: Mutex<mpsc::Sender<()>>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl Provider for Gate {
        fn id(&self) -> &'static str {
            "apps"
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            if query.folded() == "slow" {
                self.started.lock().unwrap().send(()).unwrap();
                self.release.lock().unwrap().recv().unwrap();
            }
            out.push(cand(&format!("a:{}", query.folded()), Tier::Exact, 1));
        }
    }

    fn open(id: &str) -> Action {
        Action::Open { target: id.into() }
    }

    fn cand(id: &str, tier: Tier, score: u32) -> Candidate {
        Candidate::new(item(id, id), open(id), Match { tier, score })
    }

    fn engine(max_results: usize, providers: Vec<Box<dyn Provider>>) -> Engine {
        let mut engine = Engine::new(Settings {
            max_results,
            ..Settings::default()
        });
        for p in providers {
            engine.add_provider(p);
        }
        engine
    }

    fn fixed(id: &'static str, candidates: Vec<Candidate>) -> Box<dyn Provider> {
        Box::new(Fixed { id, candidates })
    }

    fn ids(results: &[ResultItem]) -> Vec<&str> {
        results.iter().map(|r| r.id.as_str()).collect()
    }

    fn run(engine: &Engine, id: &str, now: u64) -> Outcome {
        engine.execute(id, false, now)
    }

    #[test]
    fn ranks_by_tier_then_score_then_provider_then_title() {
        let engine = engine(
            8,
            vec![
                fixed(
                    "files",
                    vec![
                        cand("f:sub", Tier::Substring, 50),
                        cand("f:tie", Tier::Prefix, 10),
                    ],
                ),
                fixed("zzz", vec![cand("z:tie", Tier::Prefix, 10)]),
                fixed(
                    "apps",
                    vec![
                        cand("a:b-tie", Tier::Prefix, 10),
                        cand("a:a-tie", Tier::Prefix, 10),
                        cand("a:prefix-high", Tier::Prefix, 90),
                        cand("a:exact", Tier::Exact, 1),
                    ],
                ),
            ],
        );
        assert_eq!(
            ids(&engine.search("x")),
            [
                "a:exact",
                "a:prefix-high",
                "a:a-tie",
                "a:b-tie",
                "f:tie",
                "z:tie",
                "f:sub"
            ]
        );
    }

    #[test]
    fn a_providers_own_order_breaks_ties_after_priority_and_before_the_title() {
        let ordered = |id: &str, score: u32, order: u32| Candidate {
            order,
            ..cand(id, Tier::Prefix, score)
        };
        let files = vec![
            ordered("f:a", 10, 0),
            ordered("f:b", 10, 7),
            ordered("f:c", 11, 0),
        ];
        let apps = vec![cand("a:z", Tier::Prefix, 10)];
        let engine = engine(8, vec![fixed("files", files), fixed("apps", apps)]);
        assert_eq!(ids(&engine.search("x")), ["f:c", "a:z", "f:b", "f:a"]);
    }

    #[test]
    fn provider_priority_is_apps_commands_system_files_clipboard() {
        let providers = ["clipboard", "files", "system", "commands", "apps"]
            .into_iter()
            .map(|p| fixed(p, vec![cand(&format!("{p}:x"), Tier::Prefix, 1)]))
            .collect();
        let engine = engine(8, providers);
        assert_eq!(
            ids(&engine.search("x")),
            ["apps:x", "commands:x", "system:x", "files:x", "clipboard:x"]
        );
    }

    #[test]
    fn pinned_comes_first_and_fallbacks_last_whatever_their_tier() {
        let pinned = Candidate {
            pinned: true,
            ..cand("calc", Tier::Fuzzy, 0)
        };
        let fallback = Candidate {
            fallback: true,
            ..cand("web:search", Tier::Exact, 99)
        };
        let engine = engine(
            8,
            vec![fixed(
                "apps",
                vec![fallback, cand("a:exact", Tier::Exact, 1), pinned],
            )],
        );
        assert_eq!(ids(&engine.search("x")), ["calc", "a:exact", "web:search"]);
    }

    #[test]
    fn a_boosted_candidate_ranks_first_in_its_tier_and_learned_picks_still_win() {
        let boosted = |id: &str, tier: Tier| Candidate {
            boost: true,
            ..cand(id, tier, 1)
        };
        let engine = engine(
            8,
            vec![
                fixed(
                    "apps",
                    vec![
                        cand("a:used", Tier::Exact, 99),
                        cand("a:prefix", Tier::Prefix, 99),
                    ],
                ),
                fixed(
                    "windows",
                    vec![
                        boosted("w:exact", Tier::Exact),
                        boosted("w:sub", Tier::Substring),
                    ],
                ),
            ],
        );
        // Used before, for another query: a weight, but no pick for "x".
        let mut usage = Usage::default();
        usage.record("a:used", "other", 10);
        engine.set_usage(usage);
        assert_eq!(
            ids(&engine.search("x")),
            ["w:exact", "a:used", "a:prefix", "w:sub"]
        );
        // Picked for this query: the pick outranks the boost.
        engine.search("x");
        assert!(matches!(run(&engine, "a:used", 20), Outcome::Run { .. }));
        assert_eq!(
            ids(&engine.search("x")),
            ["a:used", "w:exact", "a:prefix", "w:sub"]
        );
    }

    #[test]
    fn windows_break_a_tie_after_apps_and_before_commands() {
        let providers = ["commands", "windows", "apps"]
            .into_iter()
            .map(|p| fixed(p, vec![cand(&format!("{p}:x"), Tier::Prefix, 1)]))
            .collect();
        let engine = engine(8, providers);
        assert_eq!(
            ids(&engine.search("x")),
            ["apps:x", "windows:x", "commands:x"]
        );
    }

    #[test]
    fn returns_at_most_max_results_plus_the_fallbacks() {
        let fallback = Candidate {
            fallback: true,
            ..cand("web:search", Tier::Fuzzy, 0)
        };
        let engine = engine(
            2,
            vec![fixed(
                "apps",
                vec![
                    cand("a:1", Tier::Exact, 3),
                    cand("a:2", Tier::Exact, 2),
                    cand("a:3", Tier::Exact, 1),
                    fallback,
                ],
            )],
        );
        assert_eq!(ids(&engine.search("x")), ["a:1", "a:2", "web:search"]);
        engine.set_settings(Settings {
            max_results: 1,
            ..Settings::default()
        });
        assert_eq!(engine.settings().max_results, 1);
        assert_eq!(ids(&engine.search("x")), ["a:1", "web:search"]);
    }

    #[test]
    fn an_executed_item_ranks_first_for_its_query_and_wins_its_tier_for_others() {
        let engine = engine(
            8,
            vec![fixed(
                "apps",
                vec![
                    cand("a:exact", Tier::Exact, 1),
                    cand("a:sub-low", Tier::Substring, 10),
                    cand("a:sub-high", Tier::Substring, 20),
                ],
            )],
        );
        assert_eq!(
            ids(&engine.search("ch")),
            ["a:exact", "a:sub-high", "a:sub-low"]
        );
        assert!(matches!(
            run(&engine, "a:sub-low", 1_000),
            Outcome::Run { .. }
        ));
        assert_eq!(
            ids(&engine.search("CH ")),
            ["a:sub-low", "a:exact", "a:sub-high"]
        );
        assert_eq!(
            ids(&engine.search("chr")),
            ["a:exact", "a:sub-low", "a:sub-high"]
        );
    }

    #[test]
    fn learned_items_rank_by_picks_and_recency_ranks_by_decayed_weight() {
        let mut usage = Usage::default();
        usage.record("a:once", "x", 10);
        usage.record("a:twice", "x", 10);
        usage.record("a:twice", "x", 10);
        // Two uses long ago weigh less than one use now.
        usage.record("a:old", "y", 10);
        usage.record("a:old", "y", 10);
        usage.record("a:new", "y", 10 + 30 * 24 * 60 * 60);
        let engine = engine(
            8,
            vec![fixed(
                "apps",
                vec![
                    cand("a:exact", Tier::Exact, 1),
                    cand("a:once", Tier::Fuzzy, 1),
                    cand("a:twice", Tier::Fuzzy, 1),
                    cand("a:old", Tier::Prefix, 1),
                    cand("a:new", Tier::Prefix, 1),
                ],
            )],
        );
        engine.set_usage(usage);
        assert_eq!(
            ids(&engine.search("x")),
            ["a:twice", "a:once", "a:exact", "a:new", "a:old"]
        );
    }

    #[test]
    fn an_empty_query_lists_the_most_used_items() {
        let titles = ["Chrome", "Code", "Calculator"].map(|t| {
            Candidate::new(
                item(&format!("app:{t}"), t),
                open(t),
                Match {
                    tier: Tier::Exact,
                    score: 0,
                },
            )
        });
        let engine = engine(8, vec![Box::new(Titles(titles.to_vec()))]);
        assert!(engine.search("").is_empty());

        let mut usage = Usage::default();
        for _ in 0..5 {
            usage.record("app:Uninstalled", "unin", 100);
        }
        for _ in 0..3 {
            usage.record("app:Chrome", "chr", 100);
        }
        usage.record("app:Code", "co", 100);
        engine.set_usage(usage);
        assert_eq!(ids(&engine.search("")), ["app:Chrome", "app:Code"]);
        assert!(matches!(run(&engine, "app:Code", 200), Outcome::Run { .. }));

        engine.set_settings(Settings {
            max_results: 1,
            ..Settings::default()
        });
        assert_eq!(ids(&engine.search("  ")), ["app:Chrome"]);
    }

    #[test]
    fn an_empty_query_finds_the_recent_items_without_searching_the_providers() {
        let searches = Arc::new(AtomicUsize::new(0));
        let counted = |prefix: &str, title: &str| -> Box<dyn Provider> {
            let candidates = (0..4)
                .map(|i| {
                    let title = format!("{title} {i}");
                    let item = item(&format!("{prefix}:{i}"), &title);
                    Candidate::new(
                        item,
                        open(&title),
                        Match {
                            tier: Tier::Exact,
                            score: 0,
                        },
                    )
                })
                .collect();
            Box::new(Counted {
                titles: Titles(candidates),
                searches: Arc::clone(&searches),
            })
        };
        let engine = engine(8, vec![counted("app", "App"), counted("file", "File")]);
        // Eight items the providers know, the first used most, below forty
        // used more that no provider returns any more.
        let found = [
            "file:0", "app:0", "file:1", "app:1", "file:2", "app:2", "file:3", "app:3",
        ];
        let mut usage = Usage::default();
        for (rank, id) in found.iter().enumerate() {
            let (kind, n) = id.split_once(':').unwrap();
            for _ in rank..found.len() {
                usage.record(id, &format!("{kind} {n}"), 100);
            }
        }
        for gone in 0..40 {
            for _ in 0..10 {
                usage.record(&format!("file:gone{gone}"), &format!("gone {gone}"), 100);
            }
        }
        engine.set_usage(usage);
        assert_eq!(ids(&engine.search("")), found);
        assert_eq!(searches.load(Ordering::SeqCst), 0);
        // A typed query still searches each provider once.
        assert_eq!(ids(&engine.search("app 0")), ["app:0"]);
        assert_eq!(searches.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn an_empty_query_lists_a_run_clear_command_and_a_typed_address() {
        let settings = Settings::default();
        let mut engine = Engine::new(settings.clone());
        engine.add_provider(Box::new(ClipboardProvider::new(50, Box::new(|| 1))));
        let web = WebProvider::new(&settings.web_search_name, &settings.web_search_url);
        engine.add_provider(Box::new(web));
        for (query, id) in [
            ("clear clipboard", "cmd:clear-clipboard"),
            ("github.com", "web:open"),
        ] {
            engine.search(query);
            assert!(matches!(run(&engine, id, 10), Outcome::Run { .. }));
        }
        let recent: Vec<(String, String)> = engine
            .search("")
            .into_iter()
            .map(|item| (item.id, item.title))
            .collect();
        let expected = [
            ("cmd:clear-clipboard", "Clear clipboard history"),
            ("web:open", "Open https://github.com"),
        ]
        .map(|(id, title)| (id.to_string(), title.to_string()));
        assert_eq!(recent, expected);
        let github = Action::Open {
            target: "https://github.com".into(),
        };
        assert_eq!(
            run(&engine, "web:open", 20),
            Outcome::Run {
                action: github,
                hide: true
            }
        );
    }

    /// Lists its candidates on the empty bar and finds them by id; a typed
    /// query finds nothing.
    struct Bar {
        id: &'static str,
        listed: Vec<Candidate>,
    }

    impl Provider for Bar {
        fn id(&self) -> &'static str {
            self.id
        }

        fn search(&self, _query: &Query, _out: &mut Vec<Candidate>) {}

        fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
            self.listed.iter().find(|c| c.item.id == id).cloned()
        }

        fn empty(&self, out: &mut Vec<Candidate>) {
            out.extend(self.listed.iter().cloned());
        }
    }

    fn bar(id: &'static str, ids: &[&str]) -> Box<dyn Provider> {
        let listed = ids.iter().map(|id| cand(id, Tier::Exact, 0)).collect();
        Box::new(Bar { id, listed })
    }

    // QB-18 criterion 1.
    #[test]
    fn an_empty_query_lists_the_empty_bar_candidates_in_registration_order_then_the_recent_items() {
        let apps = ["app:A", "app:B", "app:C"].map(|id| cand(id, Tier::Exact, 0));
        let engine = engine(
            8,
            vec![
                bar("clipboard", &["clip:1", "clip:2"]),
                Box::new(Titles(apps.to_vec())),
                // Registered last with the first priority: still listed last.
                bar("apps", &["late:1"]),
            ],
        );
        assert_eq!(ids(&engine.search("")), ["clip:1", "clip:2", "late:1"]);

        // Three recent ids, and the first listed id used most of all.
        let mut usage = Usage::default();
        for (uses, id) in [(5, "clip:1"), (3, "app:A"), (2, "app:B"), (1, "app:C")] {
            for _ in 0..uses {
                usage.record(id, "q", 100);
            }
        }
        engine.set_usage(usage);
        let empty_bar = ["clip:1", "clip:2", "late:1", "app:A", "app:B", "app:C"];
        assert_eq!(ids(&engine.search("")), empty_bar);
        // Each of them runs like any result.
        assert_eq!(
            run(&engine, "clip:2", 200),
            Outcome::Run {
                action: open("clip:2"),
                hide: true
            }
        );

        // A typed query lists none of the empty bar.
        assert_eq!(ids(&engine.search("app")), ["app:A", "app:B", "app:C"]);

        // The recent part keeps its limit, and a listed id takes none of it.
        engine.set_settings(Settings {
            max_results: 2,
            ..Settings::default()
        });
        assert_eq!(ids(&engine.search("")), empty_bar[..5]);
    }

    // QB-18 journey J9 in the core, with the providers EPIC-2 added: registered
    // in the order `src-tauri/src/providers.rs` registers them (the clipboard
    // provider comes from `platform/clipboard.rs`). Only the clipboard lists on
    // the empty bar, above the recent items; a window has no row there.
    #[test]
    fn the_providers_the_shell_registers_list_the_copies_first_on_the_empty_bar() {
        let settings = Settings::default();
        let mut engine = Engine::new(settings.clone());
        engine.add_provider(Box::new(CommandsProvider::new()));
        engine.add_provider(Box::new(SystemProvider::new()));
        let web = WebProvider::new(&settings.web_search_name, &settings.web_search_url);
        engine.add_provider(Box::new(web));
        let clipboard = ClipboardProvider::new(settings.clipboard_history_size, Box::new(|| 1))
            .on_empty_bar(settings.clipboard_on_empty_bar);
        let clipboard = Arc::new(clipboard);
        engine.add_provider(Box::new(Arc::clone(&clipboard)));
        engine.add_provider(Box::new(Arc::new(AppsProvider::new())));
        let windows = WindowsProvider::new(1);
        windows.publish(vec![WindowFacts {
            handle: 0x1A2B,
            title: "Book1 - Excel".into(),
            class_name: "XLMAIN".into(),
            exe_path: "C:\\Office\\EXCEL.EXE".into(),
            pid: 4242,
            visible: true,
            ..WindowFacts::default()
        }]);
        engine.add_provider(Box::new(Arc::new(windows)));
        let files = FileProvider::new(Box::new(|| 1), None);
        engine.add_provider(Box::new(Arc::new(files)));
        let everything = Arc::new(EverythingProvider::new(Vec::new(), Box::new(|| 1), None));
        let seen = FileEntry {
            path: Path::new("/d/budget.xlsx").to_path_buf(),
            name: "budget.xlsx".into(),
            is_dir: false,
            modified: 0,
        };
        everything.publish("budget", vec![seen]);
        engine.add_provider(Box::new(Arc::clone(&everything)));
        engine.add_provider(Box::new(CalcProvider));
        assert!(engine.search("").is_empty());

        engine.search("quit");
        assert!(matches!(run(&engine, "cmd:quit", 10), Outcome::Run { .. }));
        for text in ["alpha", "beta"] {
            clipboard.push(text);
        }
        let titles: Vec<String> = engine.search("").into_iter().map(|i| i.title).collect();
        assert_eq!(titles, ["beta", "alpha", "Quit quickbar"]);

        // A file Everything answered with is a recent item once it was run.
        engine.search("budget");
        assert!(matches!(
            run(&engine, "file:/d/budget.xlsx", 11),
            Outcome::Run { .. }
        ));
        let titles: Vec<String> = engine.search("").into_iter().map(|i| i.title).collect();
        assert_eq!(titles, ["beta", "alpha", "budget.xlsx", "Quit quickbar"]);
        assert!(!titles.iter().any(|title| title.contains("Book1")));
    }

    #[test]
    fn a_confirm_candidate_asks_first_and_runs_on_a_second_execute_within_5_seconds() {
        let restart = Candidate {
            confirm: Some("Press Enter again to restart".into()),
            ..cand("sys:restart", Tier::Prefix, 1)
        };
        let engine = engine(
            8,
            vec![fixed(
                "system",
                vec![restart, cand("sys:lock", Tier::Prefix, 1)],
            )],
        );
        engine.search("re");
        let ask = Outcome::Confirm {
            message: "Press Enter again to restart".into(),
        };
        assert_eq!(CONFIRM_WINDOW_SECS, 5);
        assert_eq!(run(&engine, "sys:restart", 100), ask);
        assert!(matches!(
            run(&engine, "sys:restart", 104),
            Outcome::Run { .. }
        ));
        assert_eq!(run(&engine, "sys:restart", 105), ask);
        assert!(matches!(
            run(&engine, "sys:restart", 110),
            Outcome::Run { .. }
        ));
        assert_eq!(run(&engine, "sys:restart", 200), ask);
        assert_eq!(run(&engine, "sys:restart", 206), ask);
        assert!(matches!(
            run(&engine, "sys:restart", 207),
            Outcome::Run { .. }
        ));
        // Running something else in between asks again.
        assert_eq!(run(&engine, "sys:restart", 300), ask);
        assert!(matches!(run(&engine, "sys:lock", 301), Outcome::Run { .. }));
        assert_eq!(run(&engine, "sys:restart", 302), ask);
    }

    #[test]
    fn a_search_that_finishes_after_a_newer_one_keeps_out_of_the_latest_results() {
        let (started, wait_started) = mpsc::channel();
        let (release, wait_release) = mpsc::channel();
        let gate = Gate {
            started: Mutex::new(started),
            release: Mutex::new(wait_release),
        };
        let engine = Arc::new(engine(8, vec![Box::new(gate)]));
        let older = {
            let engine = Arc::clone(&engine);
            thread::spawn(move || engine.search("slow"))
        };
        wait_started.recv().unwrap();
        assert_eq!(ids(&engine.search("fast")), ["a:fast"]);
        release.send(()).unwrap();
        assert_eq!(ids(&older.join().unwrap()), ["a:slow"]);
        // Enter runs what the latest search listed, not the older one.
        assert_eq!(run(&engine, "a:slow", 1), Outcome::Unknown);
        assert!(matches!(run(&engine, "a:fast", 2), Outcome::Run { .. }));
    }

    #[test]
    fn a_new_query_drops_a_pending_confirm() {
        let restart = Candidate {
            confirm: Some("Press Enter again to restart".into()),
            ..cand("sys:restart", Tier::Prefix, 1)
        };
        let engine = engine(8, vec![fixed("system", vec![restart])]);
        let ask = Outcome::Confirm {
            message: "Press Enter again to restart".into(),
        };
        engine.search("restart");
        assert_eq!(run(&engine, "sys:restart", 100), ask);
        // The index re-runs the same query: the confirm still holds.
        engine.search("Restart ");
        assert!(matches!(
            run(&engine, "sys:restart", 101),
            Outcome::Run { .. }
        ));

        assert_eq!(run(&engine, "sys:restart", 200), ask);
        engine.search("restartx");
        engine.search("restart");
        assert_eq!(run(&engine, "sys:restart", 201), ask);
    }

    #[test]
    fn each_confirm_candidate_asks_on_its_own() {
        let confirm = |id: &str| Candidate {
            confirm: Some(format!("Press Enter again: {id}")),
            ..cand(id, Tier::Prefix, 1)
        };
        let engine = engine(
            8,
            vec![fixed(
                "system",
                vec![confirm("sys:restart"), confirm("sys:shutdown")],
            )],
        );
        engine.search("s");
        assert!(matches!(
            run(&engine, "sys:restart", 100),
            Outcome::Confirm { .. }
        ));
        assert_eq!(
            run(&engine, "sys:shutdown", 101),
            Outcome::Confirm {
                message: "Press Enter again: sys:shutdown".into()
            }
        );
    }

    #[test]
    fn an_unknown_id_is_unknown() {
        let engine = engine(8, vec![fixed("apps", vec![cand("a:1", Tier::Exact, 1)])]);
        assert_eq!(run(&engine, "a:1", 1), Outcome::Unknown);
        engine.search("x");
        assert_eq!(run(&engine, "a:missing", 1), Outcome::Unknown);
    }

    #[test]
    fn alt_runs_the_alternate_action_when_there_is_one() {
        let with_alt = Candidate {
            alt_action: Some(Action::Reveal {
                path: "C:\\a.txt".into(),
            }),
            ..cand("file:a", Tier::Exact, 1)
        };
        let engine = engine(
            8,
            vec![fixed(
                "files",
                vec![with_alt, cand("file:b", Tier::Exact, 1)],
            )],
        );
        engine.search("a");
        assert_eq!(
            engine.execute("file:a", true, 1),
            Outcome::Run {
                action: Action::Reveal {
                    path: "C:\\a.txt".into()
                },
                hide: true
            }
        );
        assert_eq!(
            engine.execute("file:a", false, 1),
            Outcome::Run {
                action: open("file:a"),
                hide: true
            }
        );
        assert_eq!(
            engine.execute("file:b", true, 1),
            Outcome::Run {
                action: open("file:b"),
                hide: true
            }
        );
    }

    #[test]
    fn a_candidate_that_is_not_remembered_is_not_learned() {
        let calc = Candidate {
            remember: false,
            ..cand("calc", Tier::Fuzzy, 1)
        };
        let engine = engine(
            8,
            vec![fixed("calc", vec![calc, cand("a:exact", Tier::Exact, 1)])],
        );
        engine.search("12");
        assert!(matches!(run(&engine, "calc", 1), Outcome::Run { .. }));
        assert_eq!(ids(&engine.search("12")), ["a:exact", "calc"]);
        assert!(engine.search("").is_empty());
    }

    #[test]
    fn quit_runs_from_the_commands_provider() {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(CommandsProvider::new()));
        let results = engine.search("quit");
        assert_eq!(results[0].title, "Quit quickbar");
        assert_eq!(results[0].kind, Kind::Command);
        assert_eq!(
            run(&engine, "cmd:quit", 1),
            Outcome::Run {
                action: Action::Internal {
                    command: InternalCommand::Quit
                },
                hide: true
            }
        );
    }

    #[test]
    fn reload_settings_keeps_the_window_open() {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(CommandsProvider::new()));
        engine.search("reload");
        assert_eq!(
            run(&engine, "cmd:reload", 1),
            Outcome::Run {
                action: Action::Internal {
                    command: InternalCommand::ReloadSettings
                },
                hide: false
            }
        );
    }

    #[test]
    fn check_for_updates_keeps_the_window_open() {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(CommandsProvider::new()));
        engine.search("update");
        assert_eq!(
            run(&engine, "cmd:update", 1),
            Outcome::Run {
                action: Action::Internal {
                    command: InternalCommand::CheckForUpdates
                },
                hide: false
            }
        );
    }

    #[test]
    fn saves_the_learned_usage() {
        let path = temp_dir("engine-usage").join("usage.json");
        let engine = engine(8, vec![fixed("apps", vec![cand("a:1", Tier::Exact, 1)])]);
        engine.search("Ch");
        run(&engine, "a:1", 42);
        engine.save_usage(&path).unwrap();
        let (usage, warning) = Usage::load(&path);
        assert_eq!(warning, None);
        assert_eq!(usage.picks("a:1", "ch"), 1);
    }
}
