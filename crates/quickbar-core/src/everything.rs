//! Whole-disk file search through Everything (voidtools), QB-21. The shell's
//! thread asks Everything over its local IPC and publishes the answers here;
//! `search` answers from those answers only, so a keystroke never waits for
//! Everything. Files under the own index's roots are left to the file
//! provider, so the two sources never list the same file.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::files::{self, Clock, FileEntry};
use crate::matcher::{score, Match, Query, Target, Tier};
use crate::provider::{Candidate, Provider, BY_ID};

/// The fewest characters a query needs before Everything is asked.
pub const MIN_CHARS: usize = 2;
/// The most results one Everything query returns.
pub const MAX_RESULTS: u32 = 100;
/// How long the shell waits for Everything's answer.
pub const TIMEOUT: Duration = Duration::from_secs(1);
/// How many answered queries are kept.
pub const CACHE_BATCHES: usize = 16;
/// After a failure, no query is handed out for this many seconds.
pub const BACKOFF_SECS: u64 = 10;
/// A batch this many seconds old is asked about again when searched.
pub const REFRESH_SECS: u64 = 10;
/// How many published paths `lookup` can find again.
pub const MAX_REMEMBERED: usize = 5_000;

/// How often a request waiting out a back-off looks at the clock again.
const BACKOFF_POLL: Duration = Duration::from_millis(200);
/// The Windows attributes of a hidden item, a system item, and a folder.
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// 1970-01-01 as a FILETIME, and FILETIME ticks per second.
const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;
const FILETIME_TICKS_PER_SEC: u64 = 10_000_000;
/// The match of a hit the core matcher does not score: Everything matches
/// words anywhere in the name, which the matcher may not.
const UNSCORED: Match = Match {
    tier: Tier::Fuzzy,
    score: 0,
};

/// Builds the Everything search for the typed `text`: each word quoted, so
/// no typed character acts as an Everything operator, then the excluded
/// folder names and the Windows folder as `!"..."` terms. `None` when the
/// text is too short or has no word to search for.
pub fn query_text(text: &str, excludes: &[String], windows_dir: Option<&str>) -> Option<String> {
    if text.trim().chars().count() < MIN_CHARS {
        return None;
    }
    // Windows names cannot hold a quote or a wildcard, so dropping one loses
    // nothing; inside quotes Everything would still read `*` and `?`.
    let literal = |s: &str| s.replace(['"', '*', '?'], "");
    let mut terms: Vec<String> = text
        .split_whitespace()
        .map(literal)
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\""))
        .collect();
    if terms.is_empty() {
        return None;
    }
    let excluded = excludes.iter().map(|name| literal(name));
    let windows = windows_dir.map(|dir| literal(dir).trim_end_matches('\\').to_string());
    terms.extend(
        excluded
            .filter(|name| !name.is_empty())
            .map(|name| format!("!\"\\{name}\\\"")),
    );
    terms.extend(windows.map(|dir| format!("!\"{dir}\\\"")));
    Some(terms.join(" "))
}

/// One Everything result as a file entry: its full `path`, its `name`, its
/// date modified as a Windows FILETIME (100 ns ticks since 1601; unknown or
/// before 1970 counts as 0), and its Windows `attributes`. `None` for a
/// hidden or system item, and for one whose name, or the name of a folder on
/// its path, starts with a dot: the own index lists none of them either.
pub fn hit(path: String, name: String, filetime: u64, attributes: u32) -> Option<FileEntry> {
    let dotted = name.starts_with('.') || path.split(['\\', '/']).any(|part| part.starts_with('.'));
    if attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 || dotted {
        return None;
    }
    let modified = match filetime {
        // Everything reports an unknown date with every bit set.
        u64::MAX => 0,
        ticks => ticks.saturating_sub(FILETIME_UNIX_EPOCH) / FILETIME_TICKS_PER_SEC,
    };
    Some(FileEntry {
        path: PathBuf::from(path),
        name,
        is_dir: attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        modified,
    })
}

/// What serving one request led to, for the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// The cache changed: the UI should run its query again.
    pub changed: bool,
    /// A line for the log when Everything became available or not.
    pub log: Option<String>,
}

/// Files and folders Everything found anywhere on the PC.
pub struct EverythingProvider {
    /// The own index's roots, normalized, each ending in `\`.
    roots: Vec<String>,
    clock: Clock,
    /// The user's home folder, shown as `~` in subtitles.
    home: Option<PathBuf>,
    state: Mutex<State>,
    /// Signals the shell's thread that a query is wanted.
    wake: Condvar,
}

/// A hit with its name folded once, when it is published.
struct Hit {
    entry: FileEntry,
    target: Target,
}

/// Everything's answer to one query.
struct Batch {
    /// The folded query.
    key: String,
    /// When it was published (unix seconds).
    published: u64,
    hits: Arc<[Hit]>,
}

#[derive(Default)]
struct State {
    /// Answered queries, oldest first.
    batches: VecDeque<Batch>,
    /// The latest query still to ask about: its key and the text as typed.
    wanted: Option<(String, String)>,
    /// The key the shell is asking Everything about now.
    in_flight: Option<String>,
    /// No request is handed out before this time (unix seconds).
    resume_at: u64,
    /// Whether Everything answered the last request; `None` before the first.
    available: Option<bool>,
    seen: Seen,
}

