//! Clipboard history: the last texts the user copied, in memory only, listed
//! when the query starts with "clip" and, the newest of them, on the empty
//! bar. Nothing here is ever written to a file or a log line, and `Debug`
//! never prints a text.

use std::collections::hash_map::RandomState;
use std::collections::VecDeque;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::{Mutex, OnceLock};

use crate::item::{Action, InternalCommand, Kind, ResultItem};
use crate::matcher::{score, Match, Query, Target, Tier};
use crate::provider::{Candidate, Provider, BY_ID};

/// The longest text the history keeps, in bytes.
pub const MAX_TEXT_BYTES: usize = 100 * 1024;

/// How many characters of a text a "clip <filter>" query matches against, so
/// a keystroke never folds a 100 KB text.
pub const MATCH_PREFIX_CHARS: usize = 1024;

/// The longest title, in characters, "..." included.
const TITLE_MAX_CHARS: usize = 80;

/// The match score of the newest item; older items score one lower each, so
/// the engine's sort by score keeps them newest first.
const NEWEST_SCORE: u32 = 1_000_000_000;

/// One remembered text and when it was copied (unix seconds).
pub struct ClipboardItem {
    pub text: String,
    pub copied_at: u64,
    /// The folded prefix of the text that filters match against, built once
    /// when the text is pushed.
    target: Target,
    /// The result id, worked out once: by `push` for the new copy, and by a
    /// listing for a copy that has none yet. Hashing every 100 KB text again
    /// on each listing would take over a millisecond.
    id: OnceLock<String>,
}

/// The remembered texts, newest first, at most `capacity` of them.
pub struct ClipboardHistory {
    capacity: usize,
    items: VecDeque<ClipboardItem>,
}

impl ClipboardHistory {
    pub fn new(capacity: usize) -> Self {
        ClipboardHistory {
            capacity,
            items: VecDeque::new(),
        }
    }

    /// Remembers `text` copied at `now`. Returns `false` when it is ignored:
    /// empty, whitespace only, over `MAX_TEXT_BYTES`, or no capacity. A text
    /// already stored moves to the top instead of repeating.
    pub fn push(&mut self, text: &str, now: u64) -> bool {
        if self.capacity == 0 || text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return false;
        }
        self.items.retain(|item| item.text != text);
        let prefix: String = text.chars().take(MATCH_PREFIX_CHARS).collect();
        self.items.push_front(ClipboardItem {
            text: text.to_string(),
            copied_at: now,
            target: Target::new(&prefix),
            id: OnceLock::new(),
        });
        self.items.truncate(self.capacity);
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The remembered items, newest first.
    pub fn items(&self) -> impl Iterator<Item = &ClipboardItem> {
        self.items.iter()
    }
}

impl fmt::Debug for ClipboardHistory {
    /// The number of items only: a text must never reach a log line.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClipboardHistory")
            .field("capacity", &self.capacity)
            .field("items", &self.items.len())
            .finish()
    }
}

/// What the shell found on the clipboard besides the text itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardFormatInfo {
    /// `ExcludeClipboardContentFromMonitorProcessing` is present.
    ExcludeFromMonitorProcessing,
    /// `CanIncludeInClipboardHistory` holds this DWORD.
    /// `None` when the format is present but its value could not be read.
    CanIncludeInHistory(Option<u32>),
}

/// Whether the shell must not read this clipboard content (password managers
/// set these formats).
pub fn should_skip(formats: &[ClipboardFormatInfo]) -> bool {
    formats.iter().any(|format| {
        matches!(
            format,
            ClipboardFormatInfo::ExcludeFromMonitorProcessing
                | ClipboardFormatInfo::CanIncludeInHistory(None | Some(0))
        )
    })
}

