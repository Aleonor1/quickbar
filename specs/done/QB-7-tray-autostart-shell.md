---
id: QB-7
title: Tray, launch at login, single instance, window effects
status: Done
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/lib.rs, src-tauri/Cargo.toml, src-tauri/tauri.conf.json, src-tauri/capabilities/default.json, crates/quickbar-core/src/lib.rs, docs/manual-test.md, README.md, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-7 Tray, launch at login, single instance, window effects

Design: `docs/design/EPIC-1-quickbar-v1.md` (Scope In, Rollout).

## Summary

quickbar behaves like a resident Windows utility: one instance only, a tray icon with a menu, it starts with Windows when enabled, and the bar has the native blurred look.

## User Story

As a user, quickbar is always there after I log in, never runs twice, and I can reach its settings or quit it from the tray.

## Scope

**In:**
- Single instance (tauri-plugin-single-instance, registered first): a second launch shows the existing bar and exits.
- Tray icon (Tauri tray API) with the app icon, tooltip "quickbar (Alt+Space)" built from the configured hotkey, menu: "Open quickbar", "Launch at login" (check item), "Open settings", "Quit". Left click opens the bar.
- Launch at login (tauri-plugin-autostart): on startup, make the OS state match `settings.launchAtLogin`; toggling the tray item flips the OS state and writes the new value to `settings.json` (preserving the other keys).
- Core: `settings::with_launch_at_login(json_text, bool) -> String` that updates that one key in an existing settings document and keeps every other key and unknown keys (pure, tested), and `tray_tooltip(hotkey) -> String`.
- Window effects: `windowEffects` acrylic on Windows 10, mica on Windows 11 through the config or the window API, with the CSS panel background made translucent when effects are active; falls back to the opaque panel elsewhere.
- Hotkey registration failure (taken by another app): a log line and a tray notification balloon text "Alt+Space is in use by another app. Change it in settings." (Windows only), the app keeps running (tray still works).
- `docs/manual-test.md` gains the tray, autostart, second instance, effects, and hotkey-conflict checks; `README.md` documents the tray menu and settings file location.

**Out:** settings window, auto-update, themes.

## Acceptance Criteria

1. `with_launch_at_login` on `{"maxResults":5,"custom":1}` with `false` returns a document with `"launchAtLogin": false`, `"maxResults": 5`, and `"custom": 1`; on invalid JSON it returns a fresh default document with the value set.
2. `tray_tooltip("Alt+Space")` = "quickbar (Alt+Space)".
3. The shell registers single instance before other plugins, the tray with the four items, and autostart synced to the setting at startup (verified by review on the code and by the manual checklist; QA checks the code paths and the Windows build).
4. Toggling "Launch at login" calls the autostart plugin and saves `settings.json` through `with_launch_at_login`.
5. A failed hotkey registration does not crash the app (the error path is a log and a notification).
6. Windows target clippy clean; `docs/manual-test.md` and `README.md` updated.
7. Gates and test quality gate green.

## Delivery log

- 2026-12-13 impl-QB-7: In Progress on branch `story/QB-7-tray-autostart-shell` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-7: In Review, local pull request #2 (`story/QB-7-tray-autostart-shell` into `epic/EPIC-1-quickbar-v1`), gates green on 1f0ff4f (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-7: REVISE on 76ae835. Core mutation proof 11 of 12 red (one survivor, F2); Windows clippy clean; hygiene PASS; Windows-only behaviour NOT VERIFIABLE here (manual-test rows 1 to 15). Findings F1 to F3, all Minor.
- 2026-12-13 impl-QB-7: review round 1 fixed (tooltip fallback, invalid-hotkey notice, mutant-proof test, OS revert on save failure, tooltip refresh on reload, key order kept).
- 2026-12-13 qa-QB-7: PASS on 815fbb9. F1 to F3 fixed and re-proved (F2 mutant now red, 4 delta mutants red); Windows-only behaviour NOT VERIFIABLE here (manual-test rows 1 to 18).
- 2026-12-13 review-QB-7: PASS on 815fbb9 (round 1 findings fixed, 5 delta mutants red, Windows-target clippy clean); Windows-only behaviour NOT VERIFIABLE here (manual-test QB-7 rows 1 to 18).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 7020494 (PR #2, qa and review PASS on 815fbb9; coverage gate re-run PASS, diff lines 114/114). Done.
