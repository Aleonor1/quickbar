---
id: QB-22
title: quickbar updates itself from GitHub Releases
status: Done
effort: HIGH
epic: EPIC-2
depends_on: []
shared_files: [crates/quickbar-core/src/lib.rs, crates/quickbar-core/src/item.rs, crates/quickbar-core/src/engine.rs, crates/quickbar-core/src/commands.rs, crates/quickbar-core/src/settings.rs, crates/quickbar-core/Cargo.toml, Cargo.lock, src-tauri/src/lib.rs, src-tauri/src/executor.rs, src-tauri/src/tray.rs, src-tauri/src/platform/mod.rs, src-tauri/src/platform/shell.rs, src-tauri/Cargo.toml, ui/src/ipc.ts, CLAUDE.md, README.md, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: large, qa: standard, ui: small, review: large}
---

# QB-22 quickbar updates itself from GitHub Releases

Design: `docs/design/EPIC-2-quickbar-v2.md` (J12, Decisions 18 to 24, Core API `update`, Shell `platform/update.rs`, Integrations, Non-functional Security). The human chose "Actualizare automata": quickbar checks GitHub for a newer version and updates itself.

Decision 18 was answered at the EPIC-2 checkpoint (2026-12-16): the human chose "Updater propriu (Recommended)", the answer this spec is written for.

## Summary

quickbar checks the GitHub Releases of `Aleonor1/quickbar` a minute after it starts and then once a day. When a newer stable version exists, it downloads `quickbar-setup.exe`, checks that its SHA-256 equals the digest GitHub reports, and, while the bar is hidden, runs the installer silently; the installer closes quickbar, installs over it, and starts it again, and a notification says which version is now running. A "Check for quickbar updates" command and a tray item check on demand. A portable copy is only told that a new version exists.

## User Story

As a user, I always run the newest quickbar without downloading installers or clicking through SmartScreen again.

## Scope

**In:**
- Core `update` (new module, no I/O; everything below is unit tested):
  - Constants: the API URL `https://api.github.com/repos/Aleonor1/quickbar/releases/latest`, the download prefix `https://github.com/Aleonor1/quickbar/releases/download/`, the asset name `quickbar-setup.exe`, the size cap 200 MB.
  - `Version::parse` accepts `v0.3.1` and `0.3.1` (three numbers, nothing else) and orders versions numerically.
  - `Release::parse(json)` reads `tag_name`, `draft`, `prerelease`, and from `assets` the one named `quickbar-setup.exe`: `browser_download_url`, `size`, `digest` (`sha256:<64 hex>`, nullable).
  - `decide(current, &release, installed, skipped) -> Decision`: `UpToDate` when the release is not strictly newer, is a draft or prerelease, or its tag does not parse; `Unverifiable { version }` when the asset is missing, its digest is null or not SHA-256, its URL is not under the download prefix, or its size is over the cap; `NotifyPortable { version }` when not installed; `Install { version, url, size, sha256 }` otherwise; a version in `skipped` (digest mismatch earlier in this process) gives `UpToDate`.
  - `trait Http { fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String>; }` and `Updater` with `check(&Http, ...) -> Result<Decision, String>` and `download(&Http, &Install) -> Result<Vec<u8>, String>` that rejects a length different from `size` and a SHA-256 different from the digest (`sha2` crate), adding the version to `skipped` on a mismatch.
  - `installer_args(current)` = `/S /UPDATE /R /ARGS --updated-from=<current>`; `updated_from(args) -> Option<Version>`.
  - `Schedule`: due 60 s after start, then 24 h after the last attempt, evaluated by the caller every hour.
  - The texts: "quickbar <v> is up to date.", "quickbar <new> is available. It installs when the bar closes.", "quickbar <new> is available. This copy is portable: get the new one from the Releases page.", "quickbar <new> could not be verified, so it was not installed.", "Could not check for updates: <reason>.", "Updates are off in development builds.", and the notification "quickbar was updated to <v>."