/// "just now", "2 min ago", "1 h ago", "3 d ago": how long ago `then` was.
pub fn relative_time(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    match secs {
        0..=59 => "just now".to_string(),
        60..=3_599 => format!("{} min ago", secs / 60),
        3_600..=86_399 => format!("{} h ago", secs / 3_600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

/// Lists the clipboard history for "clip" queries and on the empty bar.
pub struct ClipboardProvider {
    history: Mutex<ClipboardHistory>,
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    /// Keys the result ids, so an id is no digest of a text that anyone
    /// could test guesses against.
    id_key: u64,
    /// How many of the newest items the empty bar lists.
    on_empty_bar: usize,
}

impl ClipboardProvider {
    /// `clock` returns the current unix time in seconds; the shell owns it.
    pub fn new(capacity: usize, clock: Box<dyn Fn() -> u64 + Send + Sync>) -> Self {
        let id_key = RandomState::new().build_hasher().finish();
        Self::with_key(capacity, clock, id_key)
    }

    /// Like `new`, with the key of the result ids given (for tests).
    pub fn with_key(
        capacity: usize,
        clock: Box<dyn Fn() -> u64 + Send + Sync>,
        id_key: u64,
    ) -> Self {
        ClipboardProvider {
            history: Mutex::new(ClipboardHistory::new(capacity)),
            clock,
            id_key,
            on_empty_bar: 0,
        }
    }

    /// Lists the newest `n` items on the empty bar (`clipboardOnEmptyBar`);
    /// without it the empty bar lists none.
    pub fn on_empty_bar(self, n: usize) -> Self {
        ClipboardProvider {
            on_empty_bar: n,
            ..self
        }
    }

    /// Remembers `text` as copied now; see `ClipboardHistory::push`.
    pub fn push(&self, text: &str) -> bool {
        let now = (self.clock)();
        let mut history = self.history.lock().unwrap();
        let pushed = history.push(text, now);
        // Hashed here, on the listener thread, so no show or keystroke pays
        // for it.
        if let Some(newest) = history.items().next().filter(|_| pushed) {
            newest.id.get_or_init(|| text_id(self.id_key, text));
        }
        pushed
    }

    pub fn clear(&self) {
        self.history.lock().unwrap().clear();
    }
}

impl fmt::Debug for ClipboardProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClipboardProvider")
            .field("history", &*self.history.lock().unwrap())
            .finish()
    }
}

/// What follows "clip" when the query asks for the history: nothing for
/// "clip" and "clipboard", the rest for "clip <filter>". `None` otherwise.
fn history_filter(folded: &str) -> Option<&str> {
    if folded == "clip" || folded == "clipboard" {
        Some("")
    } else {
        folded.strip_prefix("clip ")
    }
}

/// An id for `text`, stable while `key` is: FNV-1a over its bytes, seeded
/// with `key`.
fn text_id(key: u64, text: &str) -> String {
    let hash = text
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64 ^ key, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("clip:{hash:016x}")
}

/// The first non-blank line, cut to `TITLE_MAX_CHARS` characters.
fn title_of(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_MAX_CHARS {
        return line.to_string();
    }
    let kept: String = line.chars().take(TITLE_MAX_CHARS - 3).collect();
    format!("{kept}...")
}

/// The log line for a failed execute of result `id`. A clipboard id is
/// derived from a copied text, and a web message embeds the typed address or
/// search URL, so neither reaches a log.
pub fn execute_log_line(id: &str, message: &str) -> String {
    if id.starts_with("clip:") {
        format!("execute clip:<redacted>: {message}")
    } else if id.starts_with("web:") {
        // The message is "Could not open <target>: <error>" and a target has
        // no whitespace; any other shape is dropped whole.
        match message
            .strip_prefix("Could not open ")
            .and_then(|rest| rest.split_once(": "))
        {
            Some((_, error)) => format!("execute {id}: {error}"),
            None => format!("execute {id}"),
        }
    } else {
        format!("execute {id}: {message}")
    }
}

fn candidate(item: &ClipboardItem, id_key: u64, now: u64, matched: Match) -> Candidate {
    let shown = ResultItem {
        id: item.id.get_or_init(|| text_id(id_key, &item.text)).clone(),
        title: title_of(&item.text),
        subtitle: format!(
            "{} characters \u{b7} copied {}",
            item.text.chars().count(),
            relative_time(item.copied_at, now)
        ),
        kind: Kind::Clipboard,
        icon: None,
    };
    let action = Action::CopyText {
        text: item.text.clone(),
    };
    Candidate {
        remember: false,
        ..Candidate::new(shown, action, matched)
    }
}

/// The quickbar command that empties the history; remembered like any
/// command.
fn clear_command(matched: Match) -> Candidate {
    let shown = ResultItem {
        id: "cmd:clear-clipboard".into(),
        title: "Clear clipboard history".into(),
        subtitle: "quickbar command".into(),
        kind: Kind::Command,
        icon: None,
    };
    let command = InternalCommand::ClearClipboardHistory;
    Candidate::new(shown, Action::Internal { command }, matched)
}

impl Provider for ClipboardProvider {
    fn id(&self) -> &'static str {
        "clipboard"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        let Some(filter) = history_filter(query.folded()) else {
            let clear = Target::new("Clear clipboard history");
            // A fuzzy hit would list the command for "clips".
            if let Some(matched) = score(query, &clear).filter(|m| m.tier > Tier::Fuzzy) {
                out.push(clear_command(matched));
            }
            return;
        };
        let now = (self.clock)();
        let filter = Query::new(filter);
        let history = self.history.lock().unwrap();
        for (age, item) in history.items().enumerate() {
            let tier = if filter.is_empty() {
                Some(Tier::Exact)
            } else {
                score(&filter, &item.target)
                    .map(|m| m.tier)
                    .filter(|tier| *tier > Tier::Fuzzy)
            };
            if let Some(tier) = tier {
                let matched = Match {
                    tier,
                    score: NEWEST_SCORE - age as u32,
                };
                out.push(candidate(item, self.id_key, now, matched));
            }
        }
    }

    /// Only the clear command: a copied text is never remembered.
    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        (id == "cmd:clear-clipboard").then(|| clear_command(BY_ID))
    }

    /// The newest `on_empty_bar` items, as "clip" lists them.
    fn empty(&self, out: &mut Vec<Candidate>) {
        let now = (self.clock)();
        let history = self.history.lock().unwrap();
        for (age, item) in history.items().enumerate().take(self.on_empty_bar) {
            let matched = Match {
                tier: Tier::Exact,
                score: NEWEST_SCORE - age as u32,
            };
            out.push(candidate(item, self.id_key, now, matched));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::settings::Settings;
    use crate::tests::temp_dir;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    const NOW: u64 = 1_000_000;

    fn texts(history: &ClipboardHistory) -> Vec<&str> {
        history.items().map(|i| i.text.as_str()).collect()
    }

    /// A provider whose clock the test moves.
    fn provider(capacity: usize) -> (Arc<ClipboardProvider>, Arc<AtomicU64>) {
        let clock = Arc::new(AtomicU64::new(NOW));
        let read = Arc::clone(&clock);
        let provider =
            ClipboardProvider::new(capacity, Box::new(move || read.load(Ordering::SeqCst)));
        (Arc::new(provider), clock)
    }

    fn search(provider: &ClipboardProvider, text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.search(&Query::new(text), &mut out);
        out
    }

    fn titles(found: &[Candidate]) -> Vec<&str> {
        found.iter().map(|c| c.item.title.as_str()).collect()
    }

    /// A provider that lists the newest `n` items on the empty bar, whose
    /// clock the test moves.
    fn listing(capacity: usize, n: usize) -> (Arc<ClipboardProvider>, Arc<AtomicU64>) {
        let clock = Arc::new(AtomicU64::new(NOW));
        let read = Arc::clone(&clock);
        let provider =
            ClipboardProvider::new(capacity, Box::new(move || read.load(Ordering::SeqCst)))
                .on_empty_bar(n);
        (Arc::new(provider), clock)
    }

    fn empty_bar(provider: &ClipboardProvider) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.empty(&mut out);
        out
    }

    // Criterion 1.
    #[test]
    fn push_ignores_empty_whitespace_and_oversized_text() {
        let mut history = ClipboardHistory::new(5);
        assert!(!history.push("", NOW));
        assert!(!history.push("   \n\t ", NOW));
        assert!(!history.push(&"a".repeat(MAX_TEXT_BYTES + 1), NOW));
        assert_eq!(history.items().count(), 0);
        assert!(history.push(&"a".repeat(MAX_TEXT_BYTES), NOW));
        assert_eq!(history.items().count(), 1);
    }

    #[test]
    fn the_size_limit_counts_bytes_not_characters() {
        let mut history = ClipboardHistory::new(5);
        // Two bytes per character: 51_201 characters is 102_402 bytes.
        assert!(!history.push(&"ș".repeat(MAX_TEXT_BYTES / 2 + 1), NOW));
        assert!(history.push(&"ș".repeat(MAX_TEXT_BYTES / 2), NOW));
    }

    #[test]
    fn a_duplicate_moves_to_the_top_with_the_new_time() {
        let mut history = ClipboardHistory::new(5);
        assert!(history.push("one", 1));
        assert!(history.push("two", 2));
        assert!(history.push("three", 3));
        assert!(history.push("one", 4));
        assert_eq!(texts(&history), ["one", "three", "two"]);
        assert_eq!(history.items().next().unwrap().copied_at, 4);
    }

    #[test]
    fn capacity_three_keeps_the_newest_three() {
        let mut history = ClipboardHistory::new(3);
        for (at, text) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
            assert!(history.push(text, at as u64));
        }
        assert_eq!(texts(&history), ["e", "d", "c"]);
    }

    #[test]
    fn a_history_without_capacity_keeps_nothing() {
        let mut history = ClipboardHistory::new(0);
        assert!(!history.push("one", NOW));
        assert_eq!(history.items().count(), 0);
    }

    #[test]
    fn clear_empties_the_history() {
        let mut history = ClipboardHistory::new(3);
        history.push("one", NOW);
        history.clear();
        assert_eq!(history.items().count(), 0);
    }

    // Criterion 6.
    #[test]
    fn debug_output_never_includes_a_text() {
        let (provider, _) = provider(3);
        provider.push("hunter2 secret");
        assert!(!format!("{provider:?}").contains("hunter2"));
        let mut history = ClipboardHistory::new(3);
        history.push("hunter2 secret", NOW);
        let shown = format!("{history:?}");
        assert!(!shown.contains("hunter2"));
        assert!(shown.contains('1'));
        // QB-18 criterion 5: listing it on the empty bar changes nothing.
        let (on_bar, _) = listing(3, 3);
        on_bar.push("hunter2 secret");
        assert_eq!(empty_bar(&on_bar).len(), 1);
        assert!(!format!("{on_bar:?}").contains("hunter2"));
    }

    // Criterion 3.
    #[test]
    fn relative_time_has_four_units() {
        let at = |secs: u64| relative_time(NOW, NOW + secs);
        assert_eq!(at(0), "just now");
        assert_eq!(at(59), "just now");
        assert_eq!(at(60), "1 min ago");
        assert_eq!(at(300), "5 min ago");
        assert_eq!(at(3_599), "59 min ago");
        assert_eq!(at(3_600), "1 h ago");
        assert_eq!(at(7_200), "2 h ago");
        assert_eq!(at(86_399), "23 h ago");
        assert_eq!(at(86_400), "1 d ago");
        assert_eq!(at(3 * 86_400), "3 d ago");
        assert_eq!(relative_time(NOW + 10, NOW), "just now");
    }

    // Criterion 7.
    #[test]
    fn should_skip_follows_the_two_exclusion_formats() {
        use ClipboardFormatInfo::*;
        assert!(should_skip(&[ExcludeFromMonitorProcessing]));
        assert!(should_skip(&[CanIncludeInHistory(Some(0))]));
        assert!(!should_skip(&[CanIncludeInHistory(Some(1))]));
        assert!(!should_skip(&[CanIncludeInHistory(Some(2))]));
        // Present but unreadable: when unsure, skip.
        assert!(should_skip(&[CanIncludeInHistory(None)]));
        assert!(!should_skip(&[]));
        assert!(should_skip(&[
            CanIncludeInHistory(Some(1)),
            ExcludeFromMonitorProcessing
        ]));
        assert!(should_skip(&[
            ExcludeFromMonitorProcessing,
            CanIncludeInHistory(Some(0))
        ]));
    }

    // Criterion 2.
    #[test]
    fn clip_lists_every_item_newest_first() {
        let (provider, clock) = provider(10);
        for (at, text) in ["first", "second", "third"].into_iter().enumerate() {
            clock.store(NOW + at as u64, Ordering::SeqCst);
            provider.push(text);
        }
        for query in ["clip", "clipboard", "  CLIP  "] {
            let found = search(&provider, query);
            assert_eq!(titles(&found), ["third", "second", "first"], "{query}");
        }
        // The engine sorts by match, so the match itself must carry the order.
        let found = search(&provider, "clip");
        assert!(found
            .windows(2)
            .all(|w| w[0].matched.score > w[1].matched.score));
        assert!(found.iter().all(|c| c.matched.tier == Tier::Exact));
    }

    #[test]
    fn clip_with_a_filter_lists_only_matching_items() {
        let (provider, clock) = provider(10);
        for (at, text) in ["Invoice 118", "hello world", "Factură inv-7", "Notes"]
            .into_iter()
            .enumerate()
        {
            clock.store(NOW + at as u64, Ordering::SeqCst);
            provider.push(text);
        }
        assert_eq!(
            titles(&search(&provider, "clip inv")),
            ["Factură inv-7", "Invoice 118"]
        );
        assert_eq!(
            titles(&search(&provider, "clip FACTURA")),
            ["Factură inv-7"]
        );
        assert!(search(&provider, "clip zzzz").is_empty());
    }

    #[test]
    fn a_better_match_ranks_above_a_newer_weaker_one() {
        let (provider, clock) = provider(10);
        provider.push("invoice");
        clock.store(NOW + 1, Ordering::SeqCst);
        provider.push("my invoice");
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let found = engine.search("clip invoice");
        assert_eq!(
            found.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            ["invoice", "my invoice"]
        );
        let found = search(&provider, "clip invoice");
        // Provider order is newest first: "my invoice", then "invoice".
        assert_eq!(found[0].matched.tier, Tier::WordPrefix);
        assert_eq!(found[1].matched.tier, Tier::Exact);
    }

    #[test]
    fn clip_lists_newest_first_through_the_engine_too() {
        let (provider, clock) = provider(10);
        for (at, text) in ["first", "second", "third"].into_iter().enumerate() {
            clock.store(NOW + at as u64, Ordering::SeqCst);
            provider.push(text);
        }
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let found = engine.search("clip");
        assert_eq!(
            found.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            ["third", "second", "first"]
        );
    }

    #[test]
    fn other_queries_do_not_activate_the_provider() {
        let (provider, _) = provider(10);
        provider.push("calendar invite");
        provider.push("clips and clamps");
        for query in [
            "clips",
            "calendar",
            "clipboards",
            "clip-",
            "clipboard inv",
            "",
        ] {
            assert!(search(&provider, query).is_empty(), "{query}");
        }
        // "cli" finds the clear command by its word, never an item.
        assert!(search(&provider, "cli")
            .iter()
            .all(|c| !c.item.id.starts_with("clip:")));
    }

    #[test]
    fn an_empty_history_lists_nothing() {
        let (provider, _) = provider(10);
        assert!(search(&provider, "clip").is_empty());
    }

    // Criterion 3 and 4.
    #[test]
    fn a_candidate_carries_the_title_subtitle_kind_and_action() {
        let (provider, clock) = provider(10);
        let text = "Invoice 2024-118\nTotal 1250 EUR";
        provider.push(text);
        clock.store(NOW + 120, Ordering::SeqCst);
        let found = search(&provider, "clip");
        assert_eq!(found.len(), 1);
        let c = &found[0];
        assert!(c.item.id.starts_with("clip:"));
        assert_eq!(c.item.title, "Invoice 2024-118");
        assert_eq!(
            c.item.subtitle,
            format!("{} characters · copied 2 min ago", text.chars().count())
        );
        assert_eq!(c.item.kind, Kind::Clipboard);
        assert_eq!(c.item.icon, None);
        assert_eq!(c.action, Action::CopyText { text: text.into() });
        assert_eq!(c.alt_action, None);
        assert!(!c.remember);
        assert!(!c.pinned && !c.fallback && c.confirm.is_none());
    }

    /// A provider with a given id key.
    fn keyed(key: u64) -> ClipboardProvider {
        ClipboardProvider::with_key(10, Box::new(|| NOW), key)
    }

    fn ids(p: &ClipboardProvider) -> Vec<String> {
        search(p, "clip").into_iter().map(|c| c.item.id).collect()
    }

    #[test]
    fn the_id_is_stable_within_a_provider_and_differs_between_texts() {
        let one = keyed(7);
        one.push("alpha");
        one.push("beta");
        let first = ids(&one);
        assert_eq!(first, ids(&one), "stable between searches");
        assert_ne!(first[0], first[1]);
        assert_eq!(first[0].len(), "clip:".len() + 16);
        // Pushing a text again moves it but keeps its id.
        one.push("alpha");
        assert_eq!(ids(&one), [first[1].clone(), first[0].clone()]);
    }

    // The id reaches no log line, and it is keyed anyway: the same text has
    // another id in another run.
    #[test]
    fn the_id_depends_on_the_key_of_the_provider() {
        let (one, two, same) = (keyed(1), keyed(2), keyed(1));
        for p in [&one, &two, &same] {
            p.push("alpha");
        }
        assert_ne!(ids(&one), ids(&two));
        assert_eq!(ids(&one), ids(&same));
    }

    #[test]
    fn new_providers_draw_their_own_key() {
        let (one, _) = provider(10);
        let (two, _) = provider(10);
        one.push("alpha");
        two.push("alpha");
        assert_ne!(ids(&one), ids(&two));
    }

    #[test]
    fn the_failed_execute_log_line_never_carries_a_clip_id() {
        let provider = keyed(3);
        provider.push("hunter2");
        let id = ids(&provider).remove(0);
        let line = execute_log_line(&id, "Could not copy: denied");
        assert_eq!(line, "execute clip:<redacted>: Could not copy: denied");
        assert!(!line.contains(&id[5..]));
        assert_eq!(
            execute_log_line("app:chrome", "Could not open"),
            "execute app:chrome: Could not open"
        );
    }

    #[test]
    fn a_failed_web_search_logs_the_kind_and_the_error_not_the_query() {
        let message =
            "Could not open https://www.google.com/search?q=ce%20mai%20faci: no default browser";
        let line = execute_log_line("web:search", message);
        assert_eq!(line, "execute web:search: no default browser");
        for typed in ["ce mai faci", "ce%20mai%20faci", "google", "https://"] {
            assert!(!line.contains(typed), "{line}");
        }
    }

    #[test]
    fn a_failed_web_open_logs_the_kind_and_the_error_not_the_address() {
        let message = "Could not open https://exemplu.ro: the opener failed: code 5";
        let line = execute_log_line("web:open", message);
        assert_eq!(line, "execute web:open: the opener failed: code 5");
        assert!(!line.contains("exemplu"), "{line}");
    }

    #[test]
    fn a_web_message_of_an_unknown_shape_logs_only_the_kind() {
        let line = execute_log_line("web:open", "something with exemplu.ro in it");
        assert_eq!(line, "execute web:open");
    }

    #[test]
    fn only_the_first_1024_characters_of_a_text_are_matched() {
        let provider = keyed(4);
        let filler = "x".repeat(MATCH_PREFIX_CHARS - 11);
        provider.push(&format!("{filler} insideword"));
        provider.push(&format!("{filler}{}", " ".repeat(10) + "lateword"));
        provider.push(&format!("{}lateword", "ș".repeat(MATCH_PREFIX_CHARS)));
        assert_eq!(search(&provider, "clip insideword").len(), 1);
        assert!(search(&provider, "clip lateword").is_empty());
        // Cut on a character boundary: a multibyte prefix still matches.
        assert_eq!(search(&provider, "clip sss").len(), 1);
    }

    #[test]
    fn a_fuzzy_hit_does_not_list_an_item() {
        let (provider, _) = provider(10);
        provider.push("hello world");
        // "hlo" is a subsequence of "hello world" but no word, prefix, or substring.
        assert!(search(&provider, "clip hlo").is_empty());
        assert_eq!(search(&provider, "clip wor").len(), 1);
    }

    #[test]
    fn the_title_is_the_first_line_cut_to_80_characters() {
        let title = |text: &str| {
            let (p, _) = provider(10);
            p.push(text);
            search(&p, "clip").remove(0).item.title
        };
        assert_eq!(title("one line"), "one line");
        assert_eq!(
            title("  \n\n  padded first line  \nsecond"),
            "padded first line"
        );
        assert_eq!(title(&"x".repeat(80)), "x".repeat(80));
        assert_eq!(title(&"x".repeat(81)), format!("{}...", "x".repeat(77)));
        assert_eq!(
            title(&format!("{}\nshort", "y".repeat(500))),
            format!("{}...", "y".repeat(77))
        );
        // Characters, not bytes: a cut never lands inside a character.
        assert_eq!(title(&"ș".repeat(81)), format!("{}...", "ș".repeat(77)));
    }

    #[test]
    fn the_subtitle_counts_characters_and_names_the_age() {
        let (provider, clock) = provider(10);
        provider.push("Școală");
        clock.store(NOW + 30, Ordering::SeqCst);
        assert_eq!(
            search(&provider, "clip")[0].item.subtitle,
            "6 characters · copied just now"
        );
        clock.store(NOW + 2 * 3_600, Ordering::SeqCst);
        assert_eq!(
            search(&provider, "clip")[0].item.subtitle,
            "6 characters · copied 2 h ago"
        );
        clock.store(NOW + 3 * 86_400, Ordering::SeqCst);
        assert_eq!(
            search(&provider, "clip")[0].item.subtitle,
            "6 characters · copied 3 d ago"
        );
    }

    // Criterion 5.
    #[test]
    fn clear_clipboard_lists_the_command_and_not_the_items() {
        let (provider, _) = provider(10);
        provider.push("some text");
        let found = search(&provider, "clear clipboard");
        assert_eq!(found.len(), 1);
        let c = &found[0];
        assert_eq!(c.item.id, "cmd:clear-clipboard");
        assert_eq!(c.item.title, "Clear clipboard history");
        assert_eq!(c.item.kind, Kind::Command);
        assert_eq!(
            c.action,
            Action::Internal {
                command: InternalCommand::ClearClipboardHistory
            }
        );
        assert!(search(&provider, "clip")
            .iter()
            .all(|c| c.item.id != "cmd:clear-clipboard"));
        assert!(search(&provider, "calendar").is_empty());
    }

    #[test]
    fn finds_the_clear_command_by_its_id_as_a_search_does() {
        let (provider, _) = provider(10);
        provider.push("some text");
        let found = search(&provider, "clear clipboard").remove(0);
        let expected = Candidate {
            matched: BY_ID,
            ..found
        };
        let clear = provider.lookup("cmd:clear-clipboard", "clear clipboard");
        assert_eq!(clear, Some(expected));
        // A copied text is not remembered, so it is never looked up.
        let text = search(&provider, "clip").remove(0).item.id;
        assert_eq!(provider.lookup(&text, "clip"), None);
        assert_eq!(provider.lookup("cmd:quit", "quit"), None);
    }

    // Criteria 4 and 5, through the engine the shell uses.
    #[test]
    fn executing_an_item_copies_its_full_text_and_is_not_learned() {
        let (provider, _) = provider(10);
        let long = format!("{}\nsecond line", "z".repeat(200));
        provider.push(&long);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let items = engine.search("clip");
        assert_eq!(items.len(), 1);
        let outcome = engine.execute(&items[0].id, false, NOW);
        assert_eq!(
            outcome,
            Outcome::Run {
                action: Action::CopyText { text: long },
                hide: true
            }
        );
        assert!(engine.search("").is_empty(), "usage was recorded");
    }

    #[test]
    fn executing_clear_clipboard_leaves_the_clearing_to_the_shell_which_empties_the_history() {
        let (provider, _) = provider(10);
        provider.push("some text");
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let items = engine.search("clear clipboard");
        let outcome = engine.execute(&items[0].id, false, NOW);
        let command = InternalCommand::ClearClipboardHistory;
        assert_eq!(
            outcome,
            Outcome::Run {
                action: Action::Internal { command },
                hide: true
            }
        );
        provider.clear();
        assert!(search(&provider, "clip").is_empty());
    }

    // QB-18 criterion 2.
    #[test]
    fn the_empty_bar_lists_the_newest_n_items_as_clip_lists_them() {
        let (clips, clock) = listing(50, 10);
        for at in 0..12 {
            clock.store(NOW + at, Ordering::SeqCst);
            clips.push(&format!("text {at}\nmore"));
        }
        clock.store(NOW + 600, Ordering::SeqCst);
        let listed = empty_bar(&clips);
        let newest: Vec<String> = (2..12).rev().map(|at| format!("text {at}")).collect();
        assert_eq!(titles(&listed), newest);
        assert_eq!(listed, search(&clips, "clip")[..10]);
        assert_eq!(listed[0].item.subtitle, "12 characters · copied 9 min ago");

        let (few, _) = listing(50, 10);
        for text in ["one", "two", "three"] {
            few.push(text);
        }
        assert_eq!(titles(&empty_bar(&few)), ["three", "two", "one"]);

        let (none, _) = listing(50, 0);
        none.push("one");
        assert!(empty_bar(&none).is_empty());
        // `new` alone lists none either.
        let (plain, _) = provider(50);
        plain.push("one");
        assert!(empty_bar(&plain).is_empty());

        clips.clear();
        assert!(empty_bar(&clips).is_empty());
    }

    // QB-18 criterion 6: the listener thread hashes a text, not the show.
    #[test]
    fn a_pushed_text_gets_its_id_at_once() {
        let (provider, _) = listing(50, 10);
        provider.push("alpha");
        let history = provider.history.lock().unwrap();
        let newest = history.items().next().unwrap();
        assert_eq!(newest.id.get(), Some(&text_id(provider.id_key, "alpha")));
    }

    #[test]
    fn an_item_pushed_into_a_bare_history_gets_its_id_when_listed() {
        let mut history = ClipboardHistory::new(3);
        history.push("alpha", NOW);
        let item = history.items().next().unwrap();
        assert_eq!(item.id.get(), None);
        let listed = candidate(item, 7, NOW, BY_ID);
        assert_eq!(listed.item.id, text_id(7, "alpha"));
        assert_eq!(item.id.get(), Some(&listed.item.id));
    }

    // QB-18 criterion 3, through the engine the shell uses.
    #[test]
    fn executing_an_empty_bar_clip_copies_its_full_text_and_records_no_usage() {
        let (provider, _) = listing(50, 10);
        let long = format!("{}\nsecond line", "z".repeat(200));
        provider.push(&long);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let dir = temp_dir("clipboard-empty-bar-usage");
        engine.save_usage(&dir.join("before.json")).unwrap();
        let items = engine.search("");
        assert_eq!(items.len(), 1);
        assert_eq!(
            engine.execute(&items[0].id, false, NOW),
            Outcome::Run {
                action: Action::CopyText { text: long },
                hide: true
            }
        );
        engine.save_usage(&dir.join("after.json")).unwrap();
        let saved = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(saved("before.json"), saved("after.json"));
    }

    #[test]
    fn the_provider_id_sets_the_clipboard_priority() {
        assert_eq!(provider(1).0.id(), "clipboard");
    }

    #[test]
    fn a_pushed_duplicate_through_the_provider_moves_to_the_top() {
        let (provider, clock) = provider(10);
        provider.push("one");
        clock.store(NOW + 1, Ordering::SeqCst);
        provider.push("two");
        clock.store(NOW + 2, Ordering::SeqCst);
        assert!(provider.push("one"));
        assert!(!provider.push("  "));
        assert_eq!(titles(&search(&provider, "clip")), ["one", "two"]);
    }
}
