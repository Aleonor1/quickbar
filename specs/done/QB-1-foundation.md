---
id: QB-1
title: "Foundation: engine, matching, ranking, resident window, search UI"
status: Done
effort: LARGE
epic: EPIC-1
depends_on: []
shared_files: [src-tauri/src/providers.rs, crates/quickbar-core/src/lib.rs, src-tauri/Cargo.toml, CHANGELOG.md]
track: full
models: {implementer: large, qa: standard, ui: small, review: large}
---

# QB-1 Foundation: engine, matching, ranking, resident window, search UI

Design: `docs/design/EPIC-1-quickbar-v1.md` (sections Core API, Shell, UI). This story builds every contract the provider stories (QB-2 to QB-7) plug into, plus one working provider (quickbar's own commands) so the whole path from keystroke to action works end to end.

## Summary

A resident Tauri app whose hidden window appears on Alt+Space with a focused search box. Typing searches an in-memory engine in Rust that ranks candidates from providers by match tier, learned usage, and score. Enter runs the selected result. The UI also runs in a plain browser with a demo backend.

## User Story

As a Windows user, I press Alt+Space, type a few letters, and press Enter to run what I meant, without waiting for anything to load.

## Scope

**In:**
- `quickbar-core` modules `text`, `matcher`, `item`, `provider`, `frecency`, `engine`, `settings`, `os` exactly as the design's Core API table defines them, with `pub mod` lines in `lib.rs` (keep one line per module; later stories append theirs).
- A `commands` provider in the core with two items: "Quit quickbar" (`cmd:quit`, `Action::Internal { Quit }`) and "Open quickbar settings" (`cmd:settings`, `Action::Internal { OpenSettings }`), plus "Reload quickbar settings" (`cmd:reload`, `Action::Internal { ReloadSettings }`).
- `InternalCommand` enum: `Quit`, `OpenSettings`, `ReloadSettings`, `ClearClipboardHistory` (the last is handled by QB-6; until then the shell treats it as a no-op).
- `SystemCommand` enum declared here with the variants `Lock, Sleep, Restart, ShutDown, SignOut, EmptyRecycleBin` and their `os::command_for` mapping (pure data); QB-4 adds the provider that lists them.
- Shell: `lib.rs`, `commands.rs`, `window.rs`, `executor.rs`, `providers.rs`, `platform/mod.rs`, state holding `Arc<Engine>`, settings and usage paths from Tauri's path resolver, global shortcut from `settings.hotkey` (tauri-plugin-global-shortcut), window starts hidden and is shown, focused, and positioned per the design; hides on Esc (from the UI), on blur when `hideOnBlur`, and on the hotkey when visible. Emits `quickbar://shown` on every show.
- `executor.rs`: runs `Action::Launch` and system commands through `os::command_for` with `std::process::Command` (`CREATE_NO_WINDOW` on Windows), `Open` through tauri-plugin-opener, `CopyText` through the clipboard (tauri-plugin-clipboard-manager), `Internal` commands. Records usage on success and saves `usage.json`.
- UI: `ipc.ts` (`Backend` interface, Tauri and demo implementations, chooser), `app.ts` controller and rendering, `style.css`, kind glyphs. Behaviour per the design's UI section.
- Settings file created with defaults on first run; invalid JSON keeps defaults and logs a warning.
- `docs/manual-test.md` with the Windows-only checks for this story (hotkey, show and hide, focus, blur, quit).

**Out:** apps, files, calculator, web, system list, clipboard providers (QB-2 to QB-6); tray, autostart, single instance, window effects (QB-7); icons from executables (Later).

## Acceptance Criteria

1. `text::fold("Școală ȚARĂ Ăă îÎ âÂ şţ")` returns `"scoala tara aa ii aa st"`; `fold` lowercases and strips combining marks for any Latin text (`"Résumé"` -> `"resume"`).
2. `matcher::score` returns tiers in this order for the target "Visual Studio Code": query "visual studio code" -> Exact; "vis" -> Prefix; "stu" -> WordPrefix; "vsc" -> Initials; "dio" -> Substring; "vsco" -> Fuzzy (subsequence); "xyz" -> None. Matching is diacritics-insensitive in both directions ("scoala" matches "Școala", "școala" matches "Scoala").
3. Within a tier, an earlier and more contiguous match scores higher, and a shorter target scores higher than a longer one with the same match.
4. `Engine::search` orders results: pinned first, then learned items (picked before for this same folded query, most picks first), then by tier, then frecency weight, then score, then provider priority, then title; fallback candidates come last whatever their tier; at most `maxResults` non-fallback results are returned. Proven by unit tests with fake providers.
5. Frecency: after one `execute` of an item for query "ch", that item ranks first for "ch" even over an item with a better tier; for a different query it keeps its tier position but wins ties within its tier by frecency weight. Usage survives a save and load round trip; a missing or corrupt `usage.json` yields an empty store and no panic. Weight halves after 7 days without use.
6. An empty query returns up to `maxResults` most-used items ("recent"), and nothing when there is no usage yet.
7. `execute` of a candidate with `confirm` returns `Confirm { message }` first, and `Run` when executed again within 5 seconds; after 5 seconds it asks again. `execute` of an unknown id returns `Unknown`.
8. `Settings::load` returns defaults for a missing file, defaults plus a warning for invalid JSON, and merges a partial file over defaults (e.g. only `"maxResults": 5`).
9. `os::command_for` maps: `Launch { program, args }` to itself; `Reveal { path }` to `explorer.exe /select,<path>`; `System { Lock }` to `rundll32.exe user32.dll,LockWorkStation`; `Restart` to `shutdown.exe /r /t 0`; `ShutDown` to `shutdown.exe /s /t 0`; `SignOut` to `shutdown.exe /l`; `Sleep` and `EmptyRecycleBin` to `None` (performed by a Windows API adapter in QB-4); `Open`, `CopyText`, `Internal` to `None` (handled by the shell).
10. Typing "quit" lists "Quit quickbar"; selecting it with Enter exits the app (manual on Windows; in the demo backend the call is recorded).
11. UI: Up and Down move the selection and wrap; Enter calls `execute(id, false)`; Shift+Enter and Ctrl+Enter call `execute(id, true)`; hover selects, click executes; Esc clears a non-empty query, and on an empty query calls `hide`. On `quickbar://shown` the input is cleared, focused, and the recent list is requested.
12. UI states: empty query with no recent items shows "Type to search apps, files, and commands"; a query with no results shows "No results"; a `confirm` status shows its message in the footer and keeps the window open; an `error` status shows its message in the footer; a `done` status with `keepOpen: false` calls `hide`.
13. UI ignores a response older than the latest request (sequence numbers), proven by a unit test that resolves two searches out of order.
14. UI requests a window height that fits the input, the visible rows (at most 8 rows, then the list scrolls), and the footer, after every render.
15. Accessibility: the list has `role="listbox"`, rows `role="option"` with `aria-selected`, the input has `aria-activedescendant` pointing at the selected row; axe finds no serious or critical issue on the demo screens.
16. In a plain browser (no Tauri), the app uses the demo backend; its sample data includes at least one item of every `Kind`, one item with a `confirm`, and one with an alternate action.
17. Gates green on Linux, `cargo clippy --workspace --target x86_64-pc-windows-gnu -- -D warnings` clean, test quality gate met (diff coverage at least 95%).

## Technical Notes

- Crates: `serde` (derive), `serde_json`, `unicode-normalization` in the core; `tauri-plugin-global-shortcut`, `tauri-plugin-opener`, `tauri-plugin-clipboard-manager`, `log` + `tauri-plugin-log` (file log in the app log dir) in the shell. Pin major versions to Tauri 2 (`"2"`), never the 3.0 alphas.
- Core time: pass `now` (unix seconds) into functions that need it; never read the clock inside the core, so tests are deterministic.
- Keep `providers.rs` as a list: `engine.add_provider(Box::new(...));` one line per provider, so QB-2 to QB-6 each add one line without conflicts. Indexing providers start their background thread from a function they own (`start_<name>_indexer(app, provider)`), called from one line in `lib.rs` setup.
- Provide `Engine::search` latency headroom: precompute `Target`s when items are indexed, not per keystroke.
- The capability file must allow the window and event APIs the UI uses (`core:window:allow-hide`, `core:window:allow-set-size`, `core:event:default`), and the plugins' permissions.
- `executor.rs` and `window.rs` hold no decision logic: decisions (what to run, whether to hide, confirm flow) come from the core's `Outcome`.

## UI Notes

Panel: 12 px radius, 1 px border, soft shadow, background follows `prefers-color-scheme`. Input: 20 px text, no border, placeholder "Search apps, files, and commands". Rows: 48 px, glyph (24 px) by kind, title (15 px), subtitle (12 px, muted, ellipsis), selected row tinted with the accent color. Footer: 28 px, muted 12 px text: hint by default, message when present.

## Dependencies

None. QB-2 to QB-7 depend on this story.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-1: In Progress on branch `story/QB-1-foundation` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-1: In Review, local pull request #1 (`story/QB-1-foundation` into `epic/EPIC-1-quickbar-v1`), gates green on ac31baf (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 ui-QB-1: UI test on 708ed3c41edd4c7587af498641e234695b6b1be6: REVISE (1 Major: a repeated Enter runs the selected result twice; 1 Minor: the confirm message clears while the confirm window stays open). Criteria 10 to 16 PASS in the browser except the Windows shell checks (manual) and criterion 13 (unit test). Standing approval from Aleonor1 covers this routine write; not committed (the tester does not commit to the implementer's branch).
- 2026-12-13 qa-QB-1: REVISE on 708ed3c (F1 window close, F2 confirm-guard test); criteria 1 to 17 hold otherwise.
- 2026-12-13 review-QB-1: Code review on 708ed3c41edd4c7587af498641e234695b6b1be6: REVISE (3 Major: Alt+F4 destroys the resident window and quits; `Query` exposes no typed text for QB-4; an index update resets the UI selection so Enter runs another row; 4 Minor). Quality gate re-run: coverage PASS (diff lines 99.83%, branches 100%), hygiene PASS. Standing approval from Aleonor1 covers this routine write; not committed (the reviewer does not commit to the implementer's branch).
- 2026-12-13 ui-QB-1: UI test on 4b99a627603ce99dd40030c442a6aafb318ced8e: REVISE. F2 closed. F1 (double Enter runs twice) still open for two separate presses (Major). Separate double press on the restart confirm item runs it (Major, decision needed). Round-2 spec: .run-notes/QB-1/e2e/qb1-round2.spec.ts (2 red). Not committed by the tester.
- 2026-12-13 qa-QB-1: PASS on 4b99a62; round 1 findings F1, F2, F3, F5 and the ui findings re-checked by mutation.
- 2026-12-13 review-QB-1: Code review round 2 on 4b99a627603ce99dd40030c442a6aafb318ced8e: REVISE. All round-1 items and the UI tester's F1 and F2 are verified fixed. 2 new Major: a fresh show keeps the previous selection on an unchanged empty query; the hotkey policy is untested logic in src-tauri. Quality gate re-run: coverage PASS (diff lines and branches 100%), hygiene PASS. Standing approval from Aleonor1 covers this routine write; not committed (the reviewer does not commit to the implementer's branch).
- 2026-12-13 qa-QB-1: PASS on 0533d72; hotkey policy, hide guard, and confirm pause re-checked by mutation.
- 2026-12-13 ui-QB-1: UI test on 0533d727f77eebd4586a7ab18caa8ca1c9fbc95e: PASS for the browser journeys (F1 and F3 closed; 11 round-3 journeys green on two full runs, 35 passed; axe 0 serious or critical). Windows shell checks are not verifiable in the browser. Standing approval from Aleonor1 covers this routine write; not committed by the tester.
- 2026-12-13 review-QB-1: Final code review on 0533d727f77eebd4586a7ab18caa8ca1c9fbc95e: PASS, ready for a human to merge (QA and UI PASS on the same head; 1 Minor accepted as a follow-up: the demo backend never emits `shown` after a hiding run). Quality gate re-run: coverage PASS (diff lines and branches 100%), hygiene PASS. Final review: `.claude/skills-pack/.run-notes/QB-1/final-review.md`. Standing approval from Aleonor1 covers this routine write; not committed (the reviewer does not commit to the implementer's branch).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 2279ec1 (PR #1, QA, UI and review PASS on 3c51e07; coverage gate re-run PASS). Done.
