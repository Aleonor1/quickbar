---
id: QB-5
title: File index
status: In Review
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/providers.rs, src-tauri/src/lib.rs, src-tauri/Cargo.toml, crates/quickbar-core/src/lib.rs, crates/quickbar-core/Cargo.toml, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-5 File index

Design: `docs/design/EPIC-1-quickbar-v1.md` (J2, Settings `fileRoots`, `fileExcludes`, `fileMaxEntries`).

## Summary

Files and folders under Desktop, Documents, and Downloads (or the configured roots) are indexed in memory at startup and kept current by a file watcher, so they are searchable by name instantly.

## User Story

As a user, I type part of a file's name, with or without diacritics, and open it, or reveal it in Explorer.

## Scope

**In:**
- Core module `files`: `FileEntry { path, name, is_dir, modified }`; `build_index(roots, excludes, max_entries, max_depth = 12) -> FileIndex` (skips hidden entries (dot names, and the Windows hidden attribute through a predicate the shell passes in), excluded names at any depth, symlink loops; stops at `max_entries`); `FileIndex::apply(FsChange)` with `FsChange::{Created(path), Removed(path), Renamed(from, to), Modified(path)}` (a removed folder removes its descendants; entries outside the roots or under an exclude are ignored); `FileProvider` with `RwLock<FileIndex>` holding precomputed `Target`s of the file name.
- Search: matches the file name only; ranks by tier, then frecency, then a recency bonus (modified in the last 7 days), then shorter path. Folders rank like files of the same tier. Ids `file:<full path>`.
- Candidate: title = file name, subtitle = the parent folder with the user's home shortened to `~`, kind `File` or `Folder`; action `Open { target: path }`; alternate `Reveal { path }`.
- Shell: background thread builds the index after startup (roots from settings, default Desktop, Documents, Downloads via `dirs`), publishes it, then watches the roots recursively with the `notify` crate and applies changes in batches (at most every 500 ms), emitting `quickbar://index-updated` after each batch.
- One line in `providers.rs`, one in `lib.rs` setup.

**Out:** file contents, whole-disk search, Everything integration, network drives.

## Acceptance Criteria

1. Over a temporary tree: `Docs/Raport Școală.docx`, `Docs/.secret.txt`, `node_modules/x.js`, `deep/1/2/.../13/far.txt` (13 levels) -> the index contains "Raport Școală.docx" and its folders, not the hidden file, not anything under `node_modules`, not `far.txt`.
2. `max_entries = 3` stops after 3 entries without error.
3. Query "raport scoala" finds "Raport Școală.docx" (diacritics folded, word prefix); subtitle shows the parent folder.
4. `apply`: Created adds, Removed deletes (a removed folder removes all descendants), Renamed moves the entry and updates its name, a change under an excluded or hidden path is ignored, a change outside the roots is ignored.
5. Of two files with the same tier and no usage, the one modified in the last 7 days ranks first; with equal dates the shorter path ranks first.
6. Executing a file returns `Open { target: <path> }`; the alternate returns `Reveal { path }`, which `os::command_for` maps to `explorer.exe /select,<path>`.
7. Index build and `apply` never panic on unreadable folders (permission denied is skipped), proven with a folder made unreadable in the test (POSIX only) and by the error path being a skip.
8. `docs/manual-test.md` gains: a new file on the Desktop is findable within 2 seconds; a deleted one disappears.
9. Gates and test quality gate green; Windows target clippy clean.

## Delivery log

- 2026-12-13 impl-QB-5: In Progress on branch `story/QB-5-file-index` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-5: In Review, local pull request opened against `epic/EPIC-1-quickbar-v1`, gates green on fd8d703 (standing approval from Aleonor1 covers this routine write).
