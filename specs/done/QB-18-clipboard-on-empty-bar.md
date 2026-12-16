---
id: QB-18
title: The last copies under the bar
status: Done
effort: MEDIUM
epic: EPIC-2
depends_on: []
shared_files: [crates/quickbar-core/src/provider.rs, crates/quickbar-core/src/engine.rs, crates/quickbar-core/src/settings.rs, crates/quickbar-core/src/clipboard.rs, src-tauri/src/platform/clipboard.rs, ui/src/app.ts, ui/src/ipc.ts, ui/src/style.css, README.md, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: large, qa: standard, ui: small, review: large}
---

# QB-18 The last copies under the bar

Design: `docs/design/EPIC-2-quickbar-v2.md` (J9, Decisions 2 to 5, Data model, UI). Requested by the human: "as vrea un feature, sa vad istoric clipboard, ultimele 10 copieri, sub bara practic. si daca dau click pe unul sa redevina pe clipboard".

Decision 2 was answered at the EPIC-2 checkpoint (2026-12-16): the human chose "Clipboard sus, recente jos (Recommended)", the answer this spec is written for.

## Summary

When the bar opens with an empty query, the newest copied texts (10 by default) are listed right under the search box in a "Clipboard" group, above the recent items, which move into a "Recent" group. Clicking one, or Enter on it, puts the text back on the clipboard and hides the bar, ready for Ctrl+V. Nothing about the history's privacy changes: it stays in memory only.

## User Story

As a user, I open quickbar and see what I copied last without typing anything, and one click gets a text back on the clipboard.

## Scope

**In:**
- Core `provider`: `Provider::empty(&self, out: &mut Vec<Candidate>)` with a default that adds nothing; documented as "candidates this provider lists on the empty bar, before the recent items".
- Core `engine`: for an empty query, the result is every provider's `empty` candidates in registration order, then the recent items as today (`recent()`), skipping any id already listed. `execute` works on these like on any result. The recent part keeps its `maxResults` limit; the `empty` part is limited by its provider.
- Core `clipboard`: `ClipboardProvider` implements `empty` with the newest `n` items, where `n` is given at construction from the new setting; the candidates are exactly those `search("clip")` gives for the same items (same ids, titles, subtitles, `CopyText` action, `remember: false`).
- Core `settings`: `clipboardOnEmptyBar` (number, default 10; 0 lists none). Read at start (like `clipboardHistorySize`).
- Shell `platform/clipboard.rs`: passes `clipboard_on_empty_bar` when it creates the provider. No other shell change: a new copy already emits `quickbar://index-updated`, so an open empty bar refreshes.
- UI `app.ts`: when the shown query is empty, the leading rows of kind `clipboard` form a group titled "Clipboard" and the remaining rows a group titled "Recent". Group headers are shown only when both groups have rows. Headers are 24 px, not options, never selected; Up and Down move over options only (wrapping as today); hover and click work on options as today. The list keeps its maximum height of 8 rows (384 px) and scrolls, keeping the selected option in view; the window height counts the headers. Typed queries render exactly as today (no headers).
- UI ARIA: options inside `role="group"` elements with an accessible name ("Clipboard", "Recent"); `aria-activedescendant` points at the selected option.
- Demo backend (`ipc.ts`): the empty query returns the sample clips newest first (at most 10), then the recent entries, as the core does; executing a clip behaves as today (copy and hide).
- Docs: README (Use section: the empty bar lists your last copies; `clipboardOnEmptyBar` in the settings table, with the screen-sharing note), `docs/manual-test.md` section "QB-18 Clipboard under the bar", CHANGELOG line.

**Out:** pinning clips, images or files, a separate clipboard window, a different click behaviour than Enter, persistence (the history stays in memory only), changes to the `clip` keyword.

## Acceptance Criteria

1. Engine test: with a provider whose `empty` gives two candidates and a usage store with three recent ids, the empty query returns the two `empty` candidates first, in provider registration order, then the three recent items; a recent id equal to an `empty` id appears once (in the first group); a typed query is unaffected (existing engine tests pass unchanged).
2. Clipboard test: with 12 items pushed and `n = 10`, `empty` gives the newest 10, newest first, each equal to the candidate `search("clip")` gives for that item; `n = 0` gives none; with 3 items and `n = 10` it gives 3; after `clear()` it gives none.
3. Executing an empty-bar clip returns `Run { CopyText { text }, hide: true }` with the full original text and records no usage.
4. Settings test: `clipboardOnEmptyBar` defaults to 10, reads 0 and 25, and an invalid value (a string) falls back to the defaults with the warning, as other keys do.
5. Privacy: no new log line or file carries clip text; the provider's `Debug` still prints no text (existing test extended to the `empty` path).
6. Speed: the empty query with 50 items of 100 KB and 8 recent items stays under 1 ms in a release-mode probe (record the number in the pull request).
7. Vitest: on an empty query with clips and recent items, headers "Clipboard" and "Recent" render in that order; with only recent items (or only clips) no header renders; Down from the last clip selects the first recent item; Up from the first option wraps to the last; Enter and click on a clip call `execute` with its id and then `hide`; the requested height counts the 24 px headers and never exceeds the 8-row list height; a typed query shows no headers.
8. Playwright (demo backend, 720x480): J9 as far as a browser shows it: open, see the Clipboard group first with the newest sample clip first, click it, `execute` and `hide` recorded; Arrow Down reaches the Recent group; axe reports no serious or critical violation on the grouped list in light and dark.
9. Windows target clippy clean; manual-test rows: copy three texts and open the bar (they show under the box, newest first, at most 10); click one and paste with Ctrl+V; `clipboardOnEmptyBar: 0` plus restart hides the group; a password copied from a password manager never shows; with nothing copied since start, only Recent items show with no header.
10. Gates and the test quality gate green (diff coverage at least 95%, baseline kept).

## UI Notes

Group headers use the footer's small muted text style, left aligned with the row text, 24 px high. Clipboard rows are the existing row component (glyph `C`, first line of the text, "<n> characters · copied <time>"). Nothing else on the panel changes.

## Hand-over

On Windows, after installing the build of this head: the manual-test rows of this story.

## Delivery log

* 2026-12-16 impl-QB-18: pull request #20 opened against epic/EPIC-2-quickbar-v2 (code head cffb91f; gates, test quality gate and the release probe in `.run-notes/QB-18/gates-cffb91f.md`). Status moved to In Review (To Do through In Progress in one step; standing approval from Aleonor1 covers the routine write).
* 2026-12-16 coordinator: QA PASS, UI PASS, review PASS at 9e88a95; merged into epic/EPIC-2-quickbar-v2 as 3bfe3f3 (local PR #20). Minors (scroll keeps the Clipboard header hidden, README timing claim, id comment, empty-hint e2e, footer at 150% webview zoom) go to the epic polish story.
