# Architecture - quickbar

> Orientation map for this repository. For user-facing behavior see the README, for the architecture rules
> see CLAUDE.md, for the epic design see `docs/design/`. Regenerate with the `project-overview` skill after
> significant changes.

**Snapshot:** branch `epic/EPIC-1-quickbar-v1` · HEAD `b64eb2a` (version 0.2.0) · updated 2026-12-14
**Scale (files directly in each folder):** `crates/quickbar-core/src` 19 `.rs` · `src-tauri/src` 8 `.rs` (+ `platform/`) · `src-tauri/src/platform` 7 `.rs` · `ui/src` 6 (`app.ts`, `ipc.ts`, `main.ts`, 2 `*.test.ts`, `style.css`) · `e2e` 11 specs · `scripts` 3 · `.github/workflows` 2
**Related:** [README.md](README.md) · [CLAUDE.md](CLAUDE.md) · [docs/design/](docs/design/) (`EPIC-1-quickbar-v1.md`) · [docs/manual-test.md](docs/manual-test.md) · specs in `specs/done/` (QB-1 to QB-16)

## What the app is

quickbar is an instant, Spotlight-style launcher for Windows. The process stays resident with a hidden, borderless, always-on-top window. Alt+Space (configurable) shows it centered near the top of the monitor under the cursor. Typing searches installed apps, an own index of files and folders (Desktop, Documents, Downloads by default), a calculator, web search, system commands, quickbar's own commands and an in-memory clipboard history. Enter runs the selected result, Shift+Enter or Ctrl+Enter runs its alternate action, Esc clears the query and then closes. Usage is learned (frecency) and ranks results next time.

## Tech stack

- Core: Rust 2021 (rust-version 1.85), crate `quickbar-core`, deps `serde` (with `rc`), `serde_json`, `unicode-normalization`, `png`, `base64` only.
- Shell: Tauri 2 (`tray-icon`), plugins `single-instance`, `log`, `opener`, `clipboard-manager`, `autostart`, `global-shortcut`; `notify` (file watcher), `dirs`, `windows-sys` and `windows` (Windows; `windows` for the shell icon API), `arboard` (non-Windows clipboard polling).
- UI: plain TypeScript, no framework, Vite 8 dev server on port 1420, Vitest + jsdom for unit tests.
- Tests: `cargo test`, Vitest, Playwright 1.63 (chromium, `@axe-core/playwright`).
- Deployment: NSIS installer and portable `quickbar.exe` built by Windows CI (`npx tauri build`). The bundle target is `nsis` only.

## How to run

