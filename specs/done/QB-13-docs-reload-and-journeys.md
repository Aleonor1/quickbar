---
id: QB-13
title: README over-promises settings reload; the Windows checklist has no epic journeys
status: Done
type: bug
severity: P3
effort: SMALL
epic: EPIC-1
depends_on: [QB-1, QB-7]
shared_files: [README.md, docs/manual-test.md]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-13 README over-promises settings reload; the Windows checklist has no epic journeys

Design: `docs/design/EPIC-1-quickbar-v1.md` (Journeys, Hand-over). Found by the epic review (review-EPIC-1, findings F4 and F6, head cbd267f). Two documentation defects in two files, shipped together because both are documentation only.

## Summary

Observed: README.md says "Type settings to open or reload settings.json" and the footer says "Settings reloaded", but a reload re-applies only `hotkey`, `maxResults`, and `hideOnBlur`; `webSearchName`, `webSearchUrl`, `fileRoots`, `fileExcludes`, `fileMaxEntries`, `clipboardHistorySize`, and `launchAtLogin` are read at startup (the tray checkbox applies launch at login at once). `docs/manual-test.md` has seven story sections and no section that runs the design's journeys with every provider live, so the human's Windows check cannot catch cross-provider defects such as QB-10 and QB-11. Expected: README says which keys apply on reload and which need a restart; the checklist has an epic section.

## Reproduction

1. Read README.md (Tray and settings), `src-tauri/src/lib.rs` and `crates/quickbar-core/src/hotkey.rs` (what reload applies).
2. Read `docs/manual-test.md`: section headings are QB-1 to QB-7 only.

## Root cause

Each story documented its own behaviour; no story owned the cross-story view (which keys a reload re-applies after QB-2 to QB-7 added keys read at startup, and a journey pass with every provider live).

## Scope

**In:** README.md: list the keys a reload applies and the ones that need a restart (with the tray exception for launch at login). `docs/manual-test.md`: a new first section "EPIC-1 journeys" with J1 to J8 run on a real profile (Desktop, Documents, Downloads with real content), including J1 with a recently downloaded installer whose name starts like an installed app (expected: the app first), J7 across a restart, and latency checks: show with Alt+Space repeatedly while copying text, and typing with a large Documents folder.

**Out:** code, the footer copy, other docs.

## Acceptance Criteria

1. README.md names exactly the keys that `reload` re-applies, checked against the code (a reviewer reads `lib.rs` and `hotkey.rs` and finds the same list), and says the rest apply after a restart.
2. `docs/manual-test.md` starts with an "EPIC-1 journeys" section with one row per journey J1 to J8 (step and expected, in the house table format), plus the J1 installer case, J7 across a restart, and the two latency rows.
3. No code or other file changes; the suite is green.
4. Gates green.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-13: pull request 14 opened against epic/EPIC-1-quickbar-v1, gates green, status In Review.
- 2026-12-13 qa-QB-13: PASS on eca7c02 and again on 2332e37 (README key list matches the reload path in executor.rs, window.rs, hotkey.rs; EPIC-1 journeys section J1 to J8, J1b, L1, L2 follows the design; docs only).
- 2026-12-13 review-QB-13: PASS on eca7c02 with 3 Minor (J5 order, J1b one-session step, README footer sentence), fixed in 2332e37 and re-confirmed PASS.
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as f577af6 (PR #14, qa and review PASS on 2332e37; coverage gate re-run PASS, no source lines changed). Done.
