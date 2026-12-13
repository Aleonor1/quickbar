---
id: QB-6
title: Clipboard history
status: Done
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/providers.rs, src-tauri/src/lib.rs, src-tauri/src/executor.rs, src-tauri/Cargo.toml, crates/quickbar-core/src/lib.rs, ui/src/ipc.ts, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: small, review: large}
---

# QB-6 Clipboard history

Design: `docs/design/EPIC-1-quickbar-v1.md` (J6, Decisions 5 and 13, Privacy).

## Summary

quickbar remembers the last texts the user copied, in memory only, and lists them when the query starts with "clip". Enter puts the chosen text back on the clipboard.

## User Story

As a user, I can get back something I copied a while ago without a separate clipboard tool, and my passwords never end up in that list.

## Scope

**In:**
- Core module `clipboard`: `ClipboardHistory::new(capacity)`; `push(text, now) -> bool` (ignores empty or whitespace-only text and text over 100 KB; a text equal to one already stored moves to the top instead of duplicating; drops the oldest past capacity); `clear()`; `items()` newest first; `ClipboardProvider` holding the history behind a `Mutex`/`RwLock`.
- Activation: the provider answers only when the folded query is `clip`, `clipboard`, or starts with `clip ` (then the rest filters the items with the matcher on the text). Without a filter it returns every item, newest first (the engine caps the count).
- Candidate: id `clip:<stable hash of the text>`, title = the first line of the text trimmed to 80 characters (with "..." when cut), subtitle = "<n> characters · copied <relative time>" ("just now", "2 min ago", "1 h ago"), kind `Clipboard`, `Action::CopyText { text }`, `remember: false`. Also a "Clear clipboard history" candidate (`cmd:clear-clipboard`, `Action::Internal { ClearClipboardHistory }`) when the query matches "clear clipboard".
- `relative_time(then, now) -> String` in the core.
- Shell `platform/clipboard.rs`: a listener thread polling every 500 ms; on Windows it reads `GetClipboardSequenceNumber` and only on change opens the clipboard, skips content when the format `ExcludeClipboardContentFromMonitorProcessing` is present or `CanIncludeInClipboardHistory` holds a DWORD 0, then reads Unicode text and pushes it; on other systems it polls text through `arboard` and pushes changes. Size from `clipboardHistorySize`. A text that quickbar itself copied (`CopyText`) is not pushed again as new (it moves to the top, by the dedupe rule).
- `executor.rs`: `Internal { ClearClipboardHistory }` clears the history.
- Demo backend: sample clipboard items so the UI test can run J6.

**Out:** images, files, rich text, persistence, pinning, paste into the previous window.

## Acceptance Criteria

1. `push` ignores "", "   ", and a 100 KB + 1 text; a duplicate moves to the top; capacity 3 keeps the newest 3.
2. Query "clip" lists all items newest first; "clip inv" lists only items whose text matches "inv"; "clips" and "calendar" do not activate the provider.
3. Title is the first line trimmed to 80 characters with "..." when cut; subtitle shows the length and `relative_time` ("just now" under 60 s, "5 min ago", "2 h ago", "3 d ago").
4. Executing an item returns `CopyText` with the full original text; usage is not recorded.
5. "clear clipboard" lists "Clear clipboard history"; executing it empties the history.
6. Nothing from the history is ever written to a file or a log line (review checks every log call in the listener; a test asserts the provider's `Debug` output does not include item text).
7. The exclusion-format check is a pure function `should_skip(formats: &[ClipboardFormatInfo]) -> bool` in the core, tested for: exclude format present -> skip; `CanIncludeInClipboardHistory` = 0 -> skip; = 1 -> keep; neither -> keep. The Windows adapter only collects the format info and calls it.
8. UI (Playwright, demo backend): typing "clip" shows the sample items with the clipboard glyph and the length subtitle; Enter on one calls execute and hides.
9. Windows target clippy clean; `docs/manual-test.md` gains: copy three texts, see them under "clip"; copy a password from a password manager, it does not appear.
10. Gates and test quality gate green.

## UI Notes

Clipboard rows use the same row component; the title is monospace-free plain text, single line, ellipsis.

## Delivery log

- impl-QB-6: In Progress. Standing approval from Aleonor1 covers routine writes. Branch story/QB-6-clipboard-history built on story/QB-1-foundation (head 708ed3c).
- impl-QB-6: In Review with pull request #5 (head 315ef51 plus this status commit). Routine write under the standing approval from Aleonor1.
- 2026-12-13 qa-QB-6: REVISE at a363893, F1 Major (failed-execute log line carries a hash of the clip text), F2 and F3 Minor in the Windows reader; Windows listener NOT VERIFIABLE here.
- 2026-12-13 review-QB-6: review REVISE on a363893 (Major: filter matching over full 100 KB texts on the main thread, unkeyed FNV id of the text reaches the log on a failed copy; Minor: exclusion formats fail open if registration fails, demo lacks Clear clipboard history); 22 of 22 core mutants killed; Windows-only paths NOT VERIFIABLE here.
- 2026-12-13 ui-QB-6: UI test round 1 on a363893 · BLOCK (F1 log of text-derived clip id; M1-M3). Verdict recorded on PR 5.
- 2026-12-13 impl-QB-6: round 1 answered: keyed ids and a redacted execute log line, filters match a stored 1024-character prefix (no fuzzy tier), formats fail closed (unregistered, unreadable), demo "Clear clipboard history". Status stays In Review.
- 2026-12-13 impl-QB-6: merged epic 9f9bffd (QB-2) into the branch; only CHANGELOG.md conflicted, both sides kept. Affected gates re-run green.
- 2026-12-13 impl-QB-6: merged epic 4aa3786 (QB-4); conflicts in CHANGELOG, Cargo.toml, providers.rs, ipc.ts resolved keeping both sides; the demo now ends clip queries with the web search row like the core, and the clipboard tests expect it. Full gate chain green.
- 2026-12-13 qa-QB-6: PASS at e17240c (round 1 findings fixed and mutation-proven) and at 66e98ab after the QB-2 and QB-4 epic merges (privacy paths unchanged); Windows listener NOT VERIFIABLE here, covered by manual-test steps 1 to 8 and 4b.
- 2026-12-13 ui-QB-6: PASS at e17240c and at 66e98ab (browser scope: full Playwright 43 passed, C1 to C5, keyboard order, axe 0); Windows listener not verifiable here.
- 2026-12-13 review-QB-6: PASS at e17240c (findings 1 to 4 fixed, filtered keystroke 0.05 to 1.6 ms at the limits) and final PASS at 66e98ab (merge resolution checked, Windows clippy clean, core and Vitest 2 of 2).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 8de1b5b (PR #5, qa, review and ui PASS on 66e98ab; coverage gate re-run PASS, diff lines 513/513). Done.
