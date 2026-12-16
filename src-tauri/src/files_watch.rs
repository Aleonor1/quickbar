//! Keeps the file index current: builds it on a background thread, then
//! watches the roots and applies the changes in batches. What is indexed and
//! how it ranks is decided in `quickbar_core::files`.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use notify::event::{ModifyKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use quickbar_core::files::{
    build_index, resolve_roots, FileIndex, FileProvider, FsChange, HiddenFn, MAX_DEPTH,
};
use quickbar_core::settings::Settings;
use tauri::{AppHandle, Emitter};

use crate::platform;

/// Changes are applied at most this often.
const BATCH_WINDOW: Duration = Duration::from_millis(500);

/// The current unix time, for the provider's recency bonus.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The folders the own index covers: the configured roots, else Desktop,
/// Documents and Downloads.
pub fn roots(settings: &Settings) -> Vec<PathBuf> {
    resolve_roots(
        &settings.file_roots,
        [
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
        ],
    )
}

/// Starts the background indexer: build, publish, then watch and apply.
pub fn start(provider: Arc<FileProvider>, settings: &Settings, app: AppHandle) {
    let roots = roots(settings);
    let excludes = settings.file_excludes.clone();
    let max_entries = settings.file_max_entries;
    thread::spawn(move || {
        run(&provider, &roots, &excludes, max_entries, || announce(&app));
    });
}

/// Builds and publishes the index, then applies changes until the watcher
/// ends; `updated` runs after every publish.
fn run(
    provider: &FileProvider,
    roots: &[PathBuf],
    excludes: &[String],
    max_entries: usize,
    updated: impl Fn(),
) {
    // Watch first, so a change made while the index builds is not lost;
    // applying a change the build already saw is harmless.
    let (sender, receiver) = mpsc::channel();
    let _watcher = watch(roots, sender);
    let hidden = || -> HiddenFn { Arc::new(platform::files::is_hidden) };
    provider.publish(build_index(
        roots,
        excludes,
        max_entries,
        MAX_DEPTH,
        hidden(),
    ));
    updated();
    while let Some(batch) = next_batch(&receiver) {
        let rebuild = || build_index(roots, excludes, max_entries, MAX_DEPTH, hidden());
        if handle(provider, batch, rebuild) {
            updated();
        }
    }
}

/// Applies one batch: a rebuild when the watcher lost events, else the
/// changes. `true` when the index changed, so the UI should hear of it.
fn handle(provider: &FileProvider, batch: Batch, rebuild: impl FnOnce() -> FileIndex) -> bool {
    if batch.rescan {
        // The disk is read before the lock is taken.
        provider.publish(rebuild());
        return true;
    }
    provider.apply(batch.changes)
}

/// The UI re-runs the current query when it hears this.
fn announce(app: &AppHandle) {
    if let Err(e) = app.emit("quickbar://index-updated", ()) {
        log::warn!("announce the file index: {e}");
    }
}

/// Watches every root that can be watched; the others are logged and skipped.
/// `None` when no watcher could be made: the index then stays as built.
fn watch(
    roots: &[std::path::PathBuf],
    sender: Sender<notify::Result<Event>>,
) -> Option<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(sender)
        .map_err(|e| log::warn!("file watcher unavailable: {e}"))
        .ok()?;
    for root in roots {
        if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
            log::warn!("not watching {}: {e}", root.display());
        }
    }
    Some(watcher)
}

/// What the watcher reported in one batch window.
#[derive(Debug, PartialEq, Eq)]
struct Batch {
    changes: Vec<FsChange>,
    /// The watcher lost events (a full queue), so the changes cannot be
    /// trusted and the index is rebuilt.
    rescan: bool,
}

/// Waits for a change, then collects what follows within `BATCH_WINDOW`,
/// counted from the first one. `None` when the watcher is gone.
fn next_batch(receiver: &Receiver<notify::Result<Event>>) -> Option<Batch> {
    let mut batch = Batch {
        changes: Vec::new(),
        rescan: false,
    };
    let mut take = |event: notify::Result<Event>| {
        batch.rescan |= event.as_ref().is_ok_and(Event::need_rescan);
        batch.changes.extend(changes_from(event));
    };
    take(receiver.recv().ok()?);
    let deadline = Instant::now() + BATCH_WINDOW;
    while let Ok(event) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        take(event);
    }
    Some(batch)
}

