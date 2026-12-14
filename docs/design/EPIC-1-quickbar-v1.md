---
id: EPIC-1
title: quickbar v1, an instant Spotlight-style launcher for Windows
status: building
prompt: "Ia powertoys, fa brainstorming session prin ea si sa facem una a noastra" (then: "Baga mare, da repo nou. Sa folosesti ai-skills la implementare. Full pana maine la 10 sa fie gata")
---

# EPIC-1: quickbar v1

## Outcome

On Windows, the user presses Alt+Space anywhere and a search bar appears at once, already focused. Typing finds installed apps (Start menu and Microsoft Store), files in their Desktop, Documents, and Downloads folders, evaluates arithmetic, lists system commands, searches the web, and recalls recent clipboard text. Enter runs the top result; the bar disappears. Matching ignores case and diacritics and learns which results the user picks most. The app starts with Windows and stays resident so the bar never has a cold start.

## Users and roles

One role: the person logged in to Windows. No accounts, no network service, no admin rights needed. quickbar runs as that user and can only launch what that user can.

## Journeys

1. J1 Launch an app: Alt+Space -> type "note" -> Notepad is first -> Enter -> Notepad starts, the bar hides.
2. J2 Open a file: Alt+Space -> type part of a document name, with or without diacritics -> the file is listed with its folder -> Enter opens it; Shift+Enter reveals it in Explorer.
3. J3 Calculate: Alt+Space -> "12*7+3" -> the first result shows "= 87" -> Enter copies 87 to the clipboard.
4. J4 Web search: Alt+Space -> any text -> the last result is "Search Google for <text>" -> selecting it opens the default browser.
5. J5 System command: Alt+Space -> "restart" -> Enter -> the bar asks to press Enter again to confirm -> Enter -> Windows restarts. Lock and sleep need no confirmation.
6. J6 Clipboard: copy texts in any app -> Alt+Space -> "clip" -> recent texts listed newest first, filterable ("clip invoice") -> Enter puts the text back on the clipboard, ready for Ctrl+V.
7. J7 Learn: the user picks the same result for a query several times -> it ranks first for that query from then on, also after a restart.
8. J8 Dismiss: Esc clears the query, a second Esc (or clicking elsewhere) hides the bar; Alt+Space while visible hides it.

## Scope

