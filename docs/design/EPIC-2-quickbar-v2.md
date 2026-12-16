---
id: EPIC-2
title: quickbar 0.3, clipboard under the bar, window switching, whole-disk search, automatic updates
status: approved
prompt: "Mai putem imbunatati ceva la aceasta aplicatie?" (answers to the options offered: "Cautare pe tot discul", "Comutare intre ferestre", "Actualizare automata", and in the human's own words: "as vrea un feature, sa vad istoric clipboard, ultimele 10 copieri, sub bara practic. si daca dau click pe unul sa redevina pe clipboard")
---

# EPIC-2: quickbar 0.3

## Outcome

After this epic, the user opens the bar and sees the last 10 texts they copied right under the search box; a click (or Enter) puts one back on the clipboard. Typing the name of an open window ("chrome", "excel", a document title) lists that window first, and Enter brings it to the front, restored if minimized, like Alt+Tab with search. When Everything (voidtools) is running, files anywhere on the PC are found by name, not only in Desktop, Documents and Downloads; without it the own index keeps working as today. quickbar keeps itself current: it checks GitHub Releases for a newer version, downloads and verifies it in the background, installs it silently while the bar is hidden, and says so in a notification. This epic ships as v0.3.0, the first version that can update itself.

## Users and roles

One role, as in EPIC-1: the person logged in to Windows. quickbar runs as that user with no admin rights; it can switch only to windows that user can see, search only what that user's Everything instance indexes, and install updates only into the per-user install folder. No accounts, no server of our own.

## Journeys

EPIC-1 defined J1 to J8; these continue the numbering.

1. J9 Clipboard under the bar: copy three texts in other apps -> Alt+Space -> under the box a "Clipboard" group lists them newest first (at most 10), the "Recent" group below it -> click one (or arrow to it and press Enter) -> the bar hides and Ctrl+V in any app pastes that text. With nothing copied yet, only the recent items show, with no group header.
2. J10 Switch to a window: Excel and Chrome are open, Excel minimized -> Alt+Space -> type `excel` -> the Excel window ("Book1 - Excel", subtitle "Window · EXCEL.EXE") is first, the Excel app below it -> Enter -> Excel is restored and in front, the bar hides. Unhappy path: the window was closed after the bar opened -> Enter -> the footer says "That window is closed. Search again." and the bar stays.
3. J11 Whole-disk search: Everything is running -> type part of a file name stored outside Desktop, Documents and Downloads (for example `buget-2026` for `D:\Proiecte\buget-2026.xlsx`) -> within a moment the file is listed with its folder -> Enter opens it, Shift+Enter shows it in Explorer. Unhappy path: Everything is closed -> the same query lists only files from the own index, with no error.
4. J12 Automatic update: a newer release exists on GitHub -> quickbar finds it at startup or at the daily check, downloads `quickbar-setup.exe`, checks its SHA-256 against GitHub's digest -> while the bar is hidden the installer runs silently and quickbar restarts -> a notification says "quickbar was updated to 0.3.1". On demand: type `update` -> "Check for quickbar updates" -> Enter -> the footer says "quickbar 0.3.0 is up to date." (or which version will install). Unhappy paths: offline -> "Could not check for updates: <reason>"; a portable copy -> the footer says a new version is available on the Releases page, nothing installs.

## Scope

**In:**
- Clipboard on the empty bar: the newest copies (setting `clipboardOnEmptyBar`, default 10, 0 turns it off) in a "Clipboard" group above the recent items; click or Enter copies back and hides (QB-18).
- Open windows as results: taskbar-equivalent window list snapshotted in the background on every show; matching on the window title and the program's file name; open windows rank first within their match tier; Enter switches (restores a minimized window); closed-window and denied-switch messages (QB-19). Window rows carry the program's icon from the existing icon cache (QB-20).
- Whole-disk file search through Everything's IPC, asynchronous, merged with the own index without duplicates, silent fallback when Everything is absent, not running, elevated, or slow; setting `useEverything` (QB-21).
- Automatic updates from GitHub Releases: check at startup and daily, download, SHA-256 check, silent install and restart while the bar is hidden, a notification after the restart, a "Check for quickbar updates" command and tray item, portable copies only notified, setting `autoUpdate` (QB-22). CLAUDE.md privacy rule amended for the update check.
- Docs per story (README, manual test rows, CHANGELOG), demo backend samples so the browser UI tests can replay J9, J10 and J12.

**Later:** an in-app hint to install Everything; windows on other virtual desktops; closing a window from the bar; a keyword that lists every open window; pinned clipboard items, images and files in the clipboard history; whole-disk files in the recent list across restarts; update channels (beta); update downloads through a corporate proxy; code signing (removes SmartScreen for the first install); GitHub immutable releases (needs the release workflow to attach assets before publishing); a settings window; paste directly into the previous window.

**Out:** an own NTFS master file table index (needs admin rights); installing or bundling Everything; any server of our own; telemetry; macOS and Linux as supported platforms.

## Design

### Data model

No database, no new persistent file. Changes to `settings.json` (every key optional, defaults below; all three take effect at the next start, like `clipboardHistorySize`):

| Key | Default | Used for | Story |
| --- | --- | --- | --- |
| `clipboardOnEmptyBar` | `10` | how many of the newest copies the empty bar lists; `0` hides them | QB-18 |
| `useEverything` | `true` | ask Everything for whole-disk file results while it is running | QB-21 |
| `autoUpdate` | `true` | check GitHub Releases at startup and daily and install a newer version; the "Check for quickbar updates" command works either way | QB-22 |

A downloaded update lives in `%LOCALAPPDATA%\dev.quickbar.app\update\` (Tauri's per-user local data folder, beside the icon cache, not the install folder) only until the installer has started; the next start removes the folder. The window list, Everything results and update state live in memory only.

### Core API (crate `quickbar-core`; every change additive)

| Module | Change |
| --- | --- |
| `provider` | `Provider::empty(&self, out: &mut Vec<Candidate>)`, default no-op: candidates a provider lists on the empty bar before the recent items (QB-18). `Candidate.boost: bool`, false in `Candidate::new`: "ranked first within its match tier, after learned picks" (QB-19). New candidates are built with `Candidate::new` plus struct update syntax, so a field added by one story never breaks another. |
| `engine` | Empty query: every provider's `empty` candidates in registration order, then the recent items, skipping an id already listed (QB-18). Sort key `boost` inserted after the tier and before the frecency weight (QB-19). Executing `CheckForUpdates` keeps the bar open, like reloading settings (QB-22). `PROVIDER_PRIORITY` becomes `apps, windows, commands, system, files, everything, clipboard` (QB-19 adds `windows`, QB-21 adds `everything`; one line, the second story to merge keeps both). |
| `item` | `Kind::Window` (`"window"`) and `Action::SwitchWindow { handle: u64 }` (QB-19); `InternalCommand::CheckForUpdates` (QB-22). |
| `clipboard` | `ClipboardProvider` implements `empty`: the newest `clipboardOnEmptyBar` items, same candidates as under `clip` (QB-18). |
| `windows` (new) | `WindowFacts { handle, title, class_name, exe_path, pid, visible, owned, tool_window, app_window, cloaked, task_list_deleted }`; `is_switchable(&WindowFacts, own_pid) -> bool` (the taskbar rule, below); `WindowsProvider::publish(Vec<WindowFacts>)`; candidates id `win:<handle hex>`, title = window title, subtitle `Window · <exe file name>`, kind `Window`, action `SwitchWindow`, `boost: true`, `remember: false`, `order` from z-order (most recently active first); match = the better of the title and the exe file stem (QB-19). |
| `everything` (new) | `EverythingProvider`: an in-memory cache of recent Everything batches keyed by folded query; `search` answers from the cache only and records the wanted query; `next_request()` (blocking, for the shell thread, coalesced to the latest query), `publish(key, hits)`, `failed(key)` with a 10 s back-off; `query_text(text, excludes, windows_dir) -> Option<String>`; hits under the own index roots are dropped (case-insensitive prefix), so the two file sources never return the same id; ids `file:<path>` like the file provider; `lookup` answers for paths seen in this process (QB-21). |
| `update` (new) | `Version::parse("v0.3.1")`; `Release::parse(api_json)` (tag, `quickbar-setup.exe` asset, its `browser_download_url`, `size`, `digest` `sha256:<hex>`); `decide(current, &release, installed) -> Decision` (`UpToDate`, `Install`, `NotifyPortable`, `Unverifiable`); `verify(bytes, &digest)` with `sha2`; `installer_args(current)`; `updated_from(args)`; the schedule (first check 60 s after start, then every 24 h, evaluated hourly); footer and notification texts; `trait Http` (get with a byte cap) so the whole check, download and verify flow runs in unit tests with a fake (QB-22). |
| `settings` | the three keys above. |
| `os` | `command_for` lists `SwitchWindow` among the actions without a command line (QB-19). |

The window rule, from the PowerToys Command Palette window walker, which matches the taskbar: visible; `WS_EX_APPWINDOW`, or else neither owned nor a tool window; not marked `ITaskList_Deleted`; not cloaked (hidden Store app windows and windows on other virtual desktops); class not `Windows.UI.Core.CoreWindow`; not quickbar's own process; a non-empty title.

### Shell (`src-tauri`)

| File | Change |
| --- | --- |
| `platform/windows.rs` (new, QB-19) | `snapshot() -> Vec<WindowFacts>` with `EnumWindows`, `IsWindowVisible`, `GetWindow(GW_OWNER)`, `GetWindowLongPtrW(GWL_EXSTYLE)`, `GetPropW("ITaskList_Deleted")`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `GetClassNameW`, `GetWindowThreadProcessId` and `QueryFullProcessImageNameW` (cached by pid); for `ApplicationFrameHost.exe` windows the real program comes from the child window whose class starts with `Windows.UI.Core.`, as PowerToys does. `switch_to(handle)`: `IsWindow`, `ShowWindow(SW_RESTORE)` when `IsIconic`, `SetForegroundWindow`; no input injection. A snapshot thread wakes on every show (signalled from `window::show`), publishes, and emits `quickbar://index-updated`. Elsewhere: an empty list and "Not supported on this system". |
| `platform/everything.rs` (new, QB-21) | Thread that serves `next_request()` through the `everything-ipc` crate's window-message client: up to 100 results, name, path, date modified and the folder flag, sorted by date modified (newest first), 1 s timeout; publishes and emits `quickbar://index-updated`; logs only when availability changes. Elsewhere: no thread. |
| `platform/update.rs` (new, QB-22) | `Http` over `ureq` (Windows-only dependency, TLS through SChannel), User-Agent `quickbar/<version>`, https only, 10 s connect and 120 s read timeouts, 200 MB cap; writes the verified installer to `%LOCALAPPDATA%\dev.quickbar.app\update\`, starts it with `/S /UPDATE /R /ARGS --updated-from=<old>` and quits quickbar the way the Quit command does. The updater thread runs the schedule, waits until the bar is hidden before installing, and serves the command and the tray item. Installed versus portable: an `uninstall.exe` next to the running exe. Debug builds never install. |
| `platform/icons.rs` (QB-20) | also reads icons for the exe paths of window snapshots, through the same store and cache folder. |
| `executor.rs` | `SwitchWindow` (QB-19), `CheckForUpdates` (QB-22). |
| `providers.rs` | registration of the windows provider (QB-19) and, when `useEverything`, the Everything provider after the file provider (QB-21). |
| `window.rs`, `tray.rs`, `lib.rs` | snapshot signal on show (QB-19); "Check for updates" tray item and the updater thread start, the post-update notification (QB-22). |

Activation order matters: `SetForegroundWindow` succeeds because quickbar is the foreground process when Enter is pressed, so the executor switches first and the bar hides after, exactly the existing execute-then-hide flow.

### UI (`ui/src`)

- Empty bar (QB-18): when the query is empty, the leading `clipboard` rows form a "Clipboard" group and the rest a "Recent" group; headers (24 px, not selectable, skipped by the arrows) appear only when both groups are present. The listbox uses ARIA groups with accessible names; `aria-activedescendant` still points at options. The list area keeps its 8-row maximum height and scrolls; the window height counts the headers. No IPC contract change: grouping by kind on the empty query is presentation.
- Window rows (QB-19): the new kind gets the glyph `T` until QB-20's icons arrive; title and subtitle as any row.
- Update command (QB-22): an ordinary command row; its result message goes to the footer, as for "Reload quickbar settings".
- Demo backend: sample clipboard items on the empty bar, sample windows (one "Book1 - Excel" above an "Excel" app), and the update command with a fixed "up to date" message.

### Integrations

| System | Purpose | Auth | Env vars | Failure behaviour | Sandbox | Cost | Docs |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Everything (voidtools), local IPC through `WM_COPYDATA` (crate `everything-ipc`, MIT) | whole-disk file names | none (same user session; an elevated Everything without its service may refuse a normal-user client) | none | not installed, not running, database not loaded, elevated, or 1 s timeout: the own index answers alone; back-off 10 s; one log line per availability change | none: Windows CI has no Everything, so the adapter is tested for "unavailable"; the core is tested with recorded hits | 0 (freeware the user installs) | voidtools SDK and IPC pages, crate docs |
| Windows window manager (`EnumWindows`, DWM cloaking, `SetForegroundWindow`) | list and switch windows | none | none | window closed: footer "That window is closed. Search again."; switch refused: footer "Windows did not let quickbar switch to that window." | Windows CI creates its own test windows | 0 | learn.microsoft.com |
| GitHub REST API `GET /repos/Aleonor1/quickbar/releases/latest` and the release asset download | update check and download | none: public data, unauthenticated, 60 requests per hour per IP (quickbar makes about 1 a day) | none | offline, HTTP error, rate limit: logged, retried at the next hourly evaluation after 24 h (the command reports it); missing asset or digest: no install, logged; digest mismatch: file deleted, that version skipped until the next start | none (public API); unit tests use a recorded response | 0 | docs.github.com, OpenAPI description |
| Tauri NSIS installer (already built by `release.yml`) | silent install and relaunch | none (per-user install, no UAC) | none | cannot start: logged, quickbar keeps running; a running copy is closed by the installer's Restart Manager step | Windows only, manual test | 0 | Tauri bundler `installer.nsi`, `process.nsh` at CLI 2.13.1 |

No new secret in the recommended design. No recurring cost.

## Non-functional

- **Speed:** keystroke and show paths stay in memory only. Window snapshot, Everything queries and update work run on their own threads; results arrive through `quickbar://index-updated`, and the UI keeps the selected row by id. The empty bar with 50 clipboard items of 100 KB stays under 1 ms in the core.
- **Privacy:** clipboard texts still never reach disk or a log; showing them on every open is what the human asked for, and `clipboardOnEmptyBar: 0` hides them (screen sharing). Everything queries stay on the machine. The update check sends GitHub the IP address and `User-Agent: quickbar/<version>`, nothing else; `autoUpdate: false` stops the automatic checks. CLAUDE.md rule 6 is amended to say exactly that.
- **Security:** an update is accepted only from `https://api.github.com/repos/Aleonor1/quickbar/releases/latest`, only for a stable release with a tag strictly newer than the running version, only the asset named `quickbar-setup.exe` downloaded from `https://github.com/Aleonor1/quickbar/releases/download/`, only when its SHA-256 equals the API's `digest`. No downgrade, no prerelease, no draft. The trust root is GitHub (account and TLS); see Decision 18 for the trade-off. Window switching injects no input. The Everything query escapes the typed words.
- **Robustness:** every new integration fails closed to today's behaviour and logs once per state change, never per keystroke.
- **Accessibility:** grouped listbox with named groups, keyboard only operation, axe clean in light and dark.
- **Language:** UI copy in English.

## Rollout

No feature flag beyond the three settings. Order of merges does not matter (no story needs another, except QB-20 after QB-19). At epic end the coordinator sets the version to 0.3.0 in `Cargo.toml`, `package.json` and `src-tauri/tauri.conf.json`, moves the CHANGELOG entries under `## [0.3.0]`, and refreshes ARCHITECTURE.md (project-overview). After the human merges to main, the human publishes release `v0.3.0` from main in the GitHub web UI; `release.yml` attaches `quickbar-setup.exe`, and GitHub computes its digest. The human installs 0.3.0 by hand once; every later release reaches installed copies by itself within a day. Turning a feature off: `clipboardOnEmptyBar: 0`, `useEverything: false`, `autoUpdate: false`; rollback: install the previous build.

## Test strategy

- **Core (Rust unit tests, 100% of new lines, the baseline never lowered):** empty-bar composition and dedupe; boost ordering against frecency and picks; `is_switchable` truth table and window matching (title versus exe stem, z-order); Everything query builder (quoting, excludes, Windows folder, minimum length), cache, coalescing, back-off, root filtering, lookup; update version parsing, release JSON from a recorded GitHub response (with and without `digest`, missing asset, prerelease tag), decision table, digest verify, installer arguments, schedule, the full check and download flow with a fake `Http`.
- **UI (Vitest):** grouped empty bar (headers, arrows skip headers, selection, height), window glyph, update command message.
- **End-to-end (Playwright, demo backend):** J9, J10 and J12 as far as a browser can show them; axe on the grouped list.
- **Windows CI (`windows-latest`):** Windows-target clippy; real Win32 tests: the snapshot finds a top-level test window the test creates and leaves out a tool window and an owned window; `switch_to` on a closed handle returns the closed message; the Everything adapter reports "unavailable" without Everything installed; the window icon of `notepad.exe` reads as a PNG.
- **Manual (`docs/manual-test.md`):** what needs a real desktop: switching to minimized, maximized, Store and admin windows; Everything running, closed, and started later; the update check after `v0.3.0` is published, and the full silent update at the first later release.
- **Coverage gate:** diff at least 95, global target 95, baseline 100 kept (binding Coverage). Shell glue is outside coverage by rule.

## Decisions

| # | Decision | Options | Chosen | Why | Bucket |
| --- | --- | --- | --- | --- | --- |
| 1 | Features in this epic | the four the human picked | clipboard under the bar, window switching, whole-disk search, automatic updates | the human's answers | Reserved, answered |
| 2 | What the empty bar shows | clipboard first then recent; clipboard only; recent first then clipboard | clipboard first, then recent | the human chose "Clipboard sus, recente jos (Recommended)" at the checkpoint (2026-12-16) | Reserved, answered |
| 3 | Clipboard click | copy and hide (as Enter, J6); copy and keep the bar open | copy and hide | the human asked that a click puts it back on the clipboard; same behaviour as Enter keeps one rule | Decided |
| 4 | Grouping contract | a `section` field on every result; UI groups by kind on the empty query | UI groups by kind | clipboard items are never in the recent list (`remember: false`), so the leading clipboard rows are the group; no change to the JSON contract or to every provider's result literal | Decided |
| 5 | Empty-bar count | fixed 10; setting | `clipboardOnEmptyBar`, default 10, 0 = off | the human said 10; a way to hide copied text during screen sharing | Decided |
| 6 | Window freshness | enumerate per keystroke; WinEvent hooks; snapshot on every show in the background | snapshot on show | per keystroke breaks rule 3 (keystroke in memory only); hooks are more code and a thread with a message loop for no visible gain; a snapshot takes a few ms and lands before the first letter is typed | Decided |
| 7 | Window filter | own heuristics; the taskbar rule used by PowerToys | PowerToys rule, as a pure core function | proven on millions of desktops, testable as a truth table | Decided |
| 8 | Switching | `SetForegroundWindow` plus restore; `AttachThreadInput` or a simulated Alt key | `SetForegroundWindow` while quickbar is foreground, `SW_RESTORE` when minimized | Microsoft's rules allow it for the foreground process; input injection is fragile and a security smell | Decided |
| 9 | Window ranking | provider priority; `pinned`; a `boost` flag within the match tier | `boost` | priority loses to frecency (the Excel app used before would stay first); `pinned` would put every fuzzy window above the calculator; learned picks still win, so choosing the app row for a query teaches quickbar | Decided |
| 10 | Window rows in frecency | remember; `remember: false` | `remember: false` | a window handle changes every run, so usage would only grow | Decided |
| 11 | Other virtual desktops | include; current desktop only | current desktop only | cloaked windows are excluded by the same rule; including them needs the virtual desktop COM API | Decided (Later) |
| 12 | Window icons | glyph only; program icon through the existing icon thread | program icon, separate story QB-20 | rows look like the app rows and Alt+Tab; the cache and thread exist | Decided |
| 13 | Everything client | official SDK DLL; `es.exe` per query; crate `everything-sdk` (GPL-3.0); crate `everything-ipc` (MIT, pure Rust IPC) | `everything-ipc` | no DLL to ship, same `windows` 0.62 crate, MIT like quickbar and the SDK source (MIT, David Carpenter), supports Everything 1.4 and 1.5; `es.exe` costs a process per keystroke; GPL cannot ship in an MIT binary | Decided |
| 14 | Everything timing | synchronous call in `search`; cache plus background thread plus `index-updated` | asynchronous | rule 3: anything slower than memory runs asynchronously; reuses the re-run mechanism QB-11 built | Decided |
| 15 | Overlap with the own index | turn the own index off; engine dedupe by id; Everything skips paths under the own roots | skip under the own roots | the two sources become disjoint by construction, the own index keeps answering instantly, and a case difference in a path cannot create a duplicate row | Decided |
| 16 | Everything query | raw text; quoted words with the `fileExcludes` folders and the Windows folder excluded, newest first, 100 results, 2 characters minimum, 1 s timeout | as listed | typed words cannot become Everything operators; system files would otherwise drown the results | Decided |
| 17 | Whole-disk recent items | resolve every stored path at startup; answer for paths seen this run | seen this run | no I/O on show and no stale rows; such files return to the recent list after the first search that finds them | Decided |
| 18 | Update verification and install | own updater (GitHub HTTPS plus SHA-256 digest from the API, silent NSIS install); official Tauri updater (minisign signature, key pair, two GitHub secrets, `latest.json`); notify only | own updater | the human chose "Updater propriu (Recommended)" at the checkpoint (2026-12-16); no new secret | Reserved, answered |
| 19 | HTTP client | `reqwest` (async, more TLS setup); `tauri-plugin-http`; WinHTTP by hand; `ureq` 3 as a Windows-only dependency with native TLS | `ureq` | smallest glue, blocking fits a thread, SChannel uses the Windows certificate store, nothing to build on Linux | Decided |
| 20 | SHA-256 and versions | own code; `sha2` (already in the lockfile through Tauri) and `semver` | `sha2`; own three-number version parser | `sha2` is RustCrypto and adds no download; the tag format is fixed (`v<major>.<minor>.<patch>`) so a parser is 20 tested lines | Decided |
| 21 | When to install | at once; when the bar is hidden; at next login | when the bar is hidden, then restart through the installer's `/R` | quickbar is resident, so a restart while hidden is invisible; the installer closes a running copy itself | Decided |
| 22 | Portable copies | replace the portable exe; notify only | notify only | the NSIS installer would install a second copy instead of updating the portable file | Decided |
| 23 | Update check schedule | at every show; startup plus daily; weekly | 60 s after start, then every 24 h | one request a day is far under GitHub's 60 per hour; no work on the show path | Decided |
| 24 | Privacy rule | keep "nothing leaves the machine except web search"; amend it for the update check | amend CLAUDE.md rule 6 | the human asked for automatic updates; the rule must say what leaves the machine and how to stop it | Decided (follows the human's choice) |
| 25 | Story split | one foundation story then features; four independent features plus icons | no foundation: QB-18, QB-19, QB-21, QB-22 in parallel, QB-20 after QB-19 | no type, schema or contract is needed by two stories; shared files are additive lines | Decided |
| 26 | Version | 0.2.1; 0.3.0 | 0.3.0, set by the coordinator at epic end | new features under semver; the human publishes the release | Decided |

## Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The first updater (0.3.0) has a bug only a real update reveals; it cannot update itself out of it | Medium | High | the whole flow lives in the core with a fake `Http` and a recorded GitHub response; Windows CI covers the glue it can; a manual row right after v0.3.0 is published ("up to date") and at the first later release; manual install always works |
| Silent self-install makes the GitHub account and release a code-execution channel to the PC | Low | High | HTTPS, exact repository, asset name and URL prefix, SHA-256 from the API, no downgrade or prerelease; GitHub two-factor login (Hand-over); the signed option is offered at the checkpoint |
| Windows refuses `SetForegroundWindow` (foreground lock, focus stolen, admin windows, games) | Medium | Medium | switch before hiding while quickbar is foreground; restore minimized first; a clear footer message; manual rows for admin and fullscreen windows |
| Everything unreachable or slow (not installed, elevated without its service, 1.5 alpha, large index) | Medium | Low | silent fallback to the own index, 1 s timeout, 10 s back-off, logged once per change; README explains the service install |
| Results changing under the cursor when Everything answers | Medium | Low | selection kept by id (existing), one update per answer, the own index answers first |
| Clipboard text shown on every open during screen sharing | Medium | Medium | password-manager exclusion still applies; `clipboardOnEmptyBar: 0`; documented in README |
| Four stories edit the same core files (`engine.rs`, `provider.rs`, `item.rs`, `settings.rs`) and the UI | High | Low | additive blocks, `Candidate::new` with struct update syntax, the `PROVIDER_PRIORITY` line named in both specs; a merge is a sync |
| The silent NSIS behaviour (Restart Manager close, `/R` relaunch) changes with a Tauri CLI upgrade | Low | Medium | the CLI is pinned (2.13.1); the manual update row; read `installer.nsi` again on any CLI upgrade |
| Windows-only code cannot run in the Linux sandbox | High | Medium | thin glue behind `cfg(windows)`, Windows-target clippy in every session, Windows CI tests with real Win32 calls, manual rows |

## Story map

| Story | Title | Depends on | Wave | Touches | Shared files | Effort | Track | Models (impl / qa / ui / review) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [QB-18](../../specs/todo/QB-18-clipboard-on-empty-bar.md) | The last copies under the bar | (none) | 1 | core `clipboard`, `engine`, `provider`, `settings`; UI groups; demo | `provider.rs`, `engine.rs`, `settings.rs`, `platform/clipboard.rs`, `ui/src/app.ts`, `ui/src/ipc.ts`, `ui/src/style.css`, docs | MEDIUM | full | large / standard / small / large |
| [QB-19](../../specs/todo/QB-19-window-switcher.md) | Switch to an open window by name | (none) | 1 | core `windows`, `engine`, `item`, `os`; `platform/windows.rs`; executor; UI glyph; demo | `lib.rs` (core), `item.rs`, `provider.rs`, `engine.rs`, `os.rs`, `providers.rs`, `executor.rs`, `window.rs`, `platform/mod.rs`, `src-tauri/Cargo.toml`, `ui/src/app.ts`, `ui/src/ipc.ts`, docs | HIGH | full | large / standard / small / large |
| [QB-20](../../specs/todo/QB-20-window-icons.md) | Window rows show the program's icon | QB-19 | 2 | core `icons`, `windows`; `platform/icons.rs`; demo | `icons.rs`, `windows.rs`, `platform/icons.rs`, `platform/windows.rs`, `providers.rs`, `ui/src/ipc.ts`, docs | SMALL | full | standard / standard / small / standard |
| [QB-21](../../specs/todo/QB-21-everything-search.md) | Whole-disk file search through Everything | (none) | 1 | core `everything`, `engine`, `settings`; `platform/everything.rs` | `lib.rs` (core), `engine.rs`, `settings.rs`, `providers.rs`, `platform/mod.rs`, `src-tauri/Cargo.toml`, `Cargo.lock`, docs | HIGH | full | large / standard / - / large |
| [QB-22](../../specs/todo/QB-22-auto-update.md) | quickbar updates itself from GitHub Releases | (none) | 1 | core `update`, `commands`, `item`, `settings`; `platform/update.rs`; executor, tray, lib; CLAUDE.md | `lib.rs` (core), `item.rs`, `engine.rs`, `commands.rs`, `settings.rs`, core `Cargo.toml`, `Cargo.lock`, `src-tauri/src/lib.rs`, `executor.rs`, `tray.rs`, `platform/mod.rs`, `platform/shell.rs`, `src-tauri/Cargo.toml`, `ui/src/ipc.ts`, `CLAUDE.md`, docs | HIGH | full | large / standard / small / large |

"Docs" means `README.md`, `docs/manual-test.md` and `CHANGELOG.md`, each story in its own section or line.

**Parallelism:** 5 stories, critical path 2 (QB-19 then QB-20), widest wave 4 stories (run 3 at a time on this machine; start QB-19, QB-22 and QB-21 first, QB-18 when a slot frees, QB-20 when QB-19's pull request is open); 0 on the fast track.

Run estimate: story sessions 4 + 4 + 4 + 3 + 4 = 19, plus 2 epic sessions = 21, plus a margin of 4 for fix stories = 25 sessions (9 large, 12 standard, 4 small); about 25 x 120,000 = 3.0 million tokens plus the coordinator's fifth, about 3.6 million tokens. The binding's budgets are unlimited ("Full buget nelimitat").

## Hand-over

- After the epic merges into main (the human's merge): publish release `v0.3.0` from main in the GitHub web UI (Releases, Draft a new release, tag `v0.3.0` on `main`, Publish). The workflow attaches the installer in about 15 minutes.
- Install 0.3.0 once by hand from the release (SmartScreen asks once: "More info", "Run anyway"). From then on quickbar updates itself; an update downloaded by quickbar carries no internet mark, so SmartScreen is not expected to ask again (checked by the manual row).
- The broken `v0.2.0` release (old commit, no assets) can stay: GitHub picks the latest release by its tag's commit date, so `v0.3.0` from main becomes the latest. Deleting it is optional and irreversible, so it is the human's call.
- Turn on two-factor sign-in for the GitHub account if it is not on: with automatic updates, the account protects every installed copy.
- Whole-disk search: install Everything from voidtools (free), preferably with its "Everything Service" option so it runs without admin rights, and keep it running at login.
- Only if the checkpoint picks the signed Tauri updater: run `npm run tauri signer generate -- -w %USERPROFILE%\.tauri\quickbar.key` on your PC, keep the key file and its password safe (losing them stops updates for installed copies), and add the repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the key file content) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in GitHub, Settings, Secrets and variables, Actions; send the public key (`quickbar.key.pub`, not secret) so it can be committed.
- The binding's Obligations line (protected kit path) still says nothing leaves the machine except a web search; the coordinator updates it with the update check when the design is approved.

## References

- Tauri 2 updater plugin docs (signing is mandatory, `latest.json`, `installMode`, Windows exits before install): https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/plugin/updater.mdx (published at https://v2.tauri.app/plugin/updater/)
- Tauri updater plugin source, Windows install path (`/UPDATE`, `/ARGS`, `ShellExecuteW`, exit): https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/updater/src/updater.rs
- Tauri NSIS template at CLI 2.13.1 (`/S`, `/P`, `/UPDATE`, `/R` relaunch, per-user install): https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.13.1/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi
- Same, running-app check through the Restart Manager (silent mode closes the app): https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.13.1/crates/tauri-bundler/src/bundle/windows/nsis/includes/process.nsh
- GitHub REST, get the latest release (non-prerelease, non-draft, ordered by the tag commit date) and the release asset schema with `digest`: https://docs.github.com/rest/releases/releases#get-the-latest-release and https://github.com/github/rest-api-description (`api.github.com.yaml`, schema `release-asset`)
- GitHub changelog, release assets expose SHA-256 digests (2025-06-03): https://github.blog/changelog/2025-06-03-releases-now-expose-digests-for-release-assets/
- GitHub REST rate limits (60 unauthenticated requests per hour) and the required User-Agent: https://docs.github.com/rest/using-the-rest-api/rate-limits-for-the-rest-api and https://docs.github.com/rest/using-the-rest-api/getting-started-with-the-rest-api
- PowerToys updater, GitHub `releases/latest`: https://github.com/microsoft/PowerToys/blob/main/src/common/updating/updating.cpp
- PowerToys Command Palette window walker (window filter, UWP frame host, switch and restore): https://github.com/microsoft/PowerToys/blob/main/src/modules/cmdpal/ext/Microsoft.CmdPal.Ext.WindowWalker/Components/OpenWindows.cs and .../Components/Window.cs
- SetForegroundWindow (who may set the foreground window): https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setforegroundwindow
- EnumWindows: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enumwindows
- DWMWINDOWATTRIBUTE (`DWMWA_CLOAKED`): https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
- Everything SDK (IPC, requires Everything running): https://www.voidtools.com/support/everything/sdk/ ; error codes: https://www.voidtools.com/support/everything/sdk/everything_getlasterror/ (read through search results: voidtools.com is not reachable from the build environment)
- Everything SDK source licence (MIT, Copyright (C) 2022 David Carpenter) and IPC constants (`EVERYTHING_TASKBAR_NOTIFICATION`, `EVERYTHING_IPC_COPYDATA_QUERY2W`, `EVERYTHING_IPC_IS_DB_LOADED`): the SDK copy vendored in crate `everything-sdk-sys` 0.0.3+2 (`Everything-SDK/src/Everything.c`, `ipc/everything_ipc.h`)
- Crate `everything-ipc` 0.1.4 (MIT, 2026-07-04, Everything 1.4 and 1.5): https://crates.io/crates/everything-ipc and https://github.com/Chaoses-Ib/IbEverythingLib
- Crate `everything-sdk` 0.0.6 (GPL-3.0-or-later, rejected): https://crates.io/crates/everything-sdk
- Crate `ureq` 3.6.0 (MIT or Apache-2.0, features `native-tls`, `rustls`): https://crates.io/crates/ureq
- Crate `sha2` 0.11.3 (RustCrypto): https://crates.io/crates/sha2
