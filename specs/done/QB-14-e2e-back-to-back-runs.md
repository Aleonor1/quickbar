---
id: QB-14
title: A second end-to-end run straight after the first cannot start its web server
status: Done
type: bug
severity: P2
effort: SMALL
epic: EPIC-1
depends_on: [QB-1]
shared_files: [playwright.config.ts]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-14 A second end-to-end run straight after the first cannot start its web server

Design: `docs/design/EPIC-1-quickbar-v1.md` (Test strategy). Found by review-QB-9 (`.claude/skills-pack/.run-notes/QB-9/review-9c35010.md`, finding 1) and by impl-QB-9's flake check.

## Summary

Observed: `scripts/test-hygiene.sh repeat 2 -- npx playwright test` (the flake check of `rules/test-quality-gate.md`) is red on run 2 before any test runs: Vite prints "Found another Vite dev process ..." and Playwright reports "Process from config.webServer was not able to start". With a 4 second gap between the runs both are green. Expected: two runs back to back are both green, so the flake check measures the tests, not the harness.

## Reproduction

1. Under the shared lock: `scripts/test-hygiene.sh repeat 2 -- npx playwright test` (or two back-to-back runs of `npx playwright test e2e/smoke.spec.ts`).
2. Observed on the epic (review-QB-9, twice out of twice): run 1 green, run 2 red with the Vite message above.

## Root cause

When Playwright finishes it stops the `webServer` process (`npx vite --port 1420 --strictPort`, `playwright.config.ts`) without waiting for it to exit; the Vite process lives about 2 more seconds (seen as 1 process at t+1 s and t+2 s, 0 at t+3 s). Vite refuses to start a second dev server for the same project while another one runs (its command lock, `node_modules/vite/dist/node/cli.js` near line 741), so a run that starts within those seconds fails to start its web server. Every place: `playwright.config.ts` is the only place that starts the dev server for tests; the binding's "Bring the stack up" row for verifiers starts Vite by hand and stops it, which has the same exposure only if a run follows within seconds.

## Scope

**In:** `playwright.config.ts`: make Playwright wait for the dev server to exit before it finishes (for example the `webServer.gracefulShutdown` option with a signal and a timeout), or an equivalent that keeps each run independent; fix the stale comment that names `e2e/tauri-mock.ts` (the suite uses the demo backend through `window.__quickbarDemo`).

**Out:** the specs, Vite's version, the hygiene script.

## Acceptance Criteria

1. `scripts/test-hygiene.sh repeat 3 -- npx playwright test` under the shared lock is 3 of 3 green with no gap between runs. On the epic head the same command is red on run 2 with the Vite message (record it).
2. Every place: two back-to-back `npx playwright test e2e/smoke.spec.ts` runs are both green; no Vite process is left after the last run (checked with `pgrep -f vite` a second after it ends).
3. No behaviour outside the bug changes: every spec is green, the per-run time grows by at most the shutdown wait, and no spec is edited.
4. Gates green.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-14: In Progress on branch `story/QB-14-e2e-back-to-back-runs` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-14: In Review, local pull request #11 (`story/QB-14-e2e-back-to-back-runs` into `epic/EPIC-1-quickbar-v1`), gates green (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-14: PASS on b2fb755 (repeat 3 of the full suite 3 of 3 green twice; with the fix reverted run 2 red on Vite's command lock; back-to-back smoke runs green; no measurable time growth). Windows: gracefulShutdown is ignored there (Playwright typings); CI runs e2e on Linux only. NOT VERIFIABLE on Windows.
- 2026-12-13 review-QB-14: PASS on b2fb755 (option supported in Playwright 1.63, removes the cause, CI unaffected; hygiene PASS; Windows-target clippy clean).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as e17eee0 (PR #11, qa and review PASS on b2fb755; coverage gate re-run PASS, no source lines changed). Done.
