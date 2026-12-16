---
id: QB-19
title: Switch to an open window by name
status: Done
effort: HIGH
epic: EPIC-2
depends_on: []
shared_files: [crates/quickbar-core/src/lib.rs, crates/quickbar-core/src/item.rs, crates/quickbar-core/src/provider.rs, crates/quickbar-core/src/engine.rs, crates/quickbar-core/src/os.rs, src-tauri/src/providers.rs, src-tauri/src/executor.rs, src-tauri/src/window.rs, src-tauri/src/platform/mod.rs, src-tauri/Cargo.toml, ui/src/app.ts, ui/src/ipc.ts, README.md, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: large, qa: standard, ui: small, review: large}
---

# QB-19 Switch to an open window by name

Design: `docs/design/EPIC-2-quickbar-v2.md` (J10, Decisions 6 to 11, Core API `windows`, Shell `platform/windows.rs`). The human chose "Comutare intre ferestre": type the name of an open window (for example chrome, excel) and Enter brings it to the front, like Alt+Tab with search.

## Summary

Open windows become results. Typing part of a window's title or of its program's name lists the matching windows, ranked first within their match tier, so `excel` puts the open Excel window above the Excel app. Enter brings the window to the front and restores it when minimized; the bar hides. The window list is read in the background each time the bar opens, so showing and typing stay instant.

## User Story

As a user with many windows open, I type a few letters of the one I want and press Enter, instead of hunting for it with Alt+Tab or the taskbar.

## Scope

**In:**
- Core `item`: `Kind::Window` (serialized `"window"`), `Action::SwitchWindow { handle: u64 }` (serialized `{"type": "switchWindow", "handle": n}`).
- Core `os`: `command_for` returns `None` for `SwitchWindow` (listed with the other actions that have no command line).
- Core `provider`: `Candidate.boost: bool`, false in `Candidate::new`, documented as "ranked first within its match tier, after learned picks".
- Core `engine`: sort key `boost` (true first) after the tier and before the frecency weight; `PROVIDER_PRIORITY` gains `windows` after `apps`. This line is also edited by QB-21 (`everything` after `files`): whichever merges second keeps both entries.
- Core `windows` (new module): `WindowFacts { handle: u64, title, class_name, exe_path, pid: u32, visible, owned, tool_window, app_window, cloaked, task_list_deleted }`; `is_switchable(&WindowFacts, own_pid) -> bool` implementing the taskbar rule from the design: visible, and `app_window || (!owned && !tool_window)`, and not `task_list_deleted`, not cloaked, class not `Windows.UI.Core.CoreWindow`, pid not quickbar's, title not blank. `WindowsProvider`: `publish(Vec<WindowFacts>)` keeps the switchable ones in z-order; `search` scores the query against the title and against the exe file stem (`chrome` for `C:\...\chrome.exe`) and keeps the better match (higher tier, then score); candidate id `win:<handle as lowercase hex>`, title = window title, subtitle `Window · <exe file name>`, kind `Window`, action `SwitchWindow`, no alternate action, `boost: true`, `remember: false`, `order` higher for windows earlier in z-order. No `lookup` (windows are never recent items) and no `empty`.
- Shell `platform/windows.rs` (`cfg(windows)`, with a fallback elsewhere that returns an empty list and `Err("Not supported on this system")`):
  - `snapshot(own_pid) -> Vec<WindowFacts>`: `EnumWindows`; per window `IsWindowVisible`, `GetWindow(GW_OWNER)`, `GetWindowLongPtrW(GWL_EXSTYLE)` (`WS_EX_TOOLWINDOW`, `WS_EX_APPWINDOW`), `GetPropW(hwnd, "ITaskList_Deleted")`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `GetClassNameW`, `GetWindowTextW`, `GetWindowThreadProcessId`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` plus `QueryFullProcessImageNameW` (cached by pid within one snapshot; a process that cannot be opened gives an empty path, never a failure). For a window of `ApplicationFrameHost.exe`, the program is taken from its child window whose class starts with `Windows.UI.Core.` when there is one (as PowerToys does).
  - `switch_to(handle) -> Result<(), String>`: `IsWindow` false gives "That window is closed. Search again."; `IsIconic` gives `ShowWindow(SW_RESTORE)` first; then `SetForegroundWindow`; false gives "Windows did not let quickbar switch to that window." No `AttachThreadInput`, no simulated keys.
  - A snapshot thread started at registration: waits on a signal, takes a snapshot, publishes it into the provider, emits `quickbar://index-updated`. `window::show` sends the signal after showing (one line); the show path itself does no window enumeration.