| Task | Command |
| --- | --- |
| Install | `npm ci` (Rust deps build on first cargo run) |
| App with hot reload | `npm run tauri dev` (Tauri runs `npm run dev`, Vite on `http://localhost:1420`) |
| UI in a plain browser (demo mode) | `npx vite --port 1420 --strictPort`, open `http://localhost:1420`. With no `__TAURI_INTERNALS__` present, `chooseBackend()` in `ui/src/ipc.ts` returns the demo backend with fixed sample data, controllable through `window.__quickbarDemo` (`calls`, `emit`) |
| Lint | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` |
| Windows check | `cargo check --workspace --target x86_64-pc-windows-gnu` (CLAUDE.md) |
| Types | `npm run typecheck` |
| Unit | `cargo test --workspace && npm test` |
| End-to-end | `npx playwright test` (starts its own Vite on 1420, 720x480 viewport, runs against the demo backend) |
| Coverage | `scripts/coverage.sh`: `cargo llvm-cov` on `quickbar-core` plus `vitest --coverage`, merged into `coverage/lcov.info`. Baseline in `.coverage-baseline.json` |
| Windows build | CI job `windows-build` in `.github/workflows/ci.yml` (`windows-latest`: clippy, `cargo test --workspace`, `npx tauri build`, uploads artifact `quickbar-windows`). Locally on Windows: `npx tauri build` |
| Release | Publish a release with tag `v<version>` in the GitHub web UI (or push the tag). `.github/workflows/release.yml` checks the tag against `src-tauri/tauri.conf.json` (`scripts/check-release-tag.mjs`), builds on Windows and attaches `quickbar-setup.exe` and `quickbar-portable.exe` |

CI (`.github/workflows/ci.yml`, on push to `main` and `epic/**`, pull requests, manual) has two jobs: `linux-gates` (lint, types, unit, coverage, coverage gate at 95, Playwright) and `windows-build`. No environment variables are required; configuration comes from the settings file.

## Architecture at a glance

Three layers, enforced by the rules in CLAUDE.md:

- **Core** (`crates/quickbar-core/src`): all logic, platform independent, unit tested and measured by coverage. It never calls Windows APIs, spawns processes or touches the real clipboard. It reaches the OS through traits and closures the shell supplies (`hotkey::Hotkeys`, the clocks passed to `ClipboardProvider` and `FileProvider`, `HiddenFn`).
- **Shell** (`src-tauri/src`): thin Tauri glue. Registers providers, exposes commands, owns the window, hotkey, tray and the background indexer threads. `platform/` holds the `#[cfg(windows)]` code, each file with a non-Windows fallback so Linux builds and tests run.
- **UI** (`ui/src`): renders what the backend returns and sends keys and selections back through one module, `ui/src/ipc.ts`.

**Provider trait** (`provider.rs`): `id() -> &'static str`, `search(&Query, &mut Vec<Candidate>)` and `lookup(id, best_query) -> Option<Candidate>` (default `None`; apps, files, system, quickbar commands, the clear clipboard command and the typed web address implement it). `search` runs on every keystroke, in memory only. A `Candidate` carries the `ResultItem`, an `Action`, an optional `alt_action`, the `Match` (tier + the matcher's own score), an `order` that breaks ties inside one provider, and the flags `fallback` (ranked below everything), `pinned` (ranked above everything), `confirm` (message that requires a second Enter) and `remember` (false keeps it out of frecency). `Arc<P>` implements `Provider`, so a background indexer can keep a handle to a provider the engine owns.

**Engine** (`engine.rs`): holds `Vec<Box<dyn Provider>>`, the `Settings`, the `Usage` store, the latest results by id and the pending confirm. `search(text)` collects every provider's candidates and sorts by: pinned, learned picks for this folded query, match tier, frecency weight, score, provider priority (`apps, commands, system, files, clipboard`, others after), the provider's `order`, title. It keeps `maxResults` ranked results and appends the fallbacks, and keeps only the latest started search's results for `execute`. An empty query returns the most-used items (recent), each resolved through its provider's `lookup` without any search. `execute(id, alt, now)` returns an `Outcome`: `Run { action, hide }`, `Confirm { message }` (a second execute of the same id within 5 s runs it) or `Unknown`. Reload settings keeps the bar open (`hide = false`).

**Matching** (`matcher.rs`, `text.rs`): `text::fold` lowercases and strips diacritics (Romanian included, plus `ß æ ø ł đ`). `Query` and `Target` are folded once; `score` returns a `Tier` (weakest to strongest: Fuzzy, Substring, Initials, WordPrefix, Prefix, Exact) and a score inside the tier.

**Frecency** (`frecency.rs`): `Usage` per item id, 7-day half-life, remembers which folded query picked an item, saved atomically to `usage.json` after each successful execute.

**Action flow:** the core returns an `Action` (`Launch`, `Open`, `Reveal`, `CopyText`, `System`, `Internal`). `os::command_for` maps `Launch`, `Reveal` and the system commands Lock, Restart, Shut down, Sign out to a Windows command line. The shell's `executor::perform` spawns that, or opens a path through the opener plugin, copies text through the clipboard plugin, runs Sleep and Empty Recycle Bin through `platform::power`, or performs an internal command (quit, open settings, reload settings, clear clipboard history).

## Providers

All registered in `src-tauri/src/providers.rs`. Result ids are prefixed per provider.

| Provider (`id`) | Matches | Data source | Windows-only parts |
| --- | --- | --- | --- |
| `apps` (`apps.rs`, `AppsProvider`) | App names; id `app:<folded name>`; Enter launches (shortcut file or `shell:AppsFolder`), alt action from the entry; the row carries the app's icon from the `IconStore` (`icons.rs`) when one is stored | In-memory index replaced atomically by a background thread: Start menu shortcuts (`.lnk`, `.url`, `.appref-ms`, uninstallers skipped) merged with `Get-StartApps` output (a shortcut wins on equal names); a failed refresh keeps the last good Store-app list | Indexer thread, PowerShell `Get-StartApps` (15 s timeout), Start menu roots from `ProgramData` and `APPDATA` (`platform/apps.rs`) |
| `commands` (`commands.rs`) | quickbar's own commands: `cmd:quit`, `cmd:settings`, `cmd:reload` | Static list | None |
| `system` (`system.rs`) | Lock, Sleep, Restart, Shut down, Sign out, Empty Recycle Bin, plus keywords (reboot, logout, trash, ...). All but Lock and Sleep ask for a second Enter (`confirm`) | Static table | Command lines (`os.rs`), `SetSuspendState`, `SHEmptyRecycleBinW` (`platform/power.rs`) |
| `files` (`files.rs`, `FileProvider`) | File and folder names under the roots; Enter opens, alt action reveals in Explorer. Within a tier, files modified in the last 7 days first, then shorter path; at most 1000 candidates per search | In-memory `FileIndex` built in the background (depth 12, `fileExcludes`, dot names, hidden entries and folder symlinks skipped, capped at `fileMaxEntries`), kept current by `notify` events applied in 500 ms batches, full rebuild when the watcher lost events (`files_watch.rs`) | Hidden attribute check (`platform/files.rs`); the watcher itself runs on every OS |
| `clipboard` (`clipboard.rs`, `ClipboardProvider`) | Only queries starting with `clip` or `clipboard` (optional filter after it); also the `Clear clipboard history` command | In-memory history, newest first, capacity `clipboardHistorySize`, texts up to 100 KB; result ids are keyed hashes, not digests of the text | Listener thread polling every 500 ms by clipboard sequence number, skipping content marked `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory` (`platform/clipboard.rs`). Elsewhere it polls with `arboard` |
| `calc` (`calc.rs`, `CalcProvider`) | Arithmetic: `+ - * / ^ %`, parentheses, `sqrt abs round floor ceil ln log sin cos tan`, `pi`, `e`, a leading `=`, `.` or `,` as decimal separator, nesting depth 64. Pinned first; Enter copies the value; not remembered | Computed per query | None |
| `web` (`web.rs`, `WebProvider`) | Every non-empty query as a fallback `Search <name> for "<text>"` (opened in the default browser through `Open`); also `web:open` when the text is a URL or a bare host such as `github.com` | `webSearchName` and `webSearchUrl` (`{query}` placeholder, percent-encoded) | None |

## Platform adapters

`src-tauri/src/platform` (modules declared in `mod.rs`). Each is `#[cfg(windows)]` with a fallback elsewhere unless noted.

| File | Role | Windows implementation | Elsewhere |
| --- | --- | --- | --- |
| `mod.rs` | `command(program)`: a `Command` that opens no console window | `CREATE_NO_WINDOW` | plain `Command` |
| `apps.rs` | Background app indexer: shortcuts at once, `Get-StartApps` next, refresh every 10 minutes; `run_with_timeout` helper | thread + PowerShell, emits `quickbar://index-updated` | does nothing |
| `clipboard.rs` | Provider registration, `clear_history`, 500 ms listener thread, the reader module `imp` | Win32 `GetClipboardSequenceNumber`, `OpenClipboard`, `CF_UNICODETEXT`; fails closed if the two exclusion formats cannot be registered | `arboard` polling |
| `files.rs` | `is_hidden(path)` | `FILE_ATTRIBUTE_HIDDEN` | always `false` |
| `icons.rs` | Icon thread: loads the disk cache, then per apps publish, and per window publish that brought a program not seen before (QB-20, by the program's exe path), asks the shell for missing icons (each pass) and refreshes stored ones once per start; hands bitmaps to the core (`IconWork`), which scales them to at most 64x64, encodes PNG and saves to `%LOCALAPPDATA%\dev.quickbar.app\icons\` | `IShellItemImageFactory::GetImage` (64x64, icon only) under a COM guard, `GetDIBits` | no icons (glyphs) |
| `power.rs` | `sleep()`, `empty_recycle_bin()` | `SetSuspendState`, `SHEmptyRecycleBinW` (an already empty bin is not an error) | `Err("Not supported on this system")` |
| `shell.rs` | `on_page_load` (sets `data-effects="on"` on `<html>` once a backdrop is active), `apply_window_effect` (Mica on Windows 11, acrylic on Windows 10, chosen by `core::shell::window_effect_for` from the build number read with `reg query`), `notify` (balloon through PowerShell) | as described | no-ops |

Other shell files are not adapters: `files_watch.rs` (file indexer thread over `notify`), `tray.rs`, `window.rs`, `executor.rs`, `commands.rs`, `providers.rs`.

## Tauri commands and events

Registered in `src-tauri/src/lib.rs` (`generate_handler!`); the UI side is `ui/src/ipc.ts` (`Backend` interface, `tauriBackend`, `createDemoBackend`). The JSON shapes of `ResultItem`, `Kind` and `Action` (`item.rs`, camelCase, `Action` tagged by `type`) are the contract with `ipc.ts`.

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `search` | `query` | `ResultItem[]` | `engine.search`; `#[tauri::command(async)]`, off the main thread |
| `execute` | `id`, `alt` | `{ status: "done" \| "confirm" \| "error", message, keepOpen }` | `#[tauri::command(async)]`; saves `usage.json` after a success; a failure is logged through `clipboard::execute_log_line` (never the raw id of a clipboard item) |
| `hide_window` | none | none | hides the main window |
| `resize_window` | `height` | none | the UI reports the panel height (input + up to 8 rows + footer + chrome); the width is kept |
| `core_version` | none | `String` | registered, not called by the UI |

| Event (backend to UI) | Emitted when | UI reaction |
| --- | --- | --- |
| `quickbar://shown` | `window::show` | resets query and selection, focuses the input, searches (an empty query lists recent items) |
| `quickbar://index-updated` | apps or files index published, new clipboard text pushed | re-runs the current query, keeping the selected row; skipped while the bar is hidden |
| `quickbar://hidden` | every hide (blur, Esc, Alt+F4, hotkey, after a run) | stops re-running on index updates until the next show |

UI behavior in `ui/src/app.ts` (`mountApp`): combobox and listbox ARIA, latest response wins, activations ignored while a run is in flight, after a run that hid the window, and for 600 ms after a confirm question, so a double tap never confirms. The footer shows messages and key hints.

## Cross-cutting

- **Single instance:** `tauri-plugin-single-instance`; a second launch calls `window::show`.
- **Window** (`window.rs`, `tauri.conf.json`): label `main`, 720 wide, borderless, transparent, always on top, skip taskbar, created hidden and never destroyed. A close request is intercepted and hides it. Focus loss hides it when `hideOnBlur`. Placement: horizontally centered, one quarter down the work area of the monitor under the cursor. The hotkey toggles it. The content security policy limits sources to `'self'`.
- **Hotkey:** `core::hotkey` decides, the shell implements `Hotkeys`. `start` registers the configured hotkey and falls back to the default `Alt+Space`. `set` (settings reload) registers the new one before dropping the old, so a bad value keeps the old one working. The registered hotkey is kept in `AppState.hotkey`.
- **Tray** (`tray.rs`): icon with tooltip `quickbar (<hotkey>)`; left click opens the bar; menu: Open quickbar, Launch at login (checkbox), Open settings, Quit. If the hotkey is not registered at startup a balloon notification says why (in use or invalid).
- **Autostart:** `tauri-plugin-autostart`, applied at startup from `launchAtLogin` and by the tray checkbox, which writes the key back to the settings file (and rolls both back on failure) while keeping unknown keys.
- **Settings file:** `settings.json` in the app config dir (`%APPDATA%\dev.quickbar.app\` on Windows), written with defaults when missing. Every key optional, unknown keys ignored, a byte order mark tolerated, an invalid file gives the defaults plus a log warning. Read at startup and by the `Reload quickbar settings` command, which re-applies `hotkey`, `maxResults` and `hideOnBlur`; the other keys take effect at the next start.

  | Key | Default | Used for |
  | --- | --- | --- |
  | `hotkey` | `Alt+Space` | global shortcut |
  | `maxResults` | `8` | ranked results kept (fallbacks come on top of it) |
  | `webSearchName` | `Google` | label of the web fallback |
  | `webSearchUrl` | `https://www.google.com/search?q={query}` | search URL template |
  | `fileRoots` | `[]` | roots to index; empty means Desktop, Documents, Downloads |
  | `fileExcludes` | `node_modules`, `.git`, `$RECYCLE.BIN`, `AppData`, `.cache` | names skipped at any depth |
  | `fileMaxEntries` | `200000` | index size cap |
  | `clipboardHistorySize` | `50` | history capacity |
  | `launchAtLogin` | `true` | autostart |
  | `hideOnBlur` | `true` | hide when the window loses focus |

- **Usage file:** `usage.json` in the app data dir (frecency), written through a temporary file; a corrupt file gives an empty store plus a warning.
- **Logging:** `tauri-plugin-log` at level Info through the `log` crate; failures in glue code are logged as warnings and never block the bar.
- **Privacy:** clipboard text lives only in memory and never reaches disk or a log line. `Debug` of the history and provider prints counts, never a text; clipboard result ids are keyed hashes; execute failures are logged through `execute_log_line`; content that password managers mark as excluded is skipped (fails closed). Nothing leaves the machine except a web search the user runs. File names stay in the local in-memory index.
- **Background work:** the apps indexer (refresh every 10 minutes), the icon thread, the file indexer and watcher, and the clipboard listener are threads started at launch. A keystroke never waits for them.
- **Failure behavior:** a vanished result gives "That result is gone. Search again."; a failed process start, open or copy gives a footer message; unsupported system commands off Windows give "Not supported on this system".

## Conventions

- Logic belongs in the core with unit tests; the shell has no branching business logic and is excluded from coverage. A decision the shell only carries out still lives in the core (`os.rs`, `shell.rs`, `hotkey.rs`, `settings.rs` helpers).
- One provider is one file in the core plus one registration line in `providers.rs`; its background indexer, if any, lives in the shell.
- Every Windows-only function has a `#[cfg(not(windows))]` fallback; no POSIX-only APIs in the core.
- Coverage: diff minimum 95, global target 95, baseline never lowered; `ui/src/main.ts` and `*.test.ts` excluded.
- UI copy is English; no em dashes and no emoji in text, copy or docs.
- Full rules and gates: [CLAUDE.md](CLAUDE.md).

## Where things live

| Path | Content |
| --- | --- |
| `crates/quickbar-core/src` | engine, providers, matcher, frecency, settings, hotkey logic, action to command mapping, icon store and PNG encoding (`icons.rs`) |
| `src-tauri/src` | `lib.rs` (entry, `AppState`, plugins, command registration), `main.rs`, `commands.rs`, `executor.rs`, `providers.rs`, `files_watch.rs`, `tray.rs`, `window.rs` |
| `src-tauri/src/platform` | Windows adapters |
| `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` | window, CSP, bundle (nsis); capability `core:default` for window `main` |
| `ui/index.html`, `ui/src` | UI: `main.ts` entry, `app.ts` launcher, `ipc.ts` backend and demo backend, `style.css` |
| `e2e` | Playwright specs (launcher, clipboard, keys, QB-1 rounds, window effects, smoke) against the demo backend |
| `scripts/coverage.sh` | merged coverage report |
| `scripts/check-release-tag.mjs` | release tag check against the app version (with its test) |
| `.github/workflows/ci.yml`, `.github/workflows/release.yml` | Linux gates and Windows build; release build and upload for `v*` tags |
| `specs/todo`, `specs/done` | per-story specs (QB-1 to QB-16 done) |
| `docs/design`, `docs/manual-test.md` | epic design, manual test script for Windows |
| `.claude/skills-pack` | installed skills pack and its binding `bindings/PROJECT.md` |
