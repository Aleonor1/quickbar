//! The file index: files and folders under the configured roots, searchable
//! by name. The shell builds the index on a background thread and keeps it
//! current by turning file watcher events into `FsChange`s; this module
//! decides what is indexed and how it ranks.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::ops::Bound;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::sync::{Arc, RwLock};
use std::time::UNIX_EPOCH;

use crate::item::{Action, Kind, ResultItem};
use crate::matcher::{score, Match, Query, Target};
use crate::provider::{Candidate, Provider, BY_ID};

/// How many folder levels below a root are indexed.
pub const MAX_DEPTH: usize = 12;
/// A file modified within this many seconds gets the recency bonus (7 days).
pub const RECENT_SECS: u64 = 7 * 24 * 60 * 60;
/// The most candidates one search hands to the engine, which applies learned
/// picks and frecency to them. A file the user picked before can still be
/// dropped when more than this many matches rank before it in the provider's
/// order: a better match, or an equal match that is recent or has a shorter
/// path (an accepted v1 trade-off).
const MAX_CANDIDATES: usize = 1000;
/// Added to the order of a recently modified file: above any path length term.
const RECENT_BONUS: u32 = 1_000_000_000;
/// Path lengths above this count as equally long.
const PATH_ROOM: u32 = 1_000_000;

/// Says whether the OS marks a path hidden (the Windows hidden attribute).
/// Dot names are always hidden; the shell passes the OS part in.
pub type HiddenFn = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Seconds since the unix epoch, as the shell's clock gives them.
pub type Clock = Box<dyn Fn() -> u64 + Send + Sync>;

/// One indexed file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Last modification, unix seconds (0 when unknown).
    pub modified: u64,
}

/// A change on disk, as the shell's file watcher reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsChange {
    Created(PathBuf),
    Removed(PathBuf),
    Renamed(PathBuf, PathBuf),
    Modified(PathBuf),
}

/// An entry with its name folded once, when it is indexed. Slots order and
/// compare by path alone, so the path is stored once and a folder's
/// descendants are one contiguous range of the set.
struct Slot {
    entry: FileEntry,
    target: Target,
}

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        self.entry.path == other.entry.path
    }
}

impl Eq for Slot {}

impl PartialOrd for Slot {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Slot {
    fn cmp(&self, other: &Self) -> Ordering {
        self.entry.path.cmp(&other.entry.path)
    }
}

impl Borrow<Path> for Slot {
    fn borrow(&self) -> &Path {
        &self.entry.path
    }
}

/// What the index does not change once built.
struct Rules {
    roots: Vec<PathBuf>,
    excludes: Vec<String>,
    max_entries: usize,
    max_depth: usize,
    is_hidden: HiddenFn,
}

/// One step of a prepared change.
enum Op {
    Put(FileEntry),
    Remove(PathBuf),
}

/// Every indexed entry, ordered by path.
pub struct FileIndex {
    rules: Arc<Rules>,
    slots: BTreeSet<Slot>,
}

/// The roots to index: the configured ones, or `defaults` (Desktop,
/// Documents, Downloads, those the OS knows) when none are configured.
pub fn resolve_roots(
    configured: &[String],
    defaults: impl IntoIterator<Item = Option<PathBuf>>,
) -> Vec<PathBuf> {
    if configured.is_empty() {
        defaults.into_iter().flatten().collect()
    } else {
        configured.iter().map(PathBuf::from).collect()
    }
}

/// Walks `roots` breadth first and indexes what it finds. Hidden entries
/// (dot names, and what `is_hidden` says), entries named in `excludes` at any
/// depth, symlinks to folders, and anything deeper than `max_depth` levels
/// are skipped; indexing stops at `max_entries`. A folder that cannot be read
/// is skipped.
pub fn build_index(
    roots: &[PathBuf],
    excludes: &[String],
    max_entries: usize,
    max_depth: usize,
    is_hidden: HiddenFn,
) -> FileIndex {
    let rules = Rules {
        roots: roots.to_vec(),
        excludes: excludes.to_vec(),
        max_entries,
        max_depth,
        is_hidden,
    };
    let mut index = FileIndex {
        rules: Arc::new(rules),
        slots: BTreeSet::new(),
    };
    for root in roots {
        let ops = index.scan(root, 0);
        index.commit(ops);
    }
    index
}

impl FileIndex {
    /// The indexed entries, in path order.
    pub fn entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.slots.iter().map(|slot| &slot.entry)
    }

    /// The entry at `path`, when it is indexed.
    pub fn get(&self, path: &Path) -> Option<&FileEntry> {
        self.slots.get(path).map(|slot| &slot.entry)
    }

    /// Applies one change; `true` when the index changed. A change outside
    /// the roots, under an excluded or hidden path, or to something that is
    /// gone from disk changes nothing.
    pub fn apply(&mut self, change: FsChange) -> bool {
        let ops = self.prepare(change, &[]);
        self.commit(ops)
    }

    /// Reads the disk for what `change` means for the index, without
    /// touching the index: the slow half of `apply`. `pending` are the steps
    /// of earlier changes in the same batch, which are not committed yet.
    fn prepare(&self, change: FsChange, pending: &[Op]) -> Vec<Op> {
        match change {
            FsChange::Created(path) | FsChange::Modified(path) => self.add(&path, pending),
            FsChange::Removed(path) => vec![Op::Remove(path)],
            FsChange::Renamed(from, to) => {
                let mut ops = vec![Op::Remove(from)];
                ops.extend(self.add(&to, &ops));
                ops
            }
        }
    }