/// Translates one watcher event into core changes. Each translation is safe
/// to apply twice, because backends report one rename as several events.
fn changes_from(event: notify::Result<Event>) -> Vec<FsChange> {
    let event = match event {
        Ok(event) => event,
        Err(e) => {
            log::warn!("file watcher: {e}");
            return Vec::new();
        }
    };
    let paths = event.paths;
    match event.kind {
        EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
            paths.into_iter().map(FsChange::Created).collect()
        }
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
            paths.into_iter().map(FsChange::Removed).collect()
        }
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if paths.len() == 2 => {
            let mut paths = paths.into_iter();
            vec![FsChange::Renamed(
                paths.next().unwrap(),
                paths.next().unwrap(),
            )]
        }
        // A rename of unknown direction: gone if it no longer exists, and
        // added if it does, which `Modified` does.
        EventKind::Modify(ModifyKind::Name(_)) => paths
            .into_iter()
            .flat_map(|p| [FsChange::Removed(p.clone()), FsChange::Modified(p)])
            .collect(),
        EventKind::Modify(_) | EventKind::Any => {
            paths.into_iter().map(FsChange::Modified).collect()
        }
        EventKind::Access(_) | EventKind::Other => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, DataChange, RemoveKind};
    use quickbar_core::matcher::Query;
    use quickbar_core::provider::Provider;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn event(kind: EventKind, paths: &[&str]) -> notify::Result<Event> {
        let mut event = Event::new(kind);
        event.paths = paths.iter().map(PathBuf::from).collect();
        Ok(event)
    }

    fn p(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    #[test]
    fn creates_and_removes_map_to_the_same_changes() {
        let created = event(EventKind::Create(CreateKind::File), &["/a", "/b"]);
        assert_eq!(
            changes_from(created),
            [FsChange::Created(p("/a")), FsChange::Created(p("/b"))]
        );
        let removed = event(EventKind::Remove(RemoveKind::Folder), &["/a"]);
        assert_eq!(changes_from(removed), [FsChange::Removed(p("/a"))]);
    }

    #[test]
    fn a_rename_in_any_of_its_forms_ends_with_the_right_index() {
        let both = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &["/a", "/b"],
        );
        assert_eq!(changes_from(both), [FsChange::Renamed(p("/a"), p("/b"))]);
        let from = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::From)),
            &["/a"],
        );
        assert_eq!(changes_from(from), [FsChange::Removed(p("/a"))]);
        let to = event(EventKind::Modify(ModifyKind::Name(RenameMode::To)), &["/b"]);
        assert_eq!(changes_from(to), [FsChange::Created(p("/b"))]);
        let any = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
            &["/a"],
        );
        assert_eq!(
            changes_from(any),
            [FsChange::Removed(p("/a")), FsChange::Modified(p("/a"))]
        );
        let lone = event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &["/a"],
        );
        assert_eq!(
            changes_from(lone),
            [FsChange::Removed(p("/a")), FsChange::Modified(p("/a"))]
        );
    }

    #[test]
    fn data_changes_modify_and_reads_and_errors_change_nothing() {
        let data = event(
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            &["/a"],
        );
        assert_eq!(changes_from(data), [FsChange::Modified(p("/a"))]);
        assert_eq!(
            changes_from(event(EventKind::Any, &["/a"])),
            [FsChange::Modified(p("/a"))]
        );
        assert!(changes_from(event(EventKind::Access(AccessKind::Any), &["/a"])).is_empty());
        assert!(changes_from(event(EventKind::Other, &["/a"])).is_empty());
        assert!(changes_from(Err(notify::Error::generic("boom"))).is_empty());
    }

    #[test]
    fn events_arriving_together_form_one_batch_and_a_closed_channel_ends_the_loop() {
        let (sender, receiver) = mpsc::channel();
        for path in ["/a", "/b", "/c"] {
            sender
                .send(event(EventKind::Create(CreateKind::File), &[path]))
                .unwrap();
        }
        let started = Instant::now();
        let batch = next_batch(&receiver).unwrap();
        assert_eq!(batch.changes.len(), 3);
        assert!(!batch.rescan);
        assert!(started.elapsed() >= BATCH_WINDOW);
        drop(sender);
        assert_eq!(next_batch(&receiver), None);
    }

    #[test]
    fn a_new_file_is_found_soon_after_it_appears_and_gone_after_it_is_deleted() {
        let root = std::env::temp_dir().join(format!("quickbar-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let provider = Arc::new(FileProvider::new(Box::new(now), None));
        let updates = Arc::new(AtomicUsize::new(0));
        let (seen, shared) = (updates.clone(), provider.clone());
        let roots = vec![root.clone()];
        thread::spawn(move || {
            run(&shared, &roots, &[], 100, || {
                seen.fetch_add(1, Ordering::SeqCst);
            })
        });
        let found = |name: &str| {
            let mut out = Vec::new();
            provider.search(&Query::new(name), &mut out);
            !out.is_empty()
        };
        let wait_for = |wanted: bool, name: &str| {
            let give_up = Instant::now() + Duration::from_secs(10);
            while found(name) != wanted && Instant::now() < give_up {
                thread::sleep(Duration::from_millis(50));
            }
            found(name) == wanted
        };
        // The first publish is announced once the index is built.
        let give_up = Instant::now() + Duration::from_secs(10);
        while updates.load(Ordering::SeqCst) == 0 && Instant::now() < give_up {
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(updates.load(Ordering::SeqCst), 1);
        let file = root.join("zebra-notes.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(wait_for(true, "zebra"));
        std::fs::remove_file(&file).unwrap();
        assert!(wait_for(false, "zebra"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_steady_stream_of_events_still_ends_the_window_on_time() {
        let (sender, receiver) = mpsc::channel();
        let feeder = thread::spawn(move || {
            for n in 0..40 {
                let _ = sender.send(event(
                    EventKind::Create(CreateKind::File),
                    &[&format!("/f{n}")],
                ));
                thread::sleep(Duration::from_millis(50));
            }
        });
        let started = Instant::now();
        let batch = next_batch(&receiver).unwrap();
        assert!(started.elapsed() < Duration::from_millis(1500));
        assert!(batch.changes.len() >= 5 && batch.changes.len() < 40);
        feeder.join().unwrap();
    }

    #[test]
    fn a_lost_events_notice_asks_for_a_rebuild() {
        let (sender, receiver) = mpsc::channel();
        let notice = Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
        sender.send(Ok(notice)).unwrap();
        let batch = next_batch(&receiver).unwrap();
        assert!(batch.rescan && batch.changes.is_empty());
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("quickbar-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn index_of(root: &Path) -> FileIndex {
        build_index(
            &[root.to_path_buf()],
            &[],
            100,
            MAX_DEPTH,
            Arc::new(|_| false),
        )
    }

    fn found(provider: &FileProvider, name: &str) -> bool {
        let mut out = Vec::new();
        provider.search(&Query::new(name), &mut out);
        !out.is_empty()
    }

    #[test]
    fn a_rescan_rebuilds_the_index_and_a_batch_that_changes_nothing_is_not_announced() {
        let root = temp_root("handle");
        let provider = FileProvider::new(Box::new(now), None);
        provider.publish(index_of(&root));
        std::fs::write(root.join("lost.txt"), "x").unwrap();
        assert!(!found(&provider, "lost"));
        let rescan = Batch {
            changes: Vec::new(),
            rescan: true,
        };
        assert!(handle(&provider, rescan, || index_of(&root)));
        assert!(found(&provider, "lost"));

        let ignored = Batch {
            changes: vec![FsChange::Removed(root.join("never-there"))],
            rescan: false,
        };
        assert!(!handle(&provider, ignored, || unreachable!(
            "no rebuild without a rescan"
        )));
        std::fs::write(root.join("seen.txt"), "x").unwrap();
        let created = Batch {
            changes: vec![FsChange::Created(root.join("seen.txt"))],
            rescan: false,
        };
        assert!(handle(&provider, created, || unreachable!(
            "no rebuild without a rescan"
        )));
        assert!(found(&provider, "seen"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_clock_is_after_2020() {
        assert!(now() > 1_577_836_800);
    }
}
