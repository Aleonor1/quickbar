---
id: QB-11
title: The empty bar re-runs every provider per recent item on the main thread
status: Done
type: bug
severity: P1
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1, QB-2, QB-5, QB-6]
shared_files: [crates/quickbar-core/src/provider.rs, crates/quickbar-core/src/engine.rs, src-tauri/src/commands.rs, ui/src/app.ts]
track: full
models: {implementer: large, qa: large, ui: none, review: large}
---

# QB-11 The empty bar re-runs every provider per recent item on the main thread

Design: `docs/design/EPIC-1-quickbar-v1.md` (Non-functional: Speed; J7; Core API). Found by the epic review (review-EPIC-1, findings F2 and F5, head cbd267f; `.claude/skills-pack/.run-notes/EPIC-1/review-cbd267f.md`).

## Summary

Observed: the empty query (every show, every Esc that clears the text, every `index-updated` event while the input is empty, including each clipboard copy and each file-watcher batch while the bar is hidden) costs 14 ms with 10,000 files and 8 recent items, 62 ms with 40 used ids that no provider returns any more, and 141 ms and 800 ms with 100,000 files, all on Tauri's main thread, so an Alt+Space pressed meanwhile waits. Typing costs 9 to 26 ms per keystroke at 100,000 files on the same thread. Expected (Non-functional): hotkey to visible under 50 ms with no work on show; keystroke to results under 16 ms for 10,000 candidates; a slow search never blocks the window.

## Reproduction

1. The epic reviewer's probe `.claude/skills-pack/.run-notes/EPIC-1/probes/review-cross-provider/`, `cargo run --release -- time <dir> <n>` (an engine with the file provider over `n` generated files, usage with 8 found ids and 40 ids of deleted files, timing `Engine::search("")` and single keystrokes).
2. Observed on cbd267f (4 cores, load about 5): the numbers in the Summary.
3. In the app: `search` is a synchronous Tauri command (`src-tauri/src/commands.rs:22-23`), so it runs on the main thread.

## Root cause

`Engine::recent` (`crates/quickbar-core/src/engine.rs:189-210`) finds each most-used id again by running `collect`, which calls every provider's `search`, with that id's best query, once per id, in weight order, until `max_results` are found. The file provider's `search` is a full pass over the index, so each id costs a full pass, and each id no provider returns any more (a deleted file, an uninstalled app, a file outside the provider's top `MAX_CANDIDATES` for its best query) costs one on every empty query, forever (`usage.json` is never pruned). The Tauri `search` command is synchronous, so all of it, and every keystroke's search, runs on the main thread that also shows the window. The UI (`ui/src/app.ts`, the `index-updated` listener) re-runs the search on every index update even while the bar is hidden. Every place: `recent` is the only place that resolves ids by searching; `search` is the only synchronous command doing provider work.

## Scope

**In:**
- Recent items resolved by id without running provider searches: for example a provider lookup by id (a `Provider` method with a default of none, implemented by every provider whose candidates are remembered: apps, files, system commands, quickbar commands, and any other with `remember: true`), cheap for the file index (by path, not a scan). An id no provider can resolve is skipped at no more than lookup cost; usage keeps it (a Store app may come back once `Get-StartApps` finishes).
- The `search` command runs off the main thread (`#[tauri::command(async)]` or equivalent); the UI already drops stale responses by sequence number (check that it still does).
- The UI does not re-run the search on `index-updated` while the bar is hidden; the next show runs it.
- Docs: the tested index size and the per-keystroke cost at the default `fileMaxEntries` in README (and the design's Non-functional if a number changes).

**Out:** the matcher, ranking order (QB-10), the default `fileMaxEntries`, clipboard history size.

## Acceptance Criteria

1. A regression test at the engine level with counting fake providers: an empty query with 8 resolvable recent ids and 40 ids no provider returns calls no provider's `search` at all (or a fixed small number independent of the id count), and returns the 8 items in the same order as before. It fails on the epic head.
2. The reviewer's probe in release: with 10,000 files, 8 recent items and 40 gone ids, the empty query takes under 2 ms; with 100,000 files under 5 ms. Recorded in the pull request with the machine load.
3. Every place: each provider whose candidates can be remembered resolves its own ids (a test per provider: an id it produced is found by id with the same title, subtitle, and action as from search; an unknown id is not found); `recent` keeps the current order and limit (existing J7 tests stay green).
4. `search` no longer runs on the main thread: the command is async (read in code; Windows-target clippy clean); `docs/manual-test.md` gains a row: with a large Documents folder, pressing Alt+Space repeatedly while copying text never lags.
5. A Vitest test: an `index-updated` event while the bar is hidden sends no `search`; the next `shown` sends one.
6. No behaviour outside the bug changes: the suite is green, no existing test edited except ones that asserted provider calls for the empty query, named in the pull request.
7. Gates and the test quality gate green; Windows target clippy clean.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-11: In Progress on branch `story/QB-11-empty-query-cost` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-11: In Review, local pull request #15 (`story/QB-11-empty-query-cost` into `epic/EPIC-1-quickbar-v1`), gates and test quality gate green on f5c8fe9 (standing approval from Aleonor1 covers this routine write).
- 2026-12-14 qa-QB-11: REVISE on 0b8aac9 (F1: the clear clipboard command and a typed address left the recent list), PASS on d55eedf (regression test red on the epic, 96 searches to 0; release probe 0.05 ms at 10k and 100k files; the empty query lists the same 6 items as the epic; latest-search rule 10/10).
- 2026-12-14 review-QB-11: REVISE on 0b8aac9 (F1 Major, F2 Minor positive control), PASS on d55eedf with no findings; N1 (typed address rebuilt from the folded query) recorded as a known limitation.
- 2026-12-14 coordinator: merged into epic/EPIC-1-quickbar-v1 as cc7b5c3 (PR #15, qa and review PASS on d55eedf; coverage gate re-run PASS, diff lines 315/315). Done.