/// Every published path, newest last, so `lookup` needs no I/O.
#[derive(Default)]
struct Seen {
    entries: HashMap<String, (u64, FileEntry)>,
    by_age: BTreeMap<u64, String>,
    stamp: u64,
}

impl Seen {
    /// Remembers `entry` as the newest; past `MAX_REMEMBERED` the oldest
    /// is forgotten.
    fn remember(&mut self, entry: &FileEntry) {
        let path = entry.path.to_string_lossy().into_owned();
        self.stamp += 1;
        let old = self
            .entries
            .insert(path.clone(), (self.stamp, entry.clone()));
        if let Some((stamp, _)) = old {
            self.by_age.remove(&stamp);
        }
        self.by_age.insert(self.stamp, path);
        if self.by_age.len() > MAX_REMEMBERED {
            if let Some((_, oldest)) = self.by_age.pop_first() {
                self.entries.remove(&oldest);
            }
        }
    }
}

/// `path` lowercased with `\` as the only separator: Windows compares paths
/// without case.
fn normalize(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

impl EverythingProvider {
    /// An empty provider. `roots` are the own index's resolved roots,
    /// `clock` gives unix seconds, `home` is shown as `~` in subtitles.
    pub fn new(roots: Vec<PathBuf>, clock: Clock, home: Option<PathBuf>) -> Self {
        let roots = roots
            .iter()
            .map(|root| normalize(&root.to_string_lossy()))
            .map(|root| root.trim_end_matches('\\').to_string())
            .filter(|root| !root.is_empty())
            .map(|root| root + "\\")
            .collect();
        EverythingProvider {
            roots,
            clock,
            home,
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
        }
    }

    /// The next query to ask Everything about, as its folded key and the
    /// text as typed; waits until one is wanted and no back-off is running.
    pub fn next_request(&self) -> (String, String) {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(request) = self.take_request(&mut state) {
                return request;
            }
            state = if (self.clock)() < state.resume_at {
                self.wake.wait_timeout(state, BACKOFF_POLL).unwrap().0
            } else {
                self.wake.wait(state).unwrap()
            };
        }
    }

    /// The wanted query, now in flight, unless a back-off is running.
    fn take_request(&self, state: &mut State) -> Option<(String, String)> {
        if (self.clock)() < state.resume_at {
            return None;
        }
        let (key, text) = state.wanted.take()?;
        state.in_flight = Some(key.clone());
        Some((key, text))
    }

    /// Keeps Everything's `hits` for the query `key`, without those under the
    /// own index's roots; `true` when that changed what the query lists.
    pub fn publish(&self, key: &str, hits: Vec<FileEntry>) -> bool {
        let batch: Arc<[Hit]> = hits
            .into_iter()
            .filter(|entry| !self.under_a_root(&entry.path))
            .map(|entry| Hit {
                target: Target::new(&entry.name),
                entry,
            })
            .collect();
        let published = (self.clock)();
        let mut guard = self.state.lock().unwrap();
        let state = &mut *guard;
        state.in_flight.take_if(|asked| asked == key);
        for hit in batch.iter() {
            state.seen.remember(&hit.entry);
        }
        let index = state.batches.iter().position(|b| b.key == key);
        let old = index.and_then(|i| state.batches.remove(i));
        let old = old.as_ref().map_or(&[][..], |b| &b.hits[..]);
        let changed = !old
            .iter()
            .map(|h| &h.entry)
            .eq(batch.iter().map(|h| &h.entry));
        state.batches.push_back(Batch {
            key: key.to_string(),
            published,
            hits: batch,
        });
        if state.batches.len() > CACHE_BATCHES {
            state.batches.pop_front();
        }
        changed
    }

    /// The request for `key` failed: every answer kept is dropped, since
    /// Everything may be gone, and no request is handed out for
    /// `BACKOFF_SECS`. `true` when that removed a listed row.
    pub fn failed(&self, key: &str) -> bool {
        let mut state = self.state.lock().unwrap();
        state.in_flight.take_if(|asked| asked == key);
        state.resume_at = (self.clock)() + BACKOFF_SECS;
        let listed = state.batches.iter().any(|b| !b.hits.is_empty());
        state.batches.clear();
        listed
    }

    /// Serves the next request: waits for it, asks Everything through `ask`
    /// with the search `query_text` builds, then publishes the hits or backs
    /// off. The log line names only whether Everything answered, and why not.
    pub fn serve_next(
        &self,
        excludes: &[String],
        windows_dir: Option<&str>,
        ask: impl FnOnce(&str) -> Result<Vec<FileEntry>, String>,
    ) -> Served {
        let (key, text) = self.next_request();
        let Some(search) = query_text(&text, excludes, windows_dir) else {
            // `search` never wants such a query; answer it empty, unasked.
            let changed = self.publish(&key, Vec::new());
            return Served { changed, log: None };
        };
        let answer = ask(&search);
        let available = answer.is_ok();
        let was = self.state.lock().unwrap().available.replace(available);
        let log = (was != Some(available)).then(|| match &answer {
            Ok(_) => "Everything available".to_string(),
            Err(reason) => format!("Everything not available: {reason}"),
        });
        let changed = match answer {
            Ok(hits) => self.publish(&key, hits),
            Err(_) => self.failed(&key),
        };
        Served { changed, log }
    }

    /// True when `path` is below one of the own index's roots.
    fn under_a_root(&self, path: &Path) -> bool {
        let path = normalize(&path.to_string_lossy());
        self.roots
            .iter()
            .any(|root| path.starts_with(root.as_str()))
    }
}