- Shell `executor.rs`: `Action::SwitchWindow { handle }` calls `platform::windows::switch_to` before the UI hides the bar (the existing execute-then-hide order); `providers.rs` registers the provider and starts the thread; `src-tauri/Cargo.toml` adds the `windows-sys` features the calls need (for example `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Dwm`, `Win32_System_Threading`).
- UI: the `window` kind in the `Kind` union and the glyph `T` in `GLYPHS` (QB-20 adds icons).
- Demo backend: two sample windows ("Book1 - Excel" with subtitle `Window · EXCEL.EXE`, and a Chrome window) and a sample "Excel" app, ranked so `excel` lists the window first; a sample window that answers "That window is closed. Search again." for the unhappy path.
- Docs: README (Use: open windows are results), `docs/manual-test.md` section "QB-19 Window switching", CHANGELOG line.

**Out:** icons on window rows (QB-20), windows on other virtual desktops, closing or moving windows, a keyword that lists all windows, windows in the recent list, child windows and browser tabs.

## Acceptance Criteria

1. `is_switchable` truth table test: a plain visible unowned window is kept; invisible, owned without `app_window`, an unowned tool window without `app_window`, `task_list_deleted`, cloaked, class `Windows.UI.Core.CoreWindow`, quickbar's own pid, and a blank title are each dropped; an owned window with `app_window` and a tool window with `app_window` are kept.
2. Provider tests: `excel` matches a window titled "Book1 - Excel" with exe `EXCEL.EXE` at the exe stem's tier (Exact); `book` matches by title; a query matching neither gives nothing; two matching windows come out in z-order; the candidate has the id, title, subtitle, kind, action, `boost: true`, `remember: false` from the scope; a new `publish` replaces the old list (a closed window disappears).
3. Engine tests: with an app "Excel" that has frecency weight and a boosted window of the same tier, the window ranks first; with learned picks for the app on that query, the app ranks first; a boosted candidate of a lower tier stays below a higher-tier result; the empty query never lists a window; serialization of `Kind::Window` and `Action::SwitchWindow` matches the scope's JSON.
4. Executing a window result returns `Run { SwitchWindow { handle }, hide: true }` and records no usage.
5. Windows CI tests (`cfg(windows)`, run in the Windows job): a test creates a visible top-level window with a unique title, and `snapshot` lists it with its title, the test exe path and `is_switchable` true; a tool window and an owned window the test creates are present in the raw facts but not switchable; `switch_to` on the handle after `DestroyWindow` returns the closed message. `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings` is clean.
6. No enumeration on the keystroke or show path: a test (or a reviewer-checked code path with a log assertion) shows `search` reads only the published list, and `window::show` only sends the signal.
7. Vitest: a `window` row shows the `T` glyph, title and subtitle; Enter calls `execute` and then `hide`; an `error` result shows its message and keeps the bar.
8. Playwright (demo backend): J10 as far as a browser shows it: type `excel`, the window row is first and the app row below it, Enter records `execute` with the window id and `hide`; the closed sample window shows "That window is closed. Search again." in the footer; axe clean.
9. Manual-test rows (Windows): switch to a normal, a minimized, and a maximized window; to a Store app window (Settings or Calculator) by its title; to an Explorer folder window by its folder name; a window on another virtual desktop is not listed; a window closed after opening the bar gives the closed message; an elevated window (for example an admin PowerShell) either comes to the front or shows the refusal message, never a crash; quickbar's own window is never listed.
10. Gates and the test quality gate green (diff coverage at least 95%, baseline kept).

## UI Notes

Window rows use the existing row component. The subtitle format is `Window · <exe file name>` exactly, so the user can tell a window from the app that would start a new copy.

## Hand-over

On Windows, after installing the build of this head: the manual-test rows of this story.

## Delivery log

- 2026-12-16 impl-QB-19: In Progress on branch `story/QB-19-window-switcher` from `epic/EPIC-2-quickbar-v2` at 1eb2a8c (standing approval of Aleonor1 for this build).
- 2026-12-16 impl-QB-19: pull request #21 opened against epic/EPIC-2-quickbar-v2 (code head 737c5bc; CI run 49752366316 green on Linux and Windows, the four Win32 window tests passed), status In Progress to In Review. Routine write under the standing approval from Aleonor1 for QB-19.
- 2026-12-16 impl-QB-19: review round 2 on pull request #21: epic 197b890 (QB-18) merged in, empty-bar assertions updated, a window that stays minimized after the restore now gives the refusal message (review thread 1, plus thread 2's SAFETY comment; both resolved), manual rows 5 and 9 extended, the UI session's spec committed. Code head 31a7a7e; CI run 49757401220 green on Linux and Windows, the five Win32 window tests passed. Status stays In Review.
* 2026-12-16 coordinator: QA PASS, UI PASS, review PASS at 1fcd57d (round 2; Windows CI run 49757401220 green on 31a7a7e); merged into epic/EPIC-2-quickbar-v2 as ac72715 (local PR #21). Review r2 Minor (e2e header wording) goes to the epic polish story. Manual rows "QB-19 Window switching" stay open for the Windows hand-over.