**In:** resident process and hidden window, Alt+Space toggle, tray icon (open, settings, quit), single instance, launch at login, fuzzy matching with diacritics folding, frecency ranking persisted locally, apps provider, file index on configured folders with live updates, calculator, web search fallback and direct URL opening, system commands with confirmation for destructive ones, clipboard history in memory, settings file with defaults, a demo backend so the UI runs in a plain browser, Windows CI build (installer and portable exe), app icons in results (QB-15, added at the human's request after the first epic review), and a GitHub Release with a direct installer download for each `v*` tag (QB-16).

**Later:** settings window, icons for files and folders, plugins (script protocol), unit and currency conversion, window switcher, snippets, Everything integration, whole-disk NTFS index, paste directly into the previous window, code signing, auto-update.

**Out:** macOS and Linux as supported platforms (Linux builds only to run the gates), cloud sync, accounts, telemetry.

## Design

### Data model

No database. Three local files in the app's folders (Tauri `app_config_dir` and `app_data_dir`, under `%APPDATA%\dev.quickbar.app\`):

| File | Content | Written |
| --- | --- | --- |
| `settings.json` | `Settings` (below), created with defaults on first run | by the user; read at start and on "Reload settings" |
| `usage.json` | frecency: `{ "<item id>": { "count": n, "lastUsed": unix_seconds, "queries": { "<folded query>": n } } }` | after each executed result |
| (none) | the file index and clipboard history live in memory only | |

`Settings` (serde camelCase, every key optional in the file, defaults below):

```json
{
  "hotkey": "Alt+Space",
  "maxResults": 8,
  "webSearchName": "Google",
  "webSearchUrl": "https://www.google.com/search?q={query}",
  "fileRoots": [],
  "fileExcludes": ["node_modules", ".git", "$RECYCLE.BIN", "AppData", ".cache"],
  "fileMaxEntries": 200000,
  "clipboardHistorySize": 50,
  "launchAtLogin": true,
  "hideOnBlur": true
}
```

`fileRoots` empty means Desktop, Documents, and Downloads of the current user.

### Core API (crate `quickbar-core`, owned by QB-1, extended additively by the provider stories)

| Module | Contract |
| --- | --- |
| `text` | `fold(&str) -> String`: lowercase, Unicode NFD with combining marks removed, plus explicit maps (`ș ş -> s`, `ț ţ -> t`, `ß -> ss`, `æ -> ae`, `ø -> o`, `ł -> l`, `đ -> d`). |
| `matcher` | `Query::new(&str)`, `Target::new(&str)` (precomputed fold and word starts), `score(&Query, &Target) -> Option<Match>`; `Match { tier: Tier, score: u32 }`; `Tier` ordered `Fuzzy < Substring < Initials < WordPrefix < Prefix < Exact`. Initials: "vsc" matches "Visual Studio Code". Fuzzy: in-order subsequence. Within a tier a higher score means earlier, more contiguous, shorter target. |
| `item` | `Kind` (`App, File, Folder, Calculator, Web, System, Clipboard, Command`), `ResultItem { id, title, subtitle, kind, icon: Option<Arc<str>> }` (serialized as the string), `Action` (`Launch { program, args }`, `Open { target }`, `Reveal { path }`, `CopyText { text }`, `System { command: SystemCommand }`, `Internal { command: InternalCommand }`). All `Serialize`. |
| `provider` | `trait Provider: Send + Sync { fn id(&self) -> &'static str; fn search(&self, query: &Query, out: &mut Vec<Candidate>); fn lookup(&self, id: &str, query: &str) -> Option<Candidate> /* default None */ }`; `Candidate { item, action, alt_action: Option<Action>, matched: Match, order: u32, fallback: bool, pinned: bool, confirm: Option<String>, remember: bool }`. Every provider hands the matcher's own score in `matched`; `order` breaks ties between candidates of one provider with the same tier and score (files: modified within 7 days first, then the shorter path). `lookup` returns the candidate for a stored id and its best query without searching (a typed address is rebuilt from that query). `pinned` puts it above everything (calculator answer); `fallback` puts it below everything (web search); `remember: false` keeps it out of frecency. |
| `frecency` | `Usage` store: `record(id, folded_query, now)`, `weight(id, now) -> f64` (count decayed by age, half-life 7 days) and `picks(id, folded_query) -> u32` (how often this query picked this id), `load(path)` / `save(path)` (missing or corrupt file = empty store, never an error to the user). |
| `engine` | `Engine::new(settings)`, `add_provider(Box<dyn Provider>)`, `search(&str) -> Vec<ResultItem>` (ranked, at most `maxResults`, plus fallbacks), `execute(id, alt, now) -> Outcome` where `Outcome` is `Run { action, hide }`, `Confirm { message }` (first Enter on a candidate with `confirm`; a second execute of the same id within 5 s returns `Run`), or `Unknown`. Empty query returns the most-used items as "recent", each resolved through its provider's `lookup` with the id's best query, so no provider search runs. |
| `settings` | `Settings` with defaults, `Settings::load(path) -> (Settings, Option<String> /* warning */)`, `save_default_if_missing(path)`. |
| `os` | `CommandLine { program, args }` and `command_for(&Action) -> Option<CommandLine>`: the pure mapping of each action to the Windows command that performs it (tested on any OS); the shell runs it. |

Ranking order in `Engine::search`: pinned first; then learned items (executed before for this same folded query), most picks first; then by tier (high to low); inside a tier by frecency weight, then match score, then provider priority (`apps`, `commands`, `system`, `files`, `clipboard`), then the provider's own `order`, then title; fallbacks last. Two results keep their own top score by design: a typed web address (`web:open`) and clipboard history under the `clip` keyword. Learning is what lets "chr" put Google Chrome above Chrome Remote Desktop once the user picked it. Ids are stable strings with a provider prefix (`app:`, `file:`, `sys:`, `cmd:`, `clip:`, `calc`, `web:`).

### Shell (`src-tauri`)

| File | Role |
| --- | --- |
| `lib.rs` | builder: plugins, state, commands, `setup` (create hidden window, register hotkey, start background indexers) |
| `commands.rs` | Tauri commands: `search(query) -> Vec<ResultItem>` (async, off the main thread; the engine keeps only the latest started search's results), `execute(id, alt) -> ExecuteResult { status: "done" \| "confirm" \| "error", message, keepOpen }`, `hide_window()`, `resize_window(height)` |
| `window.rs` | show on the monitor under the cursor, centered horizontally, at 25% height; focus; emit `quickbar://shown`; hide on Esc, on blur (`hideOnBlur`), on toggle |
| `executor.rs` | performs an `Action` with `os::command_for` and `std::process::Command` (`CREATE_NO_WINDOW` on Windows), or `tauri-plugin-opener` for `Open` |
| `providers.rs` | one registration line per provider (shared file: each story adds its own line) |
| `platform/` | Windows adapters, one file per OS concern (`apps.rs`, `clipboard.rs`, `power.rs`), each behind `#[cfg(windows)]` with a no-op fallback elsewhere |

Background work: indexers run on their own threads at startup and push updates into their provider (each provider holds its index behind an `RwLock`); after an update the shell emits `quickbar://index-updated` and the UI re-runs the current query while the bar is shown; every hide emits `quickbar://hidden`, and the UI skips index updates until the next show. Showing the window never waits for an index.

Icons (QB-15): app icons come from the Windows shell (`IShellItemImageFactory` on the shortcut path or `shell:AppsFolder\<AppID>`, 64x64; a larger bitmap is scaled down to fit 64x64 by the core), are encoded as PNG by the core and kept as files in `%LOCALAPPDATA%\dev.quickbar.app\icons\`, and reach the UI as `data:` URLs in `ResultItem.icon`. They are read on the icon thread after each apps index publish (missing ones first and again on every pass until one arrives, then one refresh of all per start; each failure logged once per process), never on the keystroke or show path; one `quickbar://index-updated` per batch.

File index limits (accepted for v1): the file provider hands the engine its best 1000 matches per query, chosen by tier, then match score, then recency and path length, so a file the user picked before can drop out when 1000 or more matches rank before it. A root that does not exist at start (an unplugged drive, a folder created later) is never watched afterwards; restart quickbar after creating it. When the OS reports lost watcher events, the index is rebuilt in the background.

### UI (`ui/src`)

One window, 720 px wide, transparent, no frame, always on top, not in the taskbar. A rounded panel: search input (56 px), result rows (48 px: the app's own icon on app rows when one is available, otherwise an icon glyph by kind, title with matched characters highlighted is Later, subtitle), a footer hint ("Enter open · Shift+Enter alternate · Esc close"). The window height follows the content through `resize_window`.

Keys: Up and Down move the selection (wrapping), Enter runs, Shift+Enter or Ctrl+Enter runs the alternate action, Esc clears then hides. Mouse: hover selects, click runs. States: empty query shows recent items or the hint "Type to search apps, files, and commands"; no matches shows only the fallbacks; a `confirm` result shows its message in the footer and keeps the bar open; an `error` result shows the message in the footer. Responses carry a sequence number so a slow older response never overwrites a newer one. Accessibility: `role="listbox"` with `role="option"` rows and `aria-activedescendant`, visible focus, contrast AA in light and dark (follows the Windows theme).

`ui/src/ipc.ts` exposes one `Backend` interface with two implementations: Tauri (`invoke`, `listen`) and a demo backend with fixed sample data, chosen when `window.__TAURI_INTERNALS__` is absent. The demo backend makes the UI explorable and testable in a plain browser.

### Integrations

| System | Purpose | Auth | Env vars | Failure behaviour | Sandbox | Cost | Docs |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Windows Start menu (`Get-StartApps`, Start Menu shortcut folders) | app list | none | none | PowerShell missing or slow: shortcut scan still lists desktop apps; errors logged, never shown as a crash | n/a | 0 | learn.microsoft.com Get-StartApps |
| Windows shell (`explorer.exe shell:AppsFolder\<AppID>`, `/select,`) | launch Store apps, reveal files | none | none | failed launch returns `error` with a message | n/a | 0 | learn.microsoft.com Shell |
| Clipboard (Win32 clipboard, exclusion formats) | history | none | none | unreadable content skipped | n/a | 0 | learn.microsoft.com Clipboard formats |
| Default browser | web search | none | none | opener error shown in footer | n/a | 0 | tauri.app opener plugin |

No external service, no secret, no recurring cost.

## Non-functional

- **Speed:** hotkey to visible under 50 ms on a warm process (no work on show); keystroke to results under 16 ms for 10,000 candidates (in-memory, precomputed folds). Startup indexing never blocks the window.
- **Memory:** file index capped at `fileMaxEntries`; clipboard history capped at `clipboardHistorySize` items of at most 100 KB each.
- **Privacy:** clipboard history is never written to disk or logs and skips content flagged `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory = 0` (password managers set these). The web search sends only the query the user chose to search, to the engine in settings.
- **Safety:** restart, shut down, sign out, and empty Recycle Bin require a second Enter within 5 seconds.
- **Robustness:** a corrupt settings or usage file falls back to defaults with a warning in the log; a provider that fails to index stays empty and the others keep working.
- **Accessibility:** listbox semantics, keyboard only operation, AA contrast.
- **Language:** UI copy in English. Matching treats Romanian diacritics as plain letters.

## Rollout

Single user, no flag. The CI artifact is the release. Launch at login is on by default and can be turned off in `settings.json` or from the tray. Uninstalling through Windows removes the app; `%APPDATA%\dev.quickbar.app` holds settings and usage.

## Test strategy

- **Core (Rust unit tests):** every module of `quickbar-core`, including the Windows command mapping as data, parsers fed with recorded `Get-StartApps` JSON, file indexing over temporary folders, clipboard history rules, the calculator grammar, ranking, frecency decay and persistence, settings defaults and corrupt files. Coverage gate: diff at least 95%, global ratchet to 95% (binding Coverage).
- **UI (Vitest + jsdom):** the controller with a fake backend: keys, selection, out-of-order responses, confirm and error states, resize requests.
- **End-to-end (Playwright, demo backend):** journeys J1 to J8 as far as the browser can show them (results, selection, confirm message, clear and hide calls recorded by the demo backend).
- **Windows:** CI on `windows-latest` runs clippy and the tests and builds the installer. What only a person can check on a real desktop (hotkey, tray, real app launch, clipboard listener, autostart) is in `docs/manual-test.md` for the human.

## Decisions

| # | Decision | Options | Chosen | Why | Bucket |
| --- | --- | --- | --- | --- | --- |
| 1 | Stack | Rust + Tauri; Rust + Slint; C# WinUI | Rust + Tauri | the human's choice at the brainstorm | Reserved, answered |
| 2 | Hotkey | Alt+Space; Win alone; Ctrl+Space | Alt+Space | the human's choice | Reserved, answered |
| 3 | File search v1 | own folder index; Everything; NTFS; none | own index of Desktop, Documents, Downloads | the human's choice | Reserved, answered |
| 4 | v1 extras | calculator, web, system, clipboard | all four | the human's choice | Reserved, answered |
| 5 | Clipboard persistence | memory only; encrypted file; plain file | memory only | removes the privacy trade-off entirely; history is lost on restart, acceptable for v1 | Decided |
| 6 | App discovery | `Get-StartApps` + shortcut scan; COM `IShellItem` enumeration of AppsFolder | both sources merged: shortcuts at once, `Get-StartApps` in the background | covers Store apps with no COM code; shortcuts give an instant first list | Decided |
| 7 | Instant show | resident hidden window; create window per show | resident hidden window | what makes PowerToys Command Palette instant (it cloaks its window and never destroys it) | Decided |
| 8 | Matching | precomputed fold + tiers; plain substring; external fuzzy crate | own precomputed tiers | small, fast, testable, handles diacritics; mirrors the Command Palette approach of precomputing targets | Decided |
| 9 | Frecency | count with 7-day half-life + per-query bonus | as chosen | simple, explains J7 | Decided |
| 10 | UI framework | plain TypeScript; React; Svelte | plain TypeScript | one screen, smallest bundle, fastest paint | Decided |
| 11 | UI language | English; Romanian | English | product text rule; matching still handles Romanian | Decided |
| 12 | Destructive commands | confirm by second Enter; no confirm | second Enter within 5 s | prevents an accidental restart from a typo | Decided |
| 13 | Clipboard paste | copy back and let the user press Ctrl+V; simulate Ctrl+V into the previous window | copy back | no input injection, no focus juggling; paste-in-place is Later | Decided |
| 14 | Name | quickbar | quickbar | short, neutral; easy to rename | Decided |
| 15 | Confirm double tap | rely on the 5 s confirm window only; ignore activations briefly after the question | the UI ignores any activation of a row (Enter or click) for 600 ms after a confirm question; an early one is ignored, not counted, and the message stays; a query change drops the pause; the engine's 5 s window is unchanged | a quick double tap or double click on Restart must not confirm it (QB-1 UI test F3); input debounce is presentation timing, so it lives in `ui/src/app.ts` | Decided (coordinator, QB-1 review round 2) |
| 16 | App icons | none (glyphs); shell icons extracted per search; shell icons extracted in the background and cached as PNG files | background extraction with a disk cache, `data:` URLs in `ResultItem.icon` | the human asked for icons; the keystroke and show paths must stay free of OS calls; data URLs need no file-system scope in the webview (CSP already allows `data:`) | Decided (coordinator, human request after the epic review) |
| 17 | Installer download | CI artifact only; GitHub Release on `v*` tags | Release on `v*` tags with stable asset names (`quickbar-setup.exe`, `quickbar-portable.exe`) | an artifact needs a login and a zip; a release gives one public link (`releases/latest/download/quickbar-setup.exe`) | Decided (coordinator, human request) |

## Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Windows-only code cannot run in the build sandbox (Linux) | High | Medium | keep it thin and in `platform/`; clippy for the Windows target on every session; Windows CI; manual checklist |
| Alt+Space already taken by another tool | Low | Medium | hotkey is a setting; a failed registration shows a tray notification and logs |
| `Get-StartApps` slow (1 to 3 s) | Medium | Low | runs in the background after the shortcut scan; results merge in |
| Unsigned build triggers SmartScreen | High | Low | documented in README; signing is Later |
| Large Documents folders | Medium | Medium | entry cap, excludes, depth limit 12, background build |

## Story map

| Story | Title | Depends on | Wave | Touches | Shared files | Effort | Track | Models (impl / qa / ui / review) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| QB-1 | Foundation: engine, matching, ranking, resident window, search UI | (none) | 1 | core, shell, UI | all | LARGE | full | large / standard / small / large |
| QB-2 | Apps provider | QB-1 | 2 | core `apps`, `platform/apps.rs` | `providers.rs`, `core/lib.rs`, `CHANGELOG.md` | MEDIUM | full | standard / standard / - / standard |
| QB-3 | Calculator | QB-1 | 2 | core `calc` | `providers.rs`, `core/lib.rs`, `CHANGELOG.md` | SMALL | fast | standard / - / - / standard |
| QB-4 | Web search and system commands | QB-1 | 2 | core `web`, `system`, `platform/power.rs`, UI confirm copy | `providers.rs`, `core/lib.rs`, `core/os.rs`, `CHANGELOG.md` | MEDIUM | full | standard / standard / small / standard |
| QB-5 | File index | QB-1 | 2 | core `files`, shell watcher | `providers.rs`, `core/lib.rs`, `CHANGELOG.md` | MEDIUM | full | standard / standard / - / standard |
| QB-6 | Clipboard history | QB-1 | 2 | core `clipboard`, `platform/clipboard.rs`, UI preview | `providers.rs`, `core/lib.rs`, `CHANGELOG.md` | MEDIUM | full | standard / standard / small / large |
| QB-7 | Tray, launch at login, single instance, window effects | QB-1 | 2 | shell | `lib.rs`, `Cargo.toml`, `CHANGELOG.md` | MEDIUM | full | standard / standard / - / standard |
| QB-15 | App results show the app's own icon | QB-2, QB-11 | 3 | core `apps`, icon store, `platform/icons.rs`, UI rows | `apps.rs`, `Cargo.toml`, `ui/src/app.ts`, `CHANGELOG.md` | MEDIUM | full | large / standard / standard / large |
| QB-16 | A tagged version publishes the installer on the Releases page | QB-1 | 3 | CI workflow, README | `ci.yml`, `README.md`, `CHANGELOG.md` | SMALL | fast | standard / - / - / standard |

**Parallelism:** 7 stories, critical path 2, widest wave 6 stories (run 3 at a time on this machine); 1 on the fast track.

Run estimate: 4 + 3 + 2 + 4 + 3 + 4 + 3 = 23 story sessions + 2 epic sessions = 25 sessions (6 large, 15 standard, 4 small), about 3.6 million tokens against the binding's 4,000,000.

## Hand-over

- Create the GitHub repository `Aleonor1/quickbar` (private, empty) and give the Claude GitHub App access to it, so the branches can be pushed and Windows CI can build the installer.
- After installing on Windows: run the checks in `docs/manual-test.md` once (hotkey, tray, launch, clipboard, autostart).
- Code signing certificate: Later; until then SmartScreen asks on first run.

## References

- PowerToys Command Palette source, `src/modules/cmdpal` (resident cloaked window in `MainWindow.xaml.cs`, `PrecomputedFuzzyMatcher.cs`, tiered ranking with frecency in `MainListPage.cs`, Windows Search based file extension `Microsoft.CmdPal.Ext.Indexer`): https://github.com/microsoft/PowerToys/tree/main/src/modules/cmdpal
- Tauri 2 global shortcut plugin: https://v2.tauri.app/plugin/global-shortcut/
- Tauri 2 single instance plugin: https://v2.tauri.app/plugin/single-instance/
- Tauri 2 autostart plugin: https://v2.tauri.app/plugin/autostart/
- Tauri 2 opener plugin: https://v2.tauri.app/plugin/opener/
- Tauri 2 system tray: https://v2.tauri.app/learn/system-tray/
- Tauri 2 window customization (transparent, decorations, effects): https://v2.tauri.app/learn/window-customization/
- Get-StartApps: https://learn.microsoft.com/powershell/module/startlayout/get-startapps
- Clipboard history and cloud clipboard formats (ExcludeClipboardContentFromMonitorProcessing, CanIncludeInClipboardHistory): https://learn.microsoft.com/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats
- GetClipboardSequenceNumber: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getclipboardsequencenumber
- SHEmptyRecycleBinW: https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shemptyrecyclebinw
- SetSuspendState: https://learn.microsoft.com/windows/win32/api/powrprof/nf-powrprof-setsuspendstate
- LockWorkStation: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-lockworkstation