impl fmt::Debug for EverythingProvider {
    /// Counts only: queries and paths stay out of logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.lock().unwrap();
        f.debug_struct("EverythingProvider")
            .field("roots", &self.roots.len())
            .field("batches", &state.batches.len())
            .field("remembered", &state.seen.entries.len())
            .field("wanted", &state.wanted.is_some())
            .field("in_flight", &state.in_flight.is_some())
            .finish()
    }
}

impl Provider for EverythingProvider {
    fn id(&self) -> &'static str {
        "everything"
    }

    /// Answers from the cache only, as the file provider would for the same
    /// files; a query not asked about now, and not answered in the last
    /// `REFRESH_SECS`, becomes the one the shell's thread asks next. An older
    /// answer is listed until the new one replaces it.
    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        let key = query.folded();
        let now = (self.clock)();
        let (batch, wanted) = {
            let mut state = self.state.lock().unwrap();
            let batch = state.batches.iter().find(|b| b.key == key);
            let fresh = batch.is_some_and(|b| now.saturating_sub(b.published) < REFRESH_SECS);
            let batch = batch.map(|b| Arc::clone(&b.hits));
            let asking = state.in_flight.as_deref() == Some(key);
            let sendable = query_text(query.text(), &[], None).is_some();
            let wanted = !fresh && !asking && sendable;
            // Only the latest query is wanted: an older one is dropped.
            state.wanted = wanted.then(|| (key.to_string(), query.text().to_string()));
            (batch, wanted)
        };
        if wanted {
            self.wake.notify_one();
        }
        let Some(batch) = batch else {
            return;
        };
        out.extend(batch.iter().map(|hit| {
            let matched = score(query, &hit.target).unwrap_or(UNSCORED);
            Candidate {
                order: files::order(&hit.entry, now),
                ..files::candidate(self.home.as_deref(), &hit.entry, matched)
            }
        }));
    }

    /// Paths published in this process, without I/O.
    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        let path = id.strip_prefix("file:")?;
        let state = self.state.lock().unwrap();
        let (_, entry) = state.seen.entries.get(path)?;
        Some(Candidate {
            order: files::order(entry, (self.clock)()),
            ..files::candidate(self.home.as_deref(), entry, BY_ID)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{AppEntry, AppLaunch, AppSource, AppsProvider};
    use crate::clipboard::ClipboardProvider;
    use crate::engine::{Engine, Outcome};
    use crate::files::{build_index, FileProvider, MAX_DEPTH};
    use crate::item::{Action, Kind};
    use crate::matcher::{score, Tier};
    use crate::provider::BY_ID;
    use crate::settings::Settings;
    use crate::tests::temp_dir;
    use std::path::MAIN_SEPARATOR;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    const NOW: u64 = 2_000_000_000;
    const DAY: u64 = 86_400;

    fn provider_in(
        roots: &[&str],
        home: Option<PathBuf>,
    ) -> (Arc<EverythingProvider>, Arc<AtomicU64>) {
        let clock = Arc::new(AtomicU64::new(NOW));
        let read = Arc::clone(&clock);
        let roots = roots.iter().map(PathBuf::from).collect();
        let provider =
            EverythingProvider::new(roots, Box::new(move || read.load(Ordering::SeqCst)), home);
        (Arc::new(provider), clock)
    }

    fn provider() -> (Arc<EverythingProvider>, Arc<AtomicU64>) {
        provider_in(&[], None)
    }

    /// A file entry at `path`, named after its last part.
    fn entry(path: &Path, is_dir: bool, modified: u64) -> FileEntry {
        let name = path
            .to_string_lossy()
            .rsplit(['/', '\\'])
            .next()
            .unwrap()
            .to_string();
        FileEntry {
            path: path.to_path_buf(),
            name,
            is_dir,
            modified,
        }
    }

    fn file(path: &str) -> FileEntry {
        entry(Path::new(path), false, 0)
    }

    fn search(provider: &EverythingProvider, text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.search(&Query::new(text), &mut out);
        out
    }

    fn ids(candidates: &[Candidate]) -> Vec<&str> {
        candidates.iter().map(|c| c.item.id.as_str()).collect()
    }

    /// The request `next_request` would hand out now, without waiting.
    fn pending(provider: &EverythingProvider) -> Option<(String, String)> {
        provider.take_request(&mut provider.state.lock().unwrap())
    }

    fn request(key: &str, text: &str) -> Option<(String, String)> {
        Some((key.to_string(), text.to_string()))
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    // Criterion 1.
    #[test]
    fn a_query_shorter_than_two_characters_is_not_sent() {
        assert_eq!(query_text("a", &[], None), None);
        assert_eq!(query_text("  b ", &[], None), None);
        assert_eq!(
            query_text("", &strings(&["node_modules"]), Some("C:\\Windows")),
            None
        );
        assert_eq!(query_text("ab", &[], None), Some("\"ab\"".into()));
    }

    // Criterion 1.
    #[test]
    fn each_word_is_quoted_and_the_excluded_folders_follow() {
        let excludes = strings(&["node_modules", ".git"]);
        assert_eq!(
            query_text("buget 2026", &excludes, Some("C:\\Windows")),
            Some(r#""buget" "2026" !"\node_modules\" !"\.git\" !"C:\Windows\""#.into())
        );
        assert_eq!(
            query_text(" buget\t2026 ", &[], None),
            Some(r#""buget" "2026""#.into())
        );
        // A trailing separator on the Windows folder is not doubled.
        assert_eq!(
            query_text("buget", &[], Some("C:\\Windows\\")),
            Some(r#""buget" !"C:\Windows\""#.into())
        );
    }

    // Criterion 1.
    #[test]
    fn typed_quotes_and_operators_are_searched_literally() {
        assert_eq!(
            query_text("a|b !x <y>", &[], None),
            Some(r#""a|b" "!x" "<y>""#.into())
        );
        assert_eq!(
            query_text(r#"say "hi""#, &[], None),
            Some(r#""say" "hi""#.into())
        );
        assert_eq!(query_text(r#"a"b"#, &[], None), Some(r#""ab""#.into()));
        // Inside quotes Everything still reads `*` and `?` as wildcards, and
        // Windows names cannot hold them, so they are dropped like quotes.
        assert_eq!(query_text("a*b? c", &[], None), Some(r#""ab" "c""#.into()));
        assert_eq!(query_text("?? ab", &[], None), Some(r#""ab""#.into()));
        assert_eq!(query_text("**", &[], None), None);
        // A word that is only quotes is dropped; with no word left nothing is sent.
        assert_eq!(query_text(r#""" ab"#, &[], None), Some(r#""ab""#.into()));
        assert_eq!(query_text(r#""""#, &[], None), None);
        // Excluded names and the Windows folder cannot close the quotes or
        // widen the exclusion either.
        assert_eq!(
            query_text(
                "ab",
                &strings(&["x\"y", "", "\"", "no*de?"]),
                Some("C:\\Win\"dows")
            ),
            Some(r#""ab" !"\xy\" !"\node\" !"C:\Windows\""#.into())
        );
    }

    #[test]
    fn an_everything_result_becomes_a_file_entry() {
        // 2026-01-01 00:00:00 UTC as a FILETIME, and as unix seconds.
        let filetime = 116_444_736_000_000_000 + 1_767_225_600 * 10_000_000;
        let found = hit(
            r"D:\Proiecte\buget-2026.xlsx".into(),
            "buget-2026.xlsx".into(),
            filetime,
            0x20,
        );
        assert_eq!(
            found.unwrap(),
            FileEntry {
                path: PathBuf::from(r"D:\Proiecte\buget-2026.xlsx"),
                name: "buget-2026.xlsx".into(),
                is_dir: false,
                modified: 1_767_225_600,
            }
        );
        // FILE_ATTRIBUTE_DIRECTORY makes a folder.
        assert!(
            hit(
                r"D:\Proiecte".into(),
                "Proiecte".into(),
                filetime,
                0x10 | 0x1
            )
            .unwrap()
            .is_dir
        );
        // An unknown date (all bits set) and one before 1970 count as 0.
        let modified = |filetime| hit("a".into(), "a".into(), filetime, 0).unwrap().modified;
        assert_eq!(modified(u64::MAX), 0);
        assert_eq!(modified(1), 0);
    }

    // As in the own index, no hidden, system or dot-named item is listed.
    #[test]
    fn hidden_and_system_items_and_dot_names_are_left_out() {
        let listed = |name: &str, attributes| {
            hit(format!(r"C:\Users\Ana\{name}"), name.into(), 0, attributes).is_some()
        };
        assert!(!listed("desktop.ini", 0x2 | 0x4 | 0x20));
        assert!(!listed("ascuns.txt", 0x2));
        assert!(!listed("sistem.dat", 0x4));
        assert!(!listed(".ssh", 0x10));
        assert!(!listed(".gitignore", 0x20));
        // Archive, read-only, a folder, or no attributes at all are listed.
        assert!(listed("buget.xlsx", 0x20 | 0x1));
        assert!(listed("Proiecte", 0x10));
        assert!(listed("buget.xlsx", 0));
        // Nothing inside a dot-named folder: the own index never walks into one.
        let listed_at = |path: &str| {
            let name = path.rsplit('\\').next().unwrap();
            hit(path.into(), name.into(), 0, 0x20).is_some()
        };
        assert!(!listed_at(r"C:\Users\Ana\.ssh\id_rsa"));
        assert!(!listed_at(r"C:\Users\Ana\.cargo\registry\src\README.md"));
        assert!(!listed_at(r"D:\.ascuns\buget.xlsx"));
        // A dot inside a folder or file name is not a dot-named folder.
        assert!(listed_at(r"C:\Proiecte\v1.2\a.txt"));
        assert!(listed_at(r"D:\Proiecte\buget.2026.xlsx"));
    }

    // Criterion 2.
    #[test]
    fn a_first_search_asks_everything_and_a_second_waits_for_the_answer() {
        let (everything, _) = provider();
        assert!(search(&everything, "buget").is_empty());
        assert_eq!(everything.next_request(), ("buget".into(), "buget".into()));
        assert!(search(&everything, "buget").is_empty());
        assert_eq!(pending(&everything), None);
    }

    // Criterion 2.
    #[test]
    fn the_key_is_the_folded_query_and_the_text_is_as_typed() {
        let (everything, _) = provider();
        search(&everything, "  Școală  Buget ");
        assert_eq!(
            pending(&everything),
            request("scoala buget", "Școală  Buget")
        );
    }

    // Criterion 2.
    #[test]
    fn published_hits_answer_the_query_as_file_results() {
        let home = PathBuf::from("/home/ana");
        let (everything, _) = provider_in(&[], Some(home.clone()));
        search(&everything, "buget");
        let (key, _) = everything.next_request();
        let recent = entry(
            &home.join("Proiecte").join("buget-2026.xlsx"),
            false,
            NOW - DAY,
        );
        let folder = entry(&PathBuf::from("/mnt/d").join("Bugete"), true, 0);
        // Everything found it, but the matcher does not score the name.
        let unscored = entry(&PathBuf::from("/mnt/d").join("raport.docx"), false, 0);
        let hits = vec![recent.clone(), folder.clone(), unscored.clone()];
        assert!(everything.publish(&key, hits));

        let found = search(&everything, "buget");
        let query = Query::new("buget");
        let expected: Vec<Candidate> = [&recent, &folder, &unscored]
            .into_iter()
            .map(|e| {
                let matched = score(&query, &Target::new(&e.name)).unwrap_or(Match {
                    tier: Tier::Fuzzy,
                    score: 0,
                });
                Candidate {
                    order: files::order(e, NOW),
                    ..files::candidate(Some(&home), e, matched)
                }
            })
            .collect();
        assert_eq!(found, expected);

        let path = recent.path.to_string_lossy().into_owned();
        assert_eq!(found[0].item.id, format!("file:{path}"));
        assert_eq!(found[0].item.title, "buget-2026.xlsx");
        assert_eq!(found[0].item.subtitle, format!("~{MAIN_SEPARATOR}Proiecte"));
        assert_eq!(found[0].item.kind, Kind::File);
        assert_eq!(
            found[0].action,
            Action::Open {
                target: path.clone()
            }
        );
        assert_eq!(found[0].alt_action, Some(Action::Reveal { path }));
        assert_eq!(found[0].matched.tier, Tier::Prefix);
        assert_eq!(found[1].item.kind, Kind::Folder);
        assert_eq!(
            found[2].matched,
            Match {
                tier: Tier::Fuzzy,
                score: 0
            }
        );
        // Recent first, then the shorter path, as the file provider orders.
        assert!(found[0].order > found[1].order);
        assert_eq!(pending(&everything), None);
    }

    // Criterion 2.
    #[test]
    fn typing_quickly_asks_only_for_the_latest_query() {
        let (everything, _) = provider();
        for text in ["bu", "bug", "buge"] {
            search(&everything, text);
        }
        assert_eq!(everything.next_request(), ("buge".into(), "buge".into()));
        assert_eq!(pending(&everything), None);
    }

    // Criterion 2.
    #[test]
    fn a_query_already_answered_or_asked_cancels_an_older_wanted_one() {
        let (everything, _) = provider();
        everything.publish("raport", vec![file("/d/raport.docx")]);
        search(&everything, "bu");
        assert_eq!(everything.next_request(), ("bu".into(), "bu".into()));
        // While "bu" is asked about, "bug" is wanted, until the user goes back.
        search(&everything, "bug");
        search(&everything, "bu");
        assert_eq!(pending(&everything), None);
        search(&everything, "bug");
        search(&everything, "raport");
        assert_eq!(pending(&everything), None);
        // A query too short for Everything also stands for the latest one.
        search(&everything, "bug");
        search(&everything, "b");
        assert_eq!(pending(&everything), None);
    }

    // Criterion 2.
    #[test]
    fn the_seventeenth_batch_evicts_the_oldest() {
        let (everything, _) = provider();
        for n in 0..=CACHE_BATCHES {
            everything.publish(&format!("q{n:02}"), vec![file(&format!("/d/q{n:02}.txt"))]);
        }
        assert!(search(&everything, "q00").is_empty());
        assert_eq!(pending(&everything), request("q00", "q00"));
        for n in 1..=CACHE_BATCHES {
            let key = format!("q{n:02}");
            assert_eq!(
                ids(&search(&everything, &key)),
                [format!("file:/d/{key}.txt")]
            );
        }
    }

    #[test]
    fn publish_says_whether_the_query_lists_something_else_now() {
        let (everything, _) = provider();
        let hits = vec![file("/d/buget.xlsx")];
        assert!(everything.publish("buget", hits.clone()));
        assert!(!everything.publish("buget", hits.clone()));
        assert!(everything.publish("buget", vec![file("/d/buget-2.xlsx")]));
        // An empty answer lists nothing new, but it is kept: not asked again.
        assert!(!everything.publish("nimic", Vec::new()));
        assert!(search(&everything, "nimic").is_empty());
        assert_eq!(pending(&everything), None);
    }

    // Criterion 3.
    #[test]
    fn hits_under_the_own_index_roots_are_dropped() {
        let (everything, _) = provider_in(&[r"C:\Users\Ana\Documents"], None);
        let kept = [
            r"D:\Proiecte\buget-2026.xlsx",
            r"C:\Users\Ana\Documents2\buget.txt",
            r"C:\Users\Ana\Documents",
        ];
        let dropped = [
            r"c:\users\ana\documents\x.docx",
            r"C:\Users\Ana\Documents\Sub\y.txt",
            r"C:/Users/Ana/Documents/z.txt",
        ];
        let hits = kept.iter().chain(&dropped).map(|p| file(p)).collect();
        everything.publish("buget", hits);
        let expected: Vec<String> = kept.iter().map(|p| format!("file:{p}")).collect();
        assert_eq!(ids(&search(&everything, "buget")), expected);
    }

    // Criterion 3.
    #[test]
    fn a_root_written_with_slashes_or_a_trailing_separator_still_filters() {
        let (everything, _) = provider_in(&["c:/users/ana/documents/", ""], None);
        let hits = vec![
            file(r"C:\Users\Ana\Documents\x.docx"),
            file(r"\\server\share\y.txt"),
        ];
        everything.publish("x", hits);
        assert_eq!(
            ids(&search(&everything, "x")),
            [r"file:\\server\share\y.txt"]
        );
    }

    // Criterion 3.
    #[test]
    fn with_no_roots_nothing_is_dropped() {
        let (everything, _) = provider();
        everything.publish("x", vec![file(r"C:\Users\Ana\Documents\x.docx")]);
        assert_eq!(
            ids(&search(&everything, "x")),
            [r"file:C:\Users\Ana\Documents\x.docx"]
        );
    }

    // Criterion 3: the own index and Everything never list one file twice.
    #[test]
    fn the_engine_lists_a_file_in_the_own_index_once() {
        let root = temp_dir("everything-once");
        let path = root.join("buget-2026.xlsx");
        std::fs::write(&path, "").unwrap();
        let files = FileProvider::new(Box::new(|| NOW), None);
        files.publish(build_index(
            std::slice::from_ref(&root),
            &[],
            100,
            MAX_DEPTH,
            Arc::new(|_| false),
        ));
        let root_text = root.to_string_lossy().into_owned();
        let (everything, _) = provider_in(&[&root_text], None);
        let elsewhere = temp_dir("everything-once-elsewhere").join("buget-2025.xlsx");
        everything.publish(
            "buget",
            vec![entry(&path, false, 0), entry(&elsewhere, false, 0)],
        );
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(files));
        engine.add_provider(Box::new(Arc::clone(&everything)));
        let found: Vec<String> = engine.search("buget").into_iter().map(|r| r.id).collect();
        let id = |p: &Path| format!("file:{}", p.to_string_lossy());
        // Listed once each; on a tie the own index comes first.
        assert_eq!(found, [id(&path), id(&elsewhere)]);
    }

    // Criterion 4.
    #[test]
    fn after_a_failure_no_request_is_handed_out_for_ten_seconds() {
        let (everything, clock) = provider();
        search(&everything, "buget");
        let (key, _) = everything.next_request();
        everything.failed(&key);
        search(&everything, "buget");
        clock.store(NOW + BACKOFF_SECS - 1, Ordering::SeqCst);
        assert_eq!(pending(&everything), None);
        clock.store(NOW + BACKOFF_SECS, Ordering::SeqCst);
        assert_eq!(pending(&everything), request("buget", "buget"));
    }

    // Criterion 4: with Everything gone, its rows go too, and the shell is
    // told so that the open bar lists only the own index.
    #[test]
    fn a_failure_drops_every_batch_and_says_the_list_changed() {
        let (everything, _) = provider();
        everything.publish("raport", vec![file("/d/raport.docx")]);
        search(&everything, "buget");
        let (served, _) = serve(&everything, Err("query timed out".into()));
        assert!(served.changed);
        assert!(search(&everything, "raport").is_empty());
        assert!(everything.state.lock().unwrap().batches.is_empty());
        // Only empty answers cached: what the bar lists did not change.
        let (everything, _) = provider();
        everything.publish("nimic", Vec::new());
        assert!(!everything.failed("buget"));
        assert!(everything.state.lock().unwrap().batches.is_empty());
    }

    // Criterion 4.
    #[test]
    fn a_fresh_batch_is_not_asked_again() {
        let (everything, clock) = provider();
        everything.publish("buget", vec![file("/d/buget.xlsx")]);
        clock.store(NOW + REFRESH_SECS - 1, Ordering::SeqCst);
        assert_eq!(ids(&search(&everything, "buget")), ["file:/d/buget.xlsx"]);
        assert_eq!(pending(&everything), None);
    }

    // Criterion 4: a file saved or deleted after the first search shows on
    // a later one.
    #[test]
    fn a_batch_ten_seconds_old_is_listed_asked_again_and_replaced() {
        let (everything, clock) = provider();
        let old = ["file:/d/buget-sters.xlsx", "file:/d/buget.xlsx"];
        everything.publish(
            "buget",
            vec![file("/d/buget-sters.xlsx"), file("/d/buget.xlsx")],
        );
        clock.store(NOW + REFRESH_SECS, Ordering::SeqCst);
        assert_eq!(ids(&search(&everything, "buget")), old);
        assert_eq!(pending(&everything), request("buget", "buget"));
        // While asked about, the old rows stay and nothing more is wanted.
        assert_eq!(ids(&search(&everything, "buget")), old);
        assert_eq!(pending(&everything), None);
        let new = vec![file("/d/buget.xlsx"), file("/d/buget-nou.xlsx")];
        assert!(everything.publish("buget", new));
        assert_eq!(
            ids(&search(&everything, "buget")),
            ["file:/d/buget.xlsx", "file:/d/buget-nou.xlsx"]
        );
        assert_eq!(pending(&everything), None);
    }

    // Criterion 4.
    #[test]
    fn a_waiting_request_is_handed_out_when_the_back_off_ends() {
        let (everything, clock) = provider();
        search(&everything, "buget");
        let (key, _) = everything.next_request();
        everything.failed(&key);
        search(&everything, "buget 2026");
        let (sender, receiver) = mpsc::channel();
        let shell = Arc::clone(&everything);
        thread::spawn(move || sender.send(shell.next_request()).unwrap());
        assert!(receiver.recv_timeout(Duration::from_millis(300)).is_err());
        clock.store(NOW + BACKOFF_SECS, Ordering::SeqCst);
        let handed = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(handed, ("buget 2026".into(), "buget 2026".into()));
    }

    // Criterion 5.
    #[test]
    fn a_published_path_is_found_by_its_id_as_search_gave_it() {
        let (everything, _) = provider_in(&[], Some(PathBuf::from("/home/ana")));
        let path = PathBuf::from("/home/ana")
            .join("Proiecte")
            .join("buget.xlsx");
        everything.publish("buget", vec![entry(&path, false, NOW - DAY)]);
        let found = search(&everything, "buget").remove(0);
        let id = found.item.id.clone();
        let expected = Candidate {
            matched: BY_ID,
            ..found
        };
        assert_eq!(everything.lookup(&id, "buget"), Some(expected));
        assert_eq!(everything.lookup("file:/home/ana/gone.xlsx", "gone"), None);
        assert_eq!(everything.lookup("app:buget", "buget"), None);
    }

    // Criterion 5.
    #[test]
    fn a_path_stays_known_after_its_batch_leaves_the_cache() {
        let (everything, _) = provider();
        for n in 0..=CACHE_BATCHES {
            everything.publish(&format!("q{n:02}"), vec![file(&format!("/d/q{n:02}.txt"))]);
        }
        assert!(everything.lookup("file:/d/q00.txt", "q00").is_some());
    }

    // Criterion 5.
    #[test]
    fn only_the_newest_five_thousand_paths_are_remembered() {
        let (everything, _) = provider();
        let paths: Vec<String> = (0..MAX_REMEMBERED)
            .map(|n| format!("/d/f{n}.txt"))
            .collect();
        everything.publish("a", paths.iter().map(|p| file(p)).collect());
        // Seen again, the first path counts as new; the second is now the oldest.
        everything.publish("b", vec![file(&paths[0])]);
        everything.publish("c", vec![file("/d/newest.txt")]);
        assert!(everything.lookup("file:/d/f0.txt", "f0").is_some());
        assert_eq!(everything.lookup("file:/d/f1.txt", "f1"), None);
        assert!(everything.lookup("file:/d/f2.txt", "f2").is_some());
        assert!(everything.lookup("file:/d/newest.txt", "newest").is_some());
    }

    // Criterion 6.
    #[test]
    fn a_file_only_everything_found_ranks_by_tier_and_learns_from_use() {
        let (everything, _) = provider();
        let apps = AppsProvider::new();
        apps.replace(vec![AppEntry {
            id: "app:bugetar".into(),
            name: "Bugetar".into(),
            launch: AppLaunch::AppsFolder("Bugetar".into()),
            source: AppSource::StartApps,
        }]);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(apps));
        engine.add_provider(Box::new(Arc::clone(&everything)));
        engine.search("buget");
        let (key, _) = everything.next_request();
        let found = PathBuf::from("/mnt/d").join("raport buget.docx");
        everything.publish(&key, vec![entry(&found, false, 0)]);
        let id = format!("file:{}", found.to_string_lossy());
        let titles = |engine: &Engine| -> Vec<String> {
            engine
                .search("buget")
                .into_iter()
                .map(|r| r.title)
                .collect()
        };
        // The app's title starts with the query; the file's has it as a word.
        assert_eq!(titles(&engine), ["Bugetar", "raport buget.docx"]);
        assert!(matches!(
            engine.execute(&id, false, NOW),
            Outcome::Run { .. }
        ));
        assert_eq!(titles(&engine), ["raport buget.docx", "Bugetar"]);
    }

    // The engine's provider priority: Everything after the own index and
    // before the clipboard, on a full tie of match and use.
    #[test]
    fn on_a_tie_everything_comes_before_the_clipboard_command() {
        let (everything, _) = provider();
        let folder = entry(Path::new("/d/Clear clipboard history"), true, 0);
        everything.publish("clear clipboard history", vec![folder]);
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(ClipboardProvider::new(10, Box::new(|| NOW))));
        engine.add_provider(Box::new(Arc::clone(&everything)));
        let found: Vec<String> = engine
            .search("clear clipboard history")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(
            found,
            ["file:/d/Clear clipboard history", "cmd:clear-clipboard"]
        );
    }

    // A whole-disk file picked in this process is a recent item: found again
    // by its id, without I/O. Everything itself lists nothing on the empty bar.
    #[test]
    fn a_picked_whole_disk_file_shows_as_recent_on_the_empty_bar() {
        let (everything, _) = provider();
        everything.publish("buget", vec![file("/d/buget.xlsx")]);
        let mut empty = Vec::new();
        everything.empty(&mut empty);
        assert!(empty.is_empty());
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&everything)));
        assert!(engine.search("").is_empty());
        engine.search("buget");
        assert!(matches!(
            engine.execute("file:/d/buget.xlsx", false, NOW),
            Outcome::Run { .. }
        ));
        let recent: Vec<String> = engine.search("").into_iter().map(|r| r.id).collect();
        assert_eq!(recent, ["file:/d/buget.xlsx"]);
    }

    // Criterion 7.
    #[test]
    fn search_returns_at_once_while_the_shell_thread_waits() {
        let (everything, _) = provider();
        let (sender, receiver) = mpsc::channel();
        let shell = Arc::clone(&everything);
        thread::spawn(move || sender.send(shell.next_request()).unwrap());
        thread::sleep(Duration::from_millis(50));
        let started = Instant::now();
        assert!(search(&everything, "buget").is_empty());
        assert!(started.elapsed() < Duration::from_millis(200));
        let handed = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(handed, ("buget".into(), "buget".into()));
    }

    // Criterion 7.
    #[test]
    fn debug_prints_counts_and_no_path_or_query() {
        let (everything, _) = provider_in(&[r"C:\Users\Ana\Documents"], None);
        everything.publish("buget", vec![file(r"D:\Proiecte\buget-2026.xlsx")]);
        search(&everything, "secret plans");
        let printed = format!("{everything:?}");
        for private in ["buget", "Proiecte", "secret", "plans", "Ana"] {
            assert!(!printed.contains(private), "{printed}");
        }
        assert!(printed.contains("roots: 1"), "{printed}");
        assert!(printed.contains("batches: 1"), "{printed}");
        assert!(printed.contains("remembered: 1"), "{printed}");
        assert!(printed.contains("wanted: true"), "{printed}");
    }

    /// Everything's answer when it finds nothing.
    fn no_hits(_search: &str) -> Result<Vec<FileEntry>, String> {
        Ok(Vec::new())
    }

    /// Serves the next request with `answer`, recording the search it got.
    fn serve(
        everything: &EverythingProvider,
        answer: Result<Vec<FileEntry>, String>,
    ) -> (Served, Vec<String>) {
        let mut asked = Vec::new();
        let excludes = strings(&["node_modules"]);
        let served = everything.serve_next(&excludes, Some("C:\\Windows"), |search| {
            asked.push(search.to_string());
            answer
        });
        (served, asked)
    }

    #[test]
    fn serving_asks_with_the_built_search_and_publishes_the_answer() {
        let (everything, _) = provider();
        search(&everything, "buget");
        let (served, asked) = serve(&everything, Ok(vec![file("/d/buget.xlsx")]));
        assert_eq!(asked, [r#""buget" !"\node_modules\" !"C:\Windows\""#]);
        assert_eq!(
            served,
            Served {
                changed: true,
                log: Some("Everything available".into())
            }
        );
        assert_eq!(ids(&search(&everything, "buget")), ["file:/d/buget.xlsx"]);
        // Available again: nothing to log; an empty answer changes nothing.
        search(&everything, "raport 2");
        let served = everything.serve_next(&[], None, no_hits);
        assert_eq!(
            served,
            Served {
                changed: false,
                log: None
            }
        );
    }

    #[test]
    fn serving_logs_only_when_everything_comes_or_goes_and_backs_off_on_failure() {
        let (everything, clock) = provider();
        search(&everything, "buget");
        let (served, _) = serve(&everything, Err("IPC window not found".into()));
        assert_eq!(
            served,
            Served {
                changed: false,
                log: Some("Everything not available: IPC window not found".into())
            }
        );
        search(&everything, "buget");
        assert_eq!(pending(&everything), None);
        clock.store(NOW + BACKOFF_SECS, Ordering::SeqCst);
        let (served, _) = serve(&everything, Err("query timed out".into()));
        assert_eq!(served.log, None);
        clock.store(NOW + 2 * BACKOFF_SECS, Ordering::SeqCst);
        search(&everything, "buget");
        let (served, _) = serve(&everything, Ok(vec![file("/d/buget.xlsx")]));
        assert_eq!(served.log, Some("Everything available".into()));
    }

    #[test]
    fn a_request_without_a_word_to_search_is_answered_empty_without_asking() {
        let (everything, _) = provider();
        // `search` never wants such a query; serving one anyway asks nothing:
        // a first answer would have logged whether Everything is available.
        everything.state.lock().unwrap().wanted = request("\"\"", "\"\"");
        let served = everything.serve_next(&[], None, no_hits);
        assert_eq!(
            served,
            Served {
                changed: false,
                log: None
            }
        );
        search(&everything, "buget");
        let served = everything.serve_next(&[], None, no_hits);
        assert_eq!(served.log, Some("Everything available".into()));
    }
}
