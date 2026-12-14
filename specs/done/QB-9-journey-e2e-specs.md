---
id: QB-9
title: End-to-end specs for journeys J1 to J3
status: Done
effort: SMALL
epic: EPIC-1
depends_on: [QB-2, QB-3, QB-5]
shared_files: []
track: fast
models: {implementer: standard, qa: none, ui: none, review: standard}
---

# QB-9 End-to-end specs for journeys J1 to J3

Design: `docs/design/EPIC-1-quickbar-v1.md` (Journeys J1, J2, J3; Test strategy). Found by the epic UI test (session ui-EPIC-1, head cbd267f): the suite replays J4, J5, J6, J7, and J8 end to end, but not J1 (launch an app), J2 (open or reveal a file), or J3 (calculator).

## Summary

Add one Playwright spec per missing journey against the demo backend, so a later change that breaks J1, J2, or J3 in the UI turns the suite red.

## Scope

**In:** three new files under `e2e/`, started from the epic UI tester's drafts (uncommitted, in its worktree): `/home/user/quickbar/.claude/skills-pack/.run-notes/wt/ui-EPIC-1/e2e/epic-j1-launch.spec.ts`, `epic-j2-file.spec.ts`, `epic-j3-calc.spec.ts`. Copy them, review them against the journeys, and keep the house style of the existing specs (`e2e/launcher.spec.ts`).

**Out:** product code, the demo backend's data, other specs, the Windows-only steps of these journeys (they stay in `docs/manual-test.md`).

## Acceptance Criteria

1. `e2e/epic-j1-launch.spec.ts`: typing part of an app name lists the app first; Enter sends `execute` for it once and the bar hides; a second Enter before the next show sends nothing more.
2. `e2e/epic-j2-file.spec.ts`: typing `școală` and `scoala` lists the demo document with its folder; Enter sends `execute` with the alternate flag false, Shift+Enter with it true.
3. `e2e/epic-j3-calc.spec.ts`: an expression the demo backend answers shows the `= <value>` row with the "Calculator · Enter to copy" subtitle first; Enter sends `execute` for `calc`.
4. Each new spec fails when the behaviour it pins is broken: shown once per spec by a local, uncommitted break (for example, the UI ignoring Enter, or the demo returning no file row), recorded in the pull-request body.
5. The whole end-to-end suite is green twice in a row with the new specs; no existing spec is edited.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-9: In Progress; branch story/QB-9-journey-e2e-specs from epic/EPIC-1-quickbar-v1 at a8055e4.
- 2026-12-13 impl-QB-9: In Review; local pull request #10 opened against epic/EPIC-1-quickbar-v1 (require review), head f5c6a73 plus this status commit. Routine write under the standing approval from Aleonor1.
- 2026-12-13 review-QB-9: PASS on 9c35010 (fast track, criteria 1 to 5 verified; one local break re-run red; hygiene PASS; 48 passed). Noted an existing harness race on back-to-back Playwright runs (playwright.config.ts webServer), filed as QB-14; Minor optional: J1 second-Enter check right after a passing poll.
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 86c4768 (PR #10, review PASS on 9c35010; coverage gate re-run PASS, no source lines changed). Done.
