---
id: QB-20
title: Window rows show the program's icon
status: Done
effort: SMALL
epic: EPIC-2
depends_on: [QB-19]
shared_files: [crates/quickbar-core/src/icons.rs, crates/quickbar-core/src/windows.rs, src-tauri/src/platform/icons.rs, src-tauri/src/platform/windows.rs, src-tauri/src/providers.rs, ui/src/ipc.ts, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: small, review: standard}
---

# QB-20 Window rows show the program's icon

Design: `docs/design/EPIC-2-quickbar-v2.md` (Decision 12, Shell `platform/icons.rs`). Builds on QB-19 (window results) and QB-15 (the icon store, cache folder and icon thread).

## Summary

A window row shows the icon of the program that owns the window (Chrome's icon on a Chrome window, Excel's on an Excel window), the same way app rows show their icons. Icons come from the existing background icon thread and cache, so typing and showing the bar stay as fast as before; a window whose program has no readable icon keeps the `T` glyph.

## User Story

As a user switching windows from the bar, I recognise each window by its program's icon, as in Alt+Tab.

## Scope

**In:**
- Core `windows`: the provider fills `ResultItem.icon` from the shared `IconStore`, keyed by the window's exe path (one place builds the item); `icon_sources()` returns the distinct non-empty exe paths of the published windows. A window with an empty exe path, or whose icon is not stored, has `icon: None`.
- Core `icons`: no change to the store or `IconWork` behaviour; if a helper is needed to merge the app and window source lists without duplicates, it lives here with tests.
- Shell: the icon thread asks for the union of the apps provider's and the windows provider's sources on each pass; the windows snapshot thread wakes the icon thread after a publish that brought a program not seen before in this process (not after every show). Same COM thread, same cache folder (`%LOCALAPPDATA%\dev.quickbar.app\icons\`), same logging rules (one line per failing source per process).
- Demo backend: the sample Excel and Chrome windows carry the same sample icons as the apps; one sample window has none (glyph).
- Docs: `docs/manual-test.md` rows in a section "QB-20 Window icons", CHANGELOG line.

**Out:** live window thumbnails, per-window icons that differ from the program icon (`WM_GETICON`), icons for files and folders.

## Acceptance Criteria

1. Provider test: with an icon stored for `C:\Apps\excel.exe`, a window of that exe carries `icon: Some("data:image/png;base64,...")`; a window of another exe carries `None`; `icon_sources()` lists each exe path once and skips empty paths.
2. Icon thread test (core, with a counting fake extractor through `IconWork`): sources from apps and windows together are each asked at most once per pass, and an exe path already done is not asked again after the next window publish.
3. No icon work on the keystroke or show path: `search` and a `publish` never call the extractor (test with a fake that fails the test if called); the snapshot thread only signals the icon thread.
4. Windows CI test (`cfg(windows)`): the icon of `%SystemRoot%\System32\notepad.exe` read by exe path is a PNG of at least 32x32 with visible pixels (reuse QB-15's helper; the test proves the exe path form works as a source). Windows-target clippy clean.
5. Vitest and Playwright (demo backend): a window row with an icon shows the image, a window row without one shows the `T` glyph, and an image error brings the glyph back; axe clean.
6. Manual-test rows: Chrome, Excel and Explorer windows show their program icons; a Store app window (Calculator) shows an icon or the glyph, never a broken image; the icons are there at once after quitting and starting quickbar again.
7. Gates and the test quality gate green (diff coverage at least 95%, baseline kept).

## UI Notes

No UI code change is expected: rows already render `icon` when present. The UI test checks the window rows look like the app rows.

## Hand-over

On Windows, after installing the build of this head: the manual-test rows of this story.

## Delivery log

- 2026-12-16 impl-QB-20: implemented on `story/QB-20-window-icons`; Windows CI green on 8e8d707 (run 49760695513: Gates Linux, Build Windows; the notepad exe-path icon test passed). Pull request opened against `epic/EPIC-2-quickbar-v2`; In Review under the standing approval from Aleonor1.
* 2026-12-16 coordinator: QA PASS, UI PASS, review PASS at 499bbf9 (Windows CI run 49760695513 green on 8e8d707); merged into epic/EPIC-2-quickbar-v2 as 283df7f (local PR #23). Two review Minors go to the epic polish story. Manual rows "QB-20 Window icons" stay open for the Windows hand-over.
