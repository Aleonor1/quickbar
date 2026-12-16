---
id: QB-24
title: Close the epic review's Minor findings of EPIC-2
status: Done
type: bug
severity: P3
effort: SMALL
epic: EPIC-2
depends_on: [QB-23]
shared_files: [ARCHITECTURE.md, src-tauri/src/providers.rs, ui/src/ipc.ts, src-tauri/src/files_watch.rs, src-tauri/src/platform/apps.rs, src-tauri/src/platform/clipboard.rs, src-tauri/src/platform/everything.rs, src-tauri/src/platform/icons.rs, src-tauri/src/platform/windows.rs, src-tauri/src/platform/update.rs, crates/quickbar-core/src/engine.rs, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, review: standard}
---

# QB-24 Close the epic review's Minor findings of EPIC-2

Design: `docs/design/EPIC-2-quickbar-v2.md`. The epic review of EPIC-2 (local PR #26, review at 6eb1a50, `.claude/skills-pack/.run-notes/EPIC-2/review/review-6eb1a50.md`) left three Minor findings, F2 to F4. No behaviour changes: two sentences of documentation, one shared helper, and one test.

## Summary

The map in `ARCHITECTURE.md` says three things the code no longer does; six places in the shell copy the same event name and three copy the same clock function; and the test that registers the providers "as the shell registers them" leaves out the two providers EPIC-2 added.

## Scope

**In:**
1. F2, `ARCHITECTURE.md`:
   - line 91: the updater client is https only and pins the API answer to `api.github.com`; the installer download may follow redirects to any https host, and the SHA-256 digest from the API answer guards it (see `crates/quickbar-core/src/update.rs` near line 222).
   - line 112: an empty query lists the clipboard copies, then the recent items.
   - line 146: the log never carries clipboard text; it may carry file paths (the icon source of an app or a window's program, the update folder and the download URL). Say what the code logs, no more.
2. F3, the shell's `quickbar://index-updated` event: one place names it (a `const` or a small `notify_index_updated(app)` helper that also logs the warning), and the six emitters (`files_watch.rs`, `platform/apps.rs`, `platform/clipboard.rs`, `platform/everything.rs`, `platform/icons.rs`, `platform/windows.rs`) use it; the comment in `platform/icons.rs` line 97 names the helper. `platform/clipboard.rs` `unix_now` and `platform/update.rs` `unix_now` reuse `files_watch::now` (or one shared function). A test pins the event name the UI listens for (`ui/src/ipc.ts`) to the shell's one name, so a rename on one side fails a test.
3. F4, `crates/quickbar-core/src/engine.rs` test `the_providers_the_shell_registers_list_the_copies_first_on_the_empty_bar`: register the windows provider (with one published switchable window) and the Everything provider (with one path seen in a run) in the order `src-tauri/src/providers.rs` registers them (the clipboard provider is added from `platform/clipboard.rs`); assert the empty bar lists the copies first, no window row, and the Everything file under the recent items after it was run.

**Out:** anything not listed; release.yml (review note N1 is a hand-over step, not a code change); coverage of test-only closures (note N2).

## Acceptance Criteria

1. `ARCHITECTURE.md` lines 91, 112 and 146 match the code as item 1 says; nothing else in the file changes.
2. `git grep -n '"quickbar://index-updated"' src-tauri/src` finds the name once; every emitter goes through the shared const or helper; one copy of the clock function is left in the shell.
3. A test fails when the UI's event name and the shell's differ (show it red once with a throwaway rename, then revert; note it in the PR).
4. The engine test registers every provider the shell registers, in the shell's order (`src-tauri/src/providers.rs` and `platform/clipboard.rs`), and asserts item 3's three facts; show it red once by giving the windows provider an `empty` row in a throwaway change, then revert.
5. Windows CI green (the shell's platform tests still pass); clippy clean on Linux and the Windows target.
6. Gates and the test quality gate green (diff coverage at least 95%, baseline kept). One CHANGELOG.md line in the `## [0.3.0]` section, not under `[Unreleased]`: 0.3.0 is not published yet and this story ships in it (coordinator decision).

## UI Notes

None: no visible change.

## Hand-over

None.

## Delivery log

* 2026-12-16 coordinator: story written from the EPIC-2 epic review (F2 to F4, Minor), under the human's EPIC-2 approval "Aprob și construiește"; each item fixes a Minor finding and adds no behaviour.
* 2026-12-16 impl-QB-24: implemented on story/QB-24-epic-review-minors, gates green (diff coverage 100%), local PR #27 open against epic/EPIC-2-quickbar-v2, In Review.
* 2026-12-16 coordinator: merged into epic/EPIC-2-quickbar-v2 as 71a9aed after qa PASS and review PASS at 7a0c5f1 (threads 1 and 2 resolved) and Windows CI run 49790171812 green on ee404ee (shell 33 passed 1 ignored, core 350; 7a0c5f1 changes only doc text).
