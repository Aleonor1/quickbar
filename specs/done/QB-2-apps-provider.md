---
id: QB-2
title: Apps provider
status: Done
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/providers.rs, src-tauri/src/lib.rs, crates/quickbar-core/src/lib.rs, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-2 Apps provider

Design: `docs/design/EPIC-1-quickbar-v1.md` (Integrations, Decision 6).

## Summary

Installed apps are searchable: desktop apps from the Start menu shortcut folders at once, and every Start menu app including Microsoft Store apps from `Get-StartApps` a moment later, merged without duplicates.

## User Story

As a user, I type part of an app's name and its first result launches it, whether it is a classic program or a Store app.

## Scope

**In:**
- Core module `apps`: `AppEntry { id, name, launch: AppLaunch, source }`, `AppLaunch::Shortcut(path)` or `AppLaunch::AppsFolder(app_id)`; `scan_shortcuts(roots: &[PathBuf]) -> Vec<AppEntry>` (recursive, `.lnk`, `.url`, `.appref-ms`; name = file stem; skips names that look like uninstallers: "uninstall", "uninst", "remove", case and diacritics folded); `parse_start_apps(json: &str) -> Vec<AppEntry>` for the output of `Get-StartApps | ConvertTo-Json -Compress` (single object or array; entries without Name or AppID skipped); `merge(shortcuts, start_apps)` deduplicating by folded name (the shortcut wins, since it launches the same app and keeps the file target); `AppsProvider` implementing `Provider` with an `RwLock`-held index of precomputed `Target`s, `replace(entries)` for background updates.
- Ids: `app:<folded name>`, stable across refreshes so frecency carries over.
- Actions: Shortcut -> `Action::Open { target: <lnk path> }`, alternate `Action::Reveal`; AppsFolder -> `Action::Launch { program: "explorer.exe", args: ["shell:AppsFolder\\<AppID>"] }`, no alternate. Subtitle: "Application".
- Shell `platform/apps.rs` (Windows): roots `%ProgramData%\Microsoft\Windows\Start Menu\Programs` and `%AppData%\Microsoft\Windows\Start Menu\Programs`; background thread at startup: shortcut scan, publish, then run `powershell.exe -NoProfile -NonInteractive -Command "Get-StartApps | ConvertTo-Json -Compress"` with `CREATE_NO_WINDOW` and a 15 s timeout, merge, publish; refresh every 10 minutes; emit `quickbar://index-updated` after each publish. Non-Windows: no-op.
- One line in `providers.rs`, one line in `lib.rs` setup.

**Out:** icons (Later), apps outside the Start menu, pinning.

## Acceptance Criteria

1. `scan_shortcuts` over a temporary tree with `A.lnk`, `sub/B.url`, `C.appref-ms`, `notes.txt`, `Uninstall A.lnk` returns exactly A, B, C with their paths.
2. `parse_start_apps` handles a recorded array, a single object, an empty string, and invalid JSON (the last two return an empty list, no panic).
3. `merge` keeps one entry per folded name, preferring the shortcut, and keeps Store-only apps from `Get-StartApps`.
4. Searching "chr" over ["Google Chrome", "Chrome Remote Desktop", "Character Map"] returns "Chrome Remote Desktop" first (Prefix beats WordPrefix) and "Character Map" last (Fuzzy); after one execute of "Google Chrome" for "chr", it ranks first for "chr".
5. Executing a Store app candidate yields `Launch { program: "explorer.exe", args: ["shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"] }` for that AppID.
6. `replace` swaps the index atomically: a search running during a replace sees either the old or the new list, never a mix or a panic (test with threads).
7. Windows code compiles clean under `cargo clippy --target x86_64-pc-windows-gnu -D warnings`; `docs/manual-test.md` gains the apps checks (classic app, Store app, newly installed app appears within 10 minutes).
8. Gates and test quality gate green.

## Delivery log

- impl-QB-2: In Progress, branch story/QB-2-apps-provider, built on story/QB-1-foundation (early start, QB-1 pull request #1 not yet merged).
- impl-QB-2: In Review, pull request opened against epic/EPIC-1-quickbar-v1 (QB-1 and QB-3 merged into the branch).
- 2026-12-13 qa-QB-2: REVISE at 5a7aba90 (criteria 1-6 and 8 PASS, 7 clippy PASS and Windows runtime NOT VERIFIABLE; F1 Major, F2 Minor)
- 2026-12-13 review-QB-2: REVISE @ 5a7aba9 (F1, F2 Major; F3 Minor)
- impl-QB-2: round 1 fixes: kept Get-StartApps list across refreshes (AppsIndexer in core), uninstaller filter on Get-StartApps rows, diacritic and upper-case extension scan cases.
- 2026-12-13 qa-QB-2: PASS at b991d191 (criteria 1-6 and 8 PASS, 7 clippy PASS; Windows runtime NOT VERIFIABLE here, covered by docs/manual-test.md QB-2 checks 1-8; F1 and F2 fixed and proven red by mutation)
- 2026-12-13 review-QB-2: PASS @ b991d19 (F1, F2, F3 fixed and mutation-verified; M1 Minor test gap open, does not gate).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 74ba512 (PR #6, qa and review PASS on b991d19; coverage gate re-run PASS, diff lines 411/411). Done.