- Core `item` and `commands`: `InternalCommand::CheckForUpdates` (`"checkForUpdates"`); the commands provider lists "Check for quickbar updates" (id `cmd:update`, subtitle `quickbar <current version>`), found by `update`, `updates`, `check for`, and by `lookup` for the recent list.
- Core `engine`: executing `CheckForUpdates` keeps the bar open (`hide: false`), like reloading settings, so the footer shows the answer.
- Core `settings`: `autoUpdate` (bool, default true), read at start. With `false` there is no automatic check; the command still checks and installs, because the user asked.
- Shell `platform/update.rs` (`cfg(windows)`; elsewhere the command answers "Not supported on this system" and no thread starts):
  - `Http` over `ureq` 3 as a Windows-only dependency with native TLS (SChannel, Windows certificate store), https only, User-Agent `quickbar/<version>`, `Accept: application/vnd.github+json` for the API, connect timeout 10 s, read timeout 120 s, the byte cap enforced while reading.
  - The updater thread: evaluates the schedule every hour when `autoUpdate` is on; on `Install` downloads and verifies, writes the file to `%LOCALAPPDATA%\dev.quickbar.app\update\quickbar-setup-<version>.exe` (was `%TEMP%\quickbar-update\`; see the Delivery log, R2-1), waits until the bar is hidden (checks every 30 s), starts it with `installer_args` through `ShellExecuteW` (as the Tauri updater does) and quits quickbar the way the Quit command does. A start failure is logged and quickbar keeps running.
  - Installed versus portable: an `uninstall.exe` next to the running exe means installed.
  - At startup: delete `%LOCALAPPDATA%\dev.quickbar.app\update\`; when the arguments carry `--updated-from`, show the notification. Debug builds never check automatically and the command says updates are off.
  - Logging: versions, URLs and errors only.
- Shell `executor.rs`: `CheckForUpdates` asks the updater thread and waits at most 10 s for the answer text. `tray.rs`: a "Check for updates" item that runs the same check and shows the answer as a notification. `platform/shell.rs`: `notify` gains an information icon for these messages (the hotkey warning keeps its warning icon).
- Demo backend: the command row; executing it returns `done` with "quickbar 0.3.0 is up to date." and `keepOpen: true`.
- Docs: CLAUDE.md rule 6 becomes "**Privacy.** Clipboard history stays in memory only and skips content password managers mark as excluded. Nothing leaves the machine except the web search the user asks for and the update check against GitHub Releases (the request carries only quickbar's version), which `autoUpdate: false` turns off."; README (Install: later versions arrive by themselves; Tray and settings: `autoUpdate`, the command, the tray item; the privacy sentence); `docs/manual-test.md` section "QB-22 Automatic updates"; CHANGELOG line.

**Out:** signature verification with a separate key (Decision 18 alternative), update channels or prereleases, downgrades, delta updates, proxies that need credentials, updating the portable exe in place, a progress window, release notes inside the bar, changes to `release.yml` (the asset name and GitHub's automatic digest already serve the updater).

## Acceptance Criteria

1. Version tests: `v0.3.1` and `0.3.1` parse equal; `0.10.0 > 0.9.9`; `v1.2`, `v1.2.3-beta`, `1.2.3.4`, `x1.2.3` and an empty string do not parse.
2. Release tests on a recorded `releases/latest` response (committed as a fixture with every field GitHub sends): the asset, URL, size and digest are read; a response with `digest: null`, without `quickbar-setup.exe`, with another algorithm (`sha512:`), with `prerelease: true` or `draft: true`, and malformed JSON each give the decision or error the scope names.
3. Decision table test covering every row of the scope: newer and installed gives `Install`; equal and older give `UpToDate`; newer and portable gives `NotifyPortable`; wrong URL prefix (another repository or host), size over the cap, and missing digest give `Unverifiable`; a skipped version gives `UpToDate`.
4. Flow tests with a fake `Http`: `check` requests exactly the API URL; `download` requests exactly the asset URL with the cap; a body one byte short, one byte long, or with one byte changed is rejected and (for the digest) the version is skipped for the rest of the process; a correct body is returned; an `Http` error becomes "Could not check for updates: <reason>.".
5. `installer_args` and `updated_from` round-trip (`--updated-from=0.3.0` gives 0.3.0; other arguments give `None`); schedule tests: not due before 60 s, due at 60 s, not due again before 24 h, due after; every user-visible text matches the scope exactly.
6. Commands and engine tests: `update` and `check for` list "Check for quickbar updates" with the version subtitle; executing it returns `Run { Internal { CheckForUpdates }, hide: false }`; `lookup("cmd:update")` returns it; `autoUpdate` defaults to true and reads false.
7. Windows CI: Windows-target clippy clean with `ureq`; a `cfg(windows)` test writes a verified body to a temporary update folder and builds the installer command line without running it, and the startup cleanup removes that folder; an `#[ignore]` test (run by hand) checks the live API answer of this repository parses.
8. Security review points, each checked in the pull request: no update without a matching SHA-256; no URL outside the two constants; https only, redirects included; no downgrade or prerelease; nothing installs while the bar is visible; no personal data in the request or the log; the temporary file is the one verified.
9. Vitest and Playwright (demo backend): the command row is listed for `update`; Enter shows "quickbar 0.3.0 is up to date." in the footer and the bar stays open; axe clean.
10. Manual-test rows (Windows): after `v0.3.0` is published, the command says "quickbar 0.3.0 is up to date."; with the network off it shows the "Could not check" message; the portable exe says it is portable when a newer release exists; at the first later release (or with a build whose version is lowered on purpose), within a minute of start or on the command, the update downloads, installs only after the bar is hidden, quickbar restarts by itself, the notification names the new version, settings, usage and the tray autostart entry are kept, and SmartScreen does not ask; `autoUpdate: false` plus restart makes no automatic check (the log shows none).
11. CLAUDE.md rule 6, README, manual-test and CHANGELOG updated as the scope says.
12. Gates and the test quality gate green (diff coverage at least 95%, baseline kept).

## UI Notes

The command is an ordinary command row with the `>` glyph; its answer appears in the footer like "Settings reloaded". The tray item sits above "Quit".

## Hand-over

- After the epic merges into main: publish release `v0.3.0` from main in the GitHub web UI and install it once by hand; later releases arrive by themselves.
- Keep two-factor sign-in on for the GitHub account: it protects every installed copy's updates.

## Delivery log

* 2026-12-16 impl-QB-22: pull request #22 opened against epic/EPIC-2-quickbar-v2 (head e11c0be; Windows CI run 49752302127 green on it). Status moved to In Review (To Do through In Progress in one step; standing approval from Aleonor1 covers the routine write).
* 2026-12-16 impl-QB-22: review round 1 at e9321b2 (REVISE, 1 Major and 4 Minors; QA PASS, UI PASS) fixed after merging the epic with QB-18 (5ac917d): the demo matches whole words (75fa815); in 8fcd79e the installer folder is made afresh and the installer is checked again through a read-only-share handle held until ShellExecuteW returns, the API answer is accepted only from api.github.com, 120 s is a per-read timeout, a build whose version is not three numbers starts no updater, and the updated-from argument is read from args_os(). Windows CI run 49758108114 green on 8fcd79e. Threads #1 to #5 answered and resolved. The epic merged again with QB-19 (7973b09).
* 2026-12-16 impl-QB-22: coordinator-approved deviation (review round 2, R2-1, Major): the downloaded installer moves from `%TEMP%\quickbar-update\` to `%LOCALAPPDATA%\dev.quickbar.app\update\` (Tauri's `app_local_data_dir` plus `update`). A shared TEMP let another account replace the folder with a junction between the check and the start; only this user can write in the local data folder, and it is not the install folder `%LOCALAPPDATA%\quickbar`. The fresh folder, `create_new`, the read-only-share handle, the second length and SHA-256 check and the held handle stay. Nothing in %TEMP% is removed (no release ever wrote `%TEMP%\quickbar-update\`).
* 2026-12-16 coordinator: round 3 QA PASS, UI PASS, review PASS at a3e69d7 (Windows CI run 49763955794 green on a3e69d7: shell 27 passed 1 ignored, core 316); merged into epic/EPIC-2-quickbar-v2 as e7fba87 (local PR #22). One QA Minor (create the parent of the update folder) goes to the epic polish story. Manual rows "QB-22 Automatic updates" stay open for the Windows hand-over after v0.3.0 is published.