    /// Changes the index as `ops` say, and nothing else: the quick half of
    /// `apply`. `true` when anything changed.
    fn commit(&mut self, ops: Vec<Op>) -> bool {
        let mut changed = false;
        for op in ops {
            changed |= match op {
                Op::Put(entry) => self.put(entry),
                Op::Remove(path) => self.remove(&path),
            };
        }
        changed
    }

    /// Indexes what is below the folder `start`, which sits `depth` levels
    /// below its root, breadth first and at most as many entries as there is
    /// room for.
    fn scan(&self, start: &Path, depth: usize) -> Vec<Op> {
        let room = self.rules.max_entries.saturating_sub(self.slots.len());
        let mut ops = Vec::new();
        let mut queue = VecDeque::from([(start.to_path_buf(), depth)]);
        while let Some((dir, depth)) = queue.pop_front() {
            if depth >= self.rules.max_depth {
                continue;
            }
            let Ok(items) = fs::read_dir(&dir) else {
                continue;
            };
            for item in items.flatten() {
                let path = item.path();
                if !self.rules.admits(&path) {
                    continue;
                }
                let Some(entry) = entry_at(&path) else {
                    continue;
                };
                if ops.len() >= room {
                    return ops;
                }
                if entry.is_dir {
                    queue.push_back((path, depth + 1));
                }
                ops.push(Op::Put(entry));
            }
        }
        ops
    }

    /// The steps to index `path`, and what is below it when it is a folder
    /// not indexed yet (a folder moved in from elsewhere arrives as one
    /// event). A folder an earlier step of the batch removes counts as not
    /// indexed, so a folder removed and created again is scanned again.
    fn add(&self, path: &Path, pending: &[Op]) -> Vec<Op> {
        let Some(depth) = self.rules.depth_of(path) else {
            return Vec::new();
        };
        let Some(entry) = entry_at(path) else {
            return Vec::new();
        };
        let removed = pending
            .iter()
            .any(|op| matches!(op, Op::Remove(gone) if path.starts_with(gone)));
        let scan = entry.is_dir && (removed || !self.slots.contains(path));
        let mut ops = vec![Op::Put(entry)];
        if scan {
            ops.extend(self.scan(path, depth));
        }
        ops
    }

    /// Removes `path`, and everything below it when it was a folder; `true`
    /// when something was removed. The descendants of a folder follow it
    /// directly in path order, so this costs the size of the folder, not of
    /// the index.
    fn remove(&mut self, path: &Path) -> bool {
        let Some(slot) = self.slots.take(path) else {
            return false;
        };
        if slot.entry.is_dir {
            let below: Vec<PathBuf> = self
                .slots
                .range::<Path, _>((Bound::Excluded(path), Bound::Unbounded))
                .take_while(|slot| slot.entry.path.starts_with(path))
                .map(|slot| slot.entry.path.clone())
                .collect();
            for path in &below {
                self.slots.remove(path.as_path());
            }
        }
        true
    }

    /// Adds or replaces `entry`; `true` when the index changed (it did not
    /// when the entry is the same, or the index is full).
    fn put(&mut self, entry: FileEntry) -> bool {
        match self.slots.get(entry.path.as_path()) {
            Some(old) if old.entry == entry => return false,
            None if self.slots.len() >= self.rules.max_entries => return false,
            _ => {}
        }
        let target = Target::new(&entry.name);
        self.slots.replace(Slot { entry, target });
        true
    }
}

impl Rules {
    /// Whether the name at the end of `path` is neither hidden nor excluded.
    fn admits(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        !(name.starts_with('.')
            || self.excludes.iter().any(|e| e.eq_ignore_ascii_case(&name))
            || (self.is_hidden)(path))
    }

    /// How many levels `path` sits below its root, when it is below one and
    /// no name on the way is hidden or excluded.
    fn depth_of(&self, path: &Path) -> Option<usize> {
        for (depth, ancestor) in path.ancestors().enumerate() {
            if self.roots.iter().any(|root| root == ancestor) {
                return (depth > 0 && depth <= self.max_depth).then_some(depth);
            }
            if !self.admits(ancestor) {
                return None;
            }
        }
        None
    }
}

/// The entry for `path` as it is on disk now; `None` when it is gone, cannot
/// be read, or is a symlink to a folder (which could loop).
fn entry_at(path: &Path) -> Option<FileEntry> {
    let link = fs::symlink_metadata(path).ok()?.is_symlink();
    let meta = fs::metadata(path).ok()?;
    if link && meta.is_dir() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Some(FileEntry {
        path: path.to_path_buf(),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        is_dir: meta.is_dir(),
        modified: modified.map_or(0, |d| d.as_secs()),
    })
}

/// Searches the file index by file name.
pub struct FileProvider {
    index: RwLock<FileIndex>,
    clock: Clock,
    /// The user's home folder, shown as `~` in subtitles.
    home: Option<PathBuf>,
}

impl FileProvider {
    /// An empty provider; `publish` fills it. `clock` gives the current unix
    /// time for the recency bonus.
    pub fn new(clock: Clock, home: Option<PathBuf>) -> Self {
        let empty = build_index(&[], &[], 0, MAX_DEPTH, Arc::new(|_| false));
        FileProvider {
            index: RwLock::new(empty),
            clock,
            home,
        }
    }

    /// Replaces the index with a freshly built one.
    pub fn publish(&self, index: FileIndex) {
        *self.index.write().unwrap() = index;
    }

    /// Applies a batch of changes; `true` when the index changed. The disk is
    /// read while searches can still run, and the write lock is held only to
    /// commit what was read.
    pub fn apply(&self, changes: Vec<FsChange>) -> bool {
        let ops: Vec<Op> = {
            let index = self.index.read().unwrap();
            let mut ops = Vec::new();
            for change in changes {
                let more = index.prepare(change, &ops);
                ops.extend(more);
            }
            ops
        };
        self.index.write().unwrap().commit(ops)
    }

