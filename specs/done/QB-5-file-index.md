---
id: QB-5
title: File index
status: Done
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
- 2026-12-13 qa-QB-5: REVISE on a8cad1d. Core criteria 1 to 9 pass (12 of 14 mutants red, unreadable-folder test run as non-root); Windows-only behaviour NOT VERIFIABLE here (manual-test rows 1 to 10). Major: F1 folder removal is quadratic and blocks search under the write lock (2.96 s for 100 folders at 102k entries); F2 the 100-candidate cap drops learned items. Minors F3 to F6.
- 2026-12-13 review-QB-5: REVISE on a8cad1d. Criteria 1 to 9 hold on behaviour (13 of 13 mutants red, unreadable-folder test run as uid 65534). Major: R1 folder removal O(n) per folder under the write lock (50 folders on 203k entries freeze search 5.9 s); R2 the 100-candidate cap drops used files before frecency; R3 notify Rescan events ignored, index goes stale. Minor R4 to R7. Windows-only behaviour NOT VERIFIABLE here.
- 2026-12-13 impl-QB-5: round 1 answered in one push: ordered index with range removal, 1000-candidate top-k selection, rescan rebuild, announce only on change, disk reads outside the write lock, path stored once, steady-stream batch test; known limits in the design doc (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-5: PASS on ec08965. F1 folder removal fixed (search during 100 removals at 102k entries 12.9 ms, was 2.96 s), F2 cap accepted at 1000 as a v1 limit, F3 to F6 fixed or documented; 10 of 10 new mutants red; Windows-only behaviour NOT VERIFIABLE here (manual-test rows 1 to 10).
- 2026-12-13 review-QB-5: PASS on ec08965 (round 1 REVISE on a8cad1d, R1 to R3 Major fixed, verified by probes and 10 of 10 mutants red). Minor R8: a folder removed and re-created in one batch loses its contents from the index. Windows-only behaviour NOT VERIFIABLE here (manual-test QB-5 rows 1 to 10).
- 2026-12-13 impl-QB-5: R8 fixed: a batch's later changes are prepared knowing the folders its earlier steps remove, so a folder removed and created again is scanned again (test written first, red, then green; standing approval from Aleonor1 covers this routine write).
- 2026-12-13 impl-QB-5: synced with the epic at e894f9d (QB-1 to QB-4, QB-6, QB-7); gates re-run on the merged head (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-5: PASS on d8cc2fa. Delta since ec08965 is the R8 fix only (mutant red, 37 core and 9 shell files tests green); Windows-only behaviour NOT VERIFIABLE here (manual-test rows 1 to 10).
- 2026-12-13 review-QB-5: PASS on d8cc2fa (R8 batch fix proven by repro and mutants, epic e894f9d merge clean, Windows clippy and hygiene green); Minor R9 optional test gap (a path below a folder removed earlier in the batch); Windows-only behaviour NOT VERIFIABLE here.
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as e29f428 (PR #7, qa and review PASS on d8cc2fa; coverage gate re-run PASS, diff lines 752/752). Done.