    /// The parent folder of `path`, with the home folder shortened to `~`.
    fn parent_label(&self, path: &Path) -> String {
        let parent = path.parent().unwrap_or(path);
        match self
            .home
            .as_deref()
            .and_then(|h| parent.strip_prefix(h).ok())
        {
            Some(rest) if rest.as_os_str().is_empty() => "~".into(),
            Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
            None => parent.display().to_string(),
        }
    }

    fn candidate(&self, entry: &FileEntry, matched: Match) -> Candidate {
        let path = entry.path.to_string_lossy().into_owned();
        let item = ResultItem {
            id: format!("file:{path}"),
            title: entry.name.clone(),
            subtitle: self.parent_label(&entry.path),
            kind: if entry.is_dir {
                Kind::Folder
            } else {
                Kind::File
            },
            icon: None,
        };
        let mut candidate = Candidate::new(
            item,
            Action::Open {
                target: path.clone(),
            },
            matched,
        );
        candidate.alt_action = Some(Action::Reveal { path });
        candidate
    }
}

impl Provider for FileProvider {
    fn id(&self) -> &'static str {
        "files"
    }

    /// Hands over the matcher's score, so a file ranks against other
    /// providers' results by match like any result. Between files with the
    /// same tier and score, one modified in the last 7 days comes first, then
    /// the shorter path (`Candidate::order`). Only the best `MAX_CANDIDATES`
    /// in that order are handed over: a one-letter query matches nearly every
    /// file.
    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        let now = (self.clock)();
        let index = self.index.read().unwrap();
        let mut found: Vec<(Match, u32, &FileEntry)> = index
            .slots
            .iter()
            .filter_map(|slot| {
                let matched = score(query, &slot.target)?;
                Some((matched, order(&slot.entry, now), &slot.entry))
            })
            .collect();
        let best_first = |a: &(Match, u32, &FileEntry), b: &(Match, u32, &FileEntry)| {
            (b.0.tier, b.0.score, b.1).cmp(&(a.0.tier, a.0.score, a.1))
        };
        if found.len() > MAX_CANDIDATES {
            found.select_nth_unstable_by(MAX_CANDIDATES - 1, best_first);
            found.truncate(MAX_CANDIDATES);
        }
        found.sort_by(best_first);
        out.extend(found.into_iter().map(|(matched, order, entry)| Candidate {
            order,
            ..self.candidate(entry, matched)
        }));
    }

    /// By path in the index, not a scan.
    fn lookup(&self, id: &str, _query: &str) -> Option<Candidate> {
        let path = Path::new(id.strip_prefix("file:")?);
        let index = self.index.read().unwrap();
        let slot = index.slots.get(path)?;
        Some(Candidate {
            order: order(&slot.entry, (self.clock)()),
            ..self.candidate(&slot.entry, BY_ID)
        })
    }
}

/// The provider's order of a file at `now`: modified in the last 7 days
/// first, then the shorter path.
fn order(entry: &FileEntry, now: u64) -> u32 {
    let recent = now.saturating_sub(entry.modified) <= RECENT_SECS;
    let bonus = if recent { RECENT_BONUS } else { 0 };
    let len = entry.path.as_os_str().len().min(PATH_ROOM as usize) as u32;
    bonus + PATH_ROOM - len
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{AppEntry, AppLaunch, AppSource, AppsProvider};
    use crate::clipboard::ClipboardProvider;
    use crate::commands::CommandsProvider;
    use crate::engine::{Engine, Outcome};
    use crate::os::{command_for, CommandLine};
    use crate::settings::Settings;
    use crate::system::SystemProvider;
    use crate::tests::temp_dir;
    use std::collections::BTreeSet;
    use std::fs::File;
    use std::time::Duration;

    const NOW: u64 = 2_000_000_000;
    const DAY: u64 = 86_400;

    fn never_hidden() -> HiddenFn {
        Arc::new(|_| false)
    }

    fn excludes() -> Vec<String> {
        Settings::default().file_excludes
    }

    fn build(root: &Path, max_entries: usize) -> FileIndex {
        let roots = [root.to_path_buf()];
        build_index(&roots, &excludes(), max_entries, MAX_DEPTH, never_hidden())
    }

    /// Writes a file (and its folders) under `root`. `relative` is `/`-separated;
    /// the path is built one component at a time so it is native on every OS.
    fn touch(root: &Path, relative: &str) -> PathBuf {
        let path = relative
            .split('/')
            .fold(root.to_path_buf(), |p, c| p.join(c));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "x").unwrap();
        path
    }

    fn set_modified(path: &Path, unix_secs: u64) {
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(unix_secs))
            .unwrap();
    }

    fn names(index: &FileIndex) -> BTreeSet<String> {
        index.entries().map(|e| e.name.clone()).collect()
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn provider_with(index: FileIndex, home: Option<PathBuf>) -> FileProvider {
        let provider = FileProvider::new(Box::new(|| NOW), home);
        provider.publish(index);
        provider
    }

    fn search(provider: &FileProvider, text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.search(&Query::new(text), &mut out);
        out
    }

    fn titles(candidates: &[Candidate]) -> Vec<&str> {
        candidates.iter().map(|c| c.item.title.as_str()).collect()
    }

    /// The engine over one file provider, as the shell builds it.
    fn engine_over(index: FileIndex) -> Engine {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::new(provider_with(index, None))));
        engine
    }

    /// The subtitles (parent folders) of the results for `text`, in order.
    fn subtitles(engine: &Engine, text: &str) -> Vec<String> {
        engine
            .search(text)
            .into_iter()
            .map(|r| r.subtitle)
            .collect()
    }

    #[test]
    fn touch_returns_the_native_path_form_for_a_nested_relative_path() {
        let root = temp_dir("files-touch-native");
        let path = touch(&root, "a/b/c.txt");
        assert_eq!(
            path.display().to_string(),
            root.join("a").join("b").join("c.txt").display().to_string()
        );
    }

    fn depth_tree(name: &str) -> PathBuf {
        let root = temp_dir(name);
        touch(&root, "Docs/Raport Școală.docx");
        touch(&root, "Docs/.secret.txt");
        touch(&root, "node_modules/x.js");
        let deep: Vec<String> = (1..=13).map(|n| n.to_string()).collect();
        touch(&root, &format!("deep/{}/far.txt", deep.join("/")));
        root
    }

    #[test]
    fn indexes_files_and_folders_but_not_hidden_excluded_or_too_deep_entries() {
        let root = depth_tree("files-tree");
        let index = build(&root, 1000);
        let found = names(&index);
        assert!(found.contains("Raport Școală.docx"));
        assert!(found.contains("Docs"));
        assert!(!found.contains(".secret.txt"));
        assert!(!found.contains("node_modules"));
        assert!(!found.contains("x.js"));
        assert!(!found.contains("far.txt"));
        let entry = index.get(&root.join("Docs/Raport Școală.docx")).unwrap();
        assert!(!entry.is_dir && entry.modified > 0);
        assert!(index.get(&root.join("Docs")).unwrap().is_dir);
    }

    #[test]
    fn the_twelfth_level_is_indexed_and_the_thirteenth_is_not() {
        let root = depth_tree("files-depth");
        let found = names(&build(&root, 1000));
        // deep is level 1, so the folder "11" is level 12 and "12" is level 13.
        assert!(found.contains("11"));
        assert!(!found.contains("12"));
    }

    #[test]
    fn stops_at_max_entries_without_error() {
        let root = temp_dir("files-max");
        for name in ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] {
            touch(&root, name);
        }
        assert_eq!(build(&root, 3).entries().count(), 3);
        assert_eq!(build(&root, 0).entries().count(), 0);
    }

    #[test]
    fn a_full_index_keeps_the_shallow_entries() {
        let root = temp_dir("files-shallow");
        touch(&root, "top.txt");
        touch(&root, "a/b/c/deep.txt");
        let found = names(&build(&root, 2));
        assert!(found.contains("top.txt"));
        assert!(found.contains("a"));
    }

    #[test]
    fn excluded_names_are_skipped_at_any_depth_whatever_their_case() {
        let root = temp_dir("files-excluded");
        touch(&root, "src/keep.txt");
        touch(&root, "src/Node_Modules/x.js");
        touch(&root, "a/b/.git/config");
        touch(&root, "a/$RECYCLE.BIN/y.txt");
        assert_eq!(
            names(&build(&root, 100)),
            set(&["src", "keep.txt", "a", "b"])
        );
    }

    #[test]
    fn the_platform_predicate_hides_entries() {
        let root = temp_dir("files-predicate");
        touch(&root, "shown.txt");
        touch(&root, "private.txt");
        touch(&root, "vault/inside.txt");
        let hidden: HiddenFn = Arc::new(|path| {
            path.file_name()
                .is_some_and(|n| n == "private.txt" || n == "vault")
        });
        let roots = [root.clone()];
        let index = build_index(&roots, &excludes(), 100, MAX_DEPTH, hidden);
        assert_eq!(names(&index), set(&["shown.txt"]));
    }

    #[test]
    fn a_root_that_is_missing_or_not_a_folder_adds_nothing() {
        let root = temp_dir("files-badroots");
        let file = touch(&root, "plain.txt");
        let roots = [root.join("missing"), file, root.join("also-missing")];
        let index = build_index(&roots, &excludes(), 100, MAX_DEPTH, never_hidden());
        assert_eq!(index.entries().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_is_skipped_by_build_and_apply() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir("files-denied");
        touch(&root, "ok.txt");
        let locked = root.join("locked");
        touch(&root, "locked/inside.txt");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // A superuser reads it anyway; then the folder is simply readable.
        let readable = fs::read_dir(&locked).is_ok();

        let mut index = build(&root, 100);
        index.apply(FsChange::Created(locked.join("inside.txt")));
        index.apply(FsChange::Created(locked.clone()));

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(names(&index).is_superset(&set(&["ok.txt", "locked"])));
        assert_eq!(names(&index).contains("inside.txt"), readable);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_to_folders_are_skipped_so_loops_end_and_file_links_are_kept() {
        use std::os::unix::fs::symlink;
        let root = temp_dir("files-links");
        touch(&root, "real/file.txt");
        symlink(&root, root.join("real/loop")).unwrap();
        symlink(root.join("real/file.txt"), root.join("link.txt")).unwrap();
        symlink(root.join("missing"), root.join("broken")).unwrap();
        let found = names(&build(&root, 100));
        assert_eq!(found, set(&["real", "file.txt", "link.txt"]));
    }

    #[test]
    fn roots_come_from_the_settings_or_else_the_defaults() {
        let defaults = || vec![Some(PathBuf::from("/d")), None, Some(PathBuf::from("/e"))];
        assert_eq!(
            resolve_roots(&[], defaults()),
            vec![PathBuf::from("/d"), PathBuf::from("/e")]
        );
        assert_eq!(
            resolve_roots(&["/x".to_string(), "/y".to_string()], defaults()),
            vec![PathBuf::from("/x"), PathBuf::from("/y")]
        );
    }

    #[test]
    fn finds_a_name_with_diacritics_folded_and_shows_the_parent_folder() {
        let root = depth_tree("files-search");
        let provider = provider_with(build(&root, 1000), None);
        let found = search(&provider, "raport scoala");
        assert_eq!(titles(&found), ["Raport Școală.docx"]);
        assert_eq!(
            found[0].item.subtitle,
            root.join("Docs").display().to_string()
        );
        assert_eq!(found[0].item.kind, Kind::File);
        assert_eq!(provider.id(), "files");
    }

    #[test]
    fn searches_the_file_name_only() {
        let root = temp_dir("files-name-only");
        touch(&root, "Docs/Raport.docx");
        let provider = provider_with(build(&root, 100), None);
        assert_eq!(titles(&search(&provider, "docs")), ["Docs"]);
        let root_name = root.file_name().unwrap().to_string_lossy().into_owned();
        assert!(search(&provider, &root_name).is_empty());
    }

    #[test]
    fn a_folder_is_a_folder_result_and_the_home_folder_shows_as_a_tilde() {
        let root = temp_dir("files-home");
        touch(&root, "Docs/Plans/Roadmap.txt");
        touch(&root, "Top.txt");
        let sep = MAIN_SEPARATOR;
        let provider = provider_with(build(&root, 100), Some(root.clone()));
        let plans = search(&provider, "plans");
        assert_eq!(plans[0].item.kind, Kind::Folder);
        assert_eq!(plans[0].item.subtitle, format!("~{sep}Docs"));
        assert_eq!(
            search(&provider, "roadmap")[0].item.subtitle,
            format!("~{sep}Docs{sep}Plans")
        );
        assert_eq!(search(&provider, "top")[0].item.subtitle, "~");
        let elsewhere = provider_with(build(&root, 100), Some(root.join("other")));
        assert_eq!(
            search(&elsewhere, "top")[0].item.subtitle,
            root.display().to_string()
        );
    }

    #[test]
    fn finds_a_file_or_folder_by_its_id_as_a_search_does() {
        let root = temp_dir("files-lookup");
        touch(&root, "Docs/Roadmap.txt");
        let provider = provider_with(build(&root, 100), Some(root.clone()));
        for name in ["roadmap", "docs"] {
            let found = search(&provider, name).remove(0);
            let id = found.item.id.clone();
            let expected = Candidate {
                matched: BY_ID,
                ..found
            };
            assert_eq!(provider.lookup(&id, name), Some(expected));
        }
        let gone = format!("file:{}", root.join("Gone.txt").to_string_lossy());
        assert_eq!(provider.lookup(&gone, "gone"), None);
        assert_eq!(provider.lookup("app:roadmap", "roadmap"), None);
    }

    #[test]
    fn apply_adds_a_created_file_and_ignores_one_that_is_gone() {
        let root = temp_dir("files-created");
        touch(&root, "old.txt");
        let mut index = build(&root, 100);
        let fresh = touch(&root, "docs/fresh.txt");
        index.apply(FsChange::Created(fresh.clone()));
        assert_eq!(index.get(&fresh).unwrap().name, "fresh.txt");
        let gone = root.join("gone.txt");
        index.apply(FsChange::Created(gone.clone()));
        assert!(index.get(&gone).is_none());
    }

    #[test]
    fn apply_scans_a_folder_that_arrives_whole() {
        let root = temp_dir("files-moved-in");
        let mut index = build(&root, 100);
        touch(&root, "Moved/inner/a.txt");
        index.apply(FsChange::Created(root.join("Moved")));
        assert_eq!(names(&index), set(&["Moved", "inner", "a.txt"]));
        // A second event for the same folder changes nothing.
        index.apply(FsChange::Modified(root.join("Moved")));
        assert_eq!(index.entries().count(), 3);
    }

    #[test]
    fn apply_removes_a_file_and_a_folder_with_all_its_descendants() {
        let root = temp_dir("files-removed");
        let file = touch(&root, "keep/one.txt");
        touch(&root, "Gone/a/b.txt");
        touch(&root, "Gone2/c.txt");
        let mut index = build(&root, 100);
        index.apply(FsChange::Removed(file.clone()));
        assert!(index.get(&file).is_none());
        index.apply(FsChange::Removed(root.join("Gone")));
        assert_eq!(names(&index), set(&["keep", "Gone2", "c.txt"]));
        // Removing what is not indexed is harmless.
        index.apply(FsChange::Removed(root.join("never-there")));
        assert_eq!(index.entries().count(), 3);
    }

    #[test]
    fn apply_renames_a_file_and_updates_its_name() {
        let root = temp_dir("files-renamed");
        let from = touch(&root, "draft.txt");
        let mut index = build(&root, 100);
        let to = root.join("final.txt");
        fs::rename(&from, &to).unwrap();
        index.apply(FsChange::Renamed(from.clone(), to.clone()));
        assert!(index.get(&from).is_none());
        assert_eq!(index.get(&to).unwrap().name, "final.txt");
        assert_eq!(index.entries().count(), 1);
    }

    #[test]
    fn apply_renames_a_folder_and_moves_its_descendants() {
        let root = temp_dir("files-renamed-dir");
        touch(&root, "Old/inner/a.txt");
        let mut index = build(&root, 100);
        fs::rename(root.join("Old"), root.join("New")).unwrap();
        index.apply(FsChange::Renamed(root.join("Old"), root.join("New")));
        assert_eq!(names(&index), set(&["New", "inner", "a.txt"]));
        assert!(index.get(&root.join("New/inner/a.txt")).is_some());
    }

    #[test]
    fn apply_renames_into_an_excluded_place_removes_the_entry() {
        let root = temp_dir("files-renamed-out");
        let from = touch(&root, "a.txt");
        let mut index = build(&root, 100);
        let to = touch(&root, "node_modules/a.txt");
        index.apply(FsChange::Renamed(from, to));
        assert_eq!(index.entries().count(), 0);
    }

    #[test]
    fn apply_refreshes_the_modified_time() {
        let root = temp_dir("files-modified");
        let file = touch(&root, "a.txt");
        set_modified(&file, 1_000_000_000);
        let mut index = build(&root, 100);
        assert_eq!(index.get(&file).unwrap().modified, 1_000_000_000);
        set_modified(&file, 1_500_000_000);
        index.apply(FsChange::Modified(file.clone()));
        assert_eq!(index.get(&file).unwrap().modified, 1_500_000_000);
    }

    #[test]
    fn apply_ignores_excluded_hidden_outside_and_too_deep_paths() {
        let root = temp_dir("files-ignored");
        let outside = temp_dir("files-ignored-outside");
        touch(&root, "seed.txt");
        let hidden: HiddenFn = Arc::new(|p| p.file_name().is_some_and(|n| n == "vault"));
        let roots = [root.clone()];
        let mut index = build_index(&roots, &excludes(), 100, 2, hidden);
        let candidates = [
            touch(&root, "node_modules/x.js"),
            touch(&root, "src/node_modules/deep/y.js"),
            touch(&root, ".secret.txt"),
            touch(&root, "vault/z.txt"),
            touch(&root, "a/b/c.txt"),
            touch(&outside, "o.txt"),
            root.clone(),
        ];
        for path in candidates {
            index.apply(FsChange::Created(path));
        }
        assert_eq!(names(&index), set(&["seed.txt"]));
        index.apply(FsChange::Created(touch(&root, "a/inside.txt")));
        assert!(names(&index).contains("inside.txt"));
        index.apply(FsChange::Removed(outside.join("o.txt")));
        assert_eq!(index.entries().count(), 2);
    }

    #[test]
    fn apply_stops_adding_at_max_entries_but_still_refreshes_what_is_there() {
        let root = temp_dir("files-full");
        let one = touch(&root, "one.txt");
        let mut index = build(&root, 1);
        index.apply(FsChange::Created(touch(&root, "two.txt")));
        assert_eq!(index.entries().count(), 1);
        set_modified(&one, 1_500_000_000);
        index.apply(FsChange::Modified(one.clone()));
        assert_eq!(index.get(&one).unwrap().modified, 1_500_000_000);
    }

    #[test]
    fn the_provider_applies_a_batch_and_a_new_index_replaces_the_old() {
        let root = temp_dir("files-batch");
        touch(&root, "alpha.txt");
        let provider = provider_with(build(&root, 100), None);
        let beta = touch(&root, "beta.txt");
        provider.apply(vec![
            FsChange::Created(beta),
            FsChange::Removed(root.join("alpha.txt")),
        ]);
        assert_eq!(titles(&search(&provider, "txt")), ["beta.txt"]);
        provider.publish(build(&temp_dir("files-batch-empty"), 100));
        assert!(search(&provider, "txt").is_empty());
    }

    fn ranked_subtitles(root: &Path, text: &str) -> Vec<String> {
        let engine = engine_over(build(root, 100));
        subtitles(&engine, text)
            .into_iter()
            .map(|s| {
                s.trim_start_matches(&root.display().to_string())
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn a_file_modified_in_the_last_week_ranks_above_an_older_one() {
        let root = temp_dir("files-rank-recent");
        let old = touch(&root, "a/report.txt");
        let new = touch(&root, "longer-folder/report.txt");
        set_modified(&old, NOW - 30 * DAY);
        set_modified(&new, NOW - DAY);
        let order = ranked_subtitles(&root, "report");
        assert_eq!(
            order,
            [
                format!("{MAIN_SEPARATOR}longer-folder"),
                format!("{MAIN_SEPARATOR}a")
            ]
        );
    }

    #[test]
    fn with_equal_dates_the_shorter_path_ranks_first() {
        let root = temp_dir("files-rank-path");
        for relative in ["much-longer/report.txt", "b/report.txt", "mid/report.txt"] {
            set_modified(&touch(&root, relative), NOW - 2 * DAY);
        }
        let sep = MAIN_SEPARATOR;
        assert_eq!(
            ranked_subtitles(&root, "report"),
            [
                format!("{sep}b"),
                format!("{sep}mid"),
                format!("{sep}much-longer")
            ]
        );
    }

    #[test]
    fn the_week_boundary_counts_as_recent_and_a_future_date_does_too() {
        let root = temp_dir("files-rank-edge");
        set_modified(&touch(&root, "zzzz/report.txt"), NOW - RECENT_SECS);
        set_modified(&touch(&root, "a/report.txt"), NOW - RECENT_SECS - 1);
        set_modified(&touch(&root, "m/report.txt"), NOW + DAY);
        let sep = MAIN_SEPARATOR;
        assert_eq!(
            ranked_subtitles(&root, "report"),
            [format!("{sep}m"), format!("{sep}zzzz"), format!("{sep}a")]
        );
    }

    #[test]
    fn the_match_tier_outranks_recency() {
        let root = temp_dir("files-rank-tier");
        let prefix = touch(&root, "report.txt");
        let word = touch(&root, "my report.txt");
        set_modified(&prefix, NOW - 90 * DAY);
        set_modified(&word, NOW - DAY);
        let engine = engine_over(build(&root, 100));
        let found: Vec<String> = engine.search("rep").into_iter().map(|r| r.title).collect();
        assert_eq!(found, ["report.txt", "my report.txt"]);
    }

    /// The engine over the apps provider with `apps` and the file provider
    /// over `root`, as the shell builds it.
    fn engine_with_apps(root: &Path, apps: &[&str]) -> Engine {
        let provider = AppsProvider::new();
        provider.replace(
            apps.iter()
                .map(|name| AppEntry {
                    id: format!("app:{}", name.to_lowercase()),
                    name: name.to_string(),
                    launch: AppLaunch::Shortcut(PathBuf::from(format!("{name}.lnk"))),
                    source: AppSource::Shortcut,
                })
                .collect(),
        );
        let mut engine = engine_over(build(root, 100));
        engine.add_provider(Box::new(provider));
        engine
    }

    #[test]
    fn before_any_use_an_app_ranks_above_a_recent_file_that_matches_less_well() {
        let root = temp_dir("files-vs-apps");
        for name in ["notes.txt", "ZoomInstaller.exe", "DiscordSetup.exe"] {
            set_modified(&touch(&root, name), NOW - DAY);
        }
        let engine = engine_with_apps(&root, &["Notepad", "Zoom", "Discord"]);
        let found: Vec<Vec<String>> = ["note", "zo", "disc"]
            .into_iter()
            .map(|query| engine.search(query).into_iter().map(|r| r.title).collect())
            .collect();
        assert_eq!(
            found,
            [
                ["Notepad", "notes.txt"],
                ["Zoom", "ZoomInstaller.exe"],
                ["Discord", "DiscordSetup.exe"]
            ]
        );
    }

    /// Each provider's result sits between a better and a worse matching file
    /// of the same tier, so a score raised or lowered by any provider shows.
    #[test]
    fn a_file_and_a_same_tier_result_of_every_other_provider_rank_by_match() {
        let root = temp_dir("files-vs-providers");
        let expected = [
            ("note", ["notes", "Notepad", "notepad notes.txt"]),
            (
                "quit",
                ["quit.sh", "Quit quickbar", "quit quickbar log.txt"],
            ),
            ("rest", ["rest.c", "Restart", "restart log.txt"]),
            (
                "clear",
                [
                    "clear.txt",
                    "Clear clipboard history",
                    "clear clipboard history log.txt",
                ],
            ),
        ];
        for (_, [better, _, worse]) in expected {
            for name in [better, worse] {
                set_modified(&touch(&root, name), NOW - 30 * DAY);
            }
        }
        let mut engine = engine_with_apps(&root, &["Notepad"]);
        engine.add_provider(Box::new(CommandsProvider::new()));
        engine.add_provider(Box::new(SystemProvider::new()));
        engine.add_provider(Box::new(ClipboardProvider::new(50, Box::new(|| NOW))));
        for (query, titles) in expected {
            let found: Vec<String> = engine
                .search(query)
                .into_iter()
                .take(3)
                .map(|r| r.title)
                .collect();
            assert_eq!(found, titles, "query {query:?}");
        }
    }

    #[test]
    fn between_files_with_the_same_tier_and_score_recency_then_path_length_win_over_the_name() {
        let root = temp_dir("files-rank-same-score");
        set_modified(&touch(&root, "long-folder/report-a.txt"), NOW - DAY);
        set_modified(&touch(&root, "b/report-c.txt"), NOW - DAY);
        set_modified(&touch(&root, "a/report-b.txt"), NOW - 30 * DAY);
        let query = Query::new("report");
        let provider = provider_with(build(&root, 100), None);
        for found in search(&provider, "report") {
            let target = Target::new(&found.item.title);
            assert_eq!(Some(found.matched), score(&query, &target));
        }
        let engine = engine_over(build(&root, 100));
        let found: Vec<String> = engine
            .search("report")
            .into_iter()
            .map(|r| r.title)
            .collect();
        assert_eq!(found, ["report-c.txt", "report-a.txt", "report-b.txt"]);
    }

    #[test]
    fn the_handed_over_candidates_are_the_best_matches_before_the_most_recent() {
        let root = temp_dir("files-cap-match");
        for n in 0..MAX_CANDIDATES {
            set_modified(&touch(&root, &format!("f{n}/notes.txt")), NOW - DAY);
        }
        set_modified(&touch(&root, "old/note.txt"), NOW - 40 * DAY);
        let provider = provider_with(build(&root, 10_000), None);
        let found = search(&provider, "note");
        assert_eq!(found.len(), MAX_CANDIDATES);
        assert_eq!(found[0].item.title, "note.txt");
    }

    #[test]
    fn a_file_used_before_ranks_above_an_unused_app_of_the_same_tier() {
        let root = temp_dir("files-used-vs-app");
        let notes = touch(&root, "notes.txt");
        set_modified(&notes, NOW - 30 * DAY);
        let engine = engine_with_apps(&root, &["Notepad"]);
        let id = format!("file:{}", notes.display());
        assert_eq!(ids_of(&engine, "notes"), [id.as_str()]);
        engine.execute(&id, false, NOW);
        assert_eq!(ids_of(&engine, "note"), [id.as_str(), "app:notepad"]);
    }

    fn ids_of(engine: &Engine, text: &str) -> Vec<String> {
        engine.search(text).into_iter().map(|r| r.id).collect()
    }

    #[test]
    fn a_search_hands_over_only_the_best_candidates() {
        let root = temp_dir("files-cap");
        for n in 0..=MAX_CANDIDATES {
            set_modified(&touch(&root, &format!("f{n}/note.txt")), NOW - 40 * DAY);
        }
        let fresh = touch(&root, "zzzzzzzzzzzzzzzzzzzz/note.txt");
        set_modified(&fresh, NOW - DAY);
        let provider = provider_with(build(&root, 10_000), None);
        let found = search(&provider, "note");
        assert_eq!(found.len(), MAX_CANDIDATES);
        assert_eq!(found[0].item.id, format!("file:{}", fresh.display()));
    }

    #[test]
    fn executing_a_file_opens_it_and_the_alternate_reveals_it() {
        let root = temp_dir("files-execute");
        let file = touch(&root, "Report.txt");
        let path = file.to_string_lossy().into_owned();
        let engine = engine_over(build(&root, 100));
        let id = format!("file:{path}");
        assert_eq!(engine.search("report")[0].id, id);
        assert_eq!(
            engine.execute(&id, false, NOW),
            Outcome::Run {
                action: Action::Open {
                    target: path.clone()
                },
                hide: true
            }
        );
        let reveal = Action::Reveal { path: path.clone() };
        assert_eq!(
            engine.execute(&id, true, NOW),
            Outcome::Run {
                action: reveal.clone(),
                hide: true
            }
        );
        assert_eq!(
            command_for(&reveal),
            Some(CommandLine {
                program: "explorer.exe".into(),
                args: vec![format!("/select,{path}")]
            })
        );
    }

    #[test]
    fn removing_a_folder_leaves_siblings_whose_names_start_the_same() {
        let root = temp_dir("files-prefix");
        touch(&root, "a/x.txt");
        touch(&root, "a.txt");
        touch(&root, "ab/y.txt");
        touch(&root, "a b/z.txt");
        let mut index = build(&root, 100);
        assert!(index.apply(FsChange::Removed(root.join("a"))));
        assert_eq!(
            names(&index),
            set(&["a.txt", "ab", "y.txt", "a b", "z.txt"])
        );
    }

    #[test]
    fn apply_says_whether_the_index_changed() {
        let root = temp_dir("files-changed");
        let file = touch(&root, "a.txt");
        let mut index = build(&root, 100);
        // Nothing differs from what was indexed.
        assert!(!index.apply(FsChange::Modified(file.clone())));
        assert!(!index.apply(FsChange::Created(touch(&root, ".hidden"))));
        assert!(!index.apply(FsChange::Removed(root.join("never-there"))));
        set_modified(&file, 1_500_000_000);
        assert!(index.apply(FsChange::Modified(file.clone())));
        assert!(index.apply(FsChange::Removed(file)));
    }

    #[test]
    fn the_provider_says_whether_a_batch_changed_the_index() {
        let root = temp_dir("files-batch-changed");
        let provider = provider_with(build(&root, 100), None);
        assert!(!provider.apply(vec![FsChange::Created(touch(&root, "node_modules/x.js"))]));
        assert!(provider.apply(vec![FsChange::Created(touch(&root, "new.txt"))]));
        assert!(!provider.apply(Vec::new()));
    }

    #[test]
    fn removing_many_folders_from_a_large_index_leaves_the_rest() {
        let root = temp_dir("files-many");
        for d in 0..30 {
            for f in 0..5 {
                touch(&root, &format!("folder{d:02}/file{f}.txt"));
            }
        }
        let mut index = build(&root, 1000);
        assert_eq!(index.entries().count(), 30 * 6);
        for d in 0..29 {
            index.apply(FsChange::Removed(root.join(format!("folder{d:02}"))));
        }
        assert_eq!(index.entries().count(), 6);
        assert!(index.get(&root.join("folder29/file4.txt")).is_some());
    }

    #[test]
    fn a_file_picked_before_stays_listed_and_first_after_newer_matches_arrive() {
        let root = temp_dir("files-used");
        let old = touch(&root, "archive/projects/long/path/report.txt");
        set_modified(&old, NOW - 90 * DAY);
        let provider = Arc::new(provider_with(build(&root, 10_000), None));
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Arc::clone(&provider)));
        let id = format!("file:{}", old.display());
        assert!(engine.search("report").iter().any(|r| r.id == id));
        engine.execute(&id, false, NOW);
        let newer: Vec<FsChange> = (0..150)
            .map(|n| {
                let file = touch(&root, &format!("n{n}/report.txt"));
                set_modified(&file, NOW - DAY);
                FsChange::Created(file)
            })
            .collect();
        assert!(provider.apply(newer));
        let results = engine.search("report");
        assert_eq!(results[0].id, id);
        assert_eq!(search(&provider, "report").len(), 151);
    }

    #[test]
    fn slots_compare_by_path_alone() {
        let slot = |path: &str, name: &str| Slot {
            entry: FileEntry {
                path: PathBuf::from(path),
                name: name.into(),
                is_dir: false,
                modified: 0,
            },
            target: Target::new(name),
        };
        assert!(slot("/a/b", "one") == slot("/a/b", "two"));
        assert_eq!(
            slot("/a/b", "x").partial_cmp(&slot("/a/c", "x")),
            Some(Ordering::Less)
        );
    }

    #[test]
    fn a_folder_removed_and_created_in_one_batch_keeps_its_contents() {
        let root = temp_dir("files-recreated");
        touch(&root, "d/f.txt");
        let provider = provider_with(build(&root, 100), None);
        let d = root.join("d");
        provider.apply(vec![FsChange::Removed(d.clone()), FsChange::Created(d)]);
        assert_eq!(titles(&search(&provider, "f.txt")), ["f.txt"]);
        assert_eq!(titles(&search(&provider, "d")), ["d"]);
    }
}
