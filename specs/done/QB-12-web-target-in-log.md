---
id: QB-12
title: A failed web search or address writes the typed text to the log
status: Done
type: bug
severity: P3
effort: SMALL
epic: EPIC-1
depends_on: [QB-4, QB-6]
shared_files: [src-tauri/src/commands.rs]
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-12 A failed web search or address writes the typed text to the log

Design: `docs/design/EPIC-1-quickbar-v1.md` (Non-functional: Privacy). Found by the epic review (review-EPIC-1, finding F3, head cbd267f).

## Summary

Observed: when opening a `web:search` or `web:open` result fails (no default browser, the opener errors), the log file gets `Could not open <target>: <error>`, where the target is the search URL with the typed query or the typed address. Expected: what the user typed never reaches the log; the log says which kind of result failed and why.

## Reproduction

1. Read `src-tauri/src/executor.rs` (the `Open` arm builds `Could not open <target>: <e>`) and `src-tauri/src/commands.rs` (`execute` logs the failure through `execute_log_line`, which redacts only `clip:` ids).
2. Unit level: `execute_log_line` with id `web:search:...` or `web:open:...` and the failure message from the executor keeps the URL with the query.

## Root cause

`execute_log_line` (QB-6) was written to keep clipboard text out of the log and redacts only `clip:` ids; the executor's failure message for `Open` embeds the target, and for web results the target is built from the query. Every place: the `Open` failure path is the only executor message that embeds user-typed text (`Reveal` and `Launch` carry file and app paths from the indexes, not typed text).

## Scope

**In:** for `web:` ids, the logged line carries the id's kind (`web:search` or `web:open`) and the error, not the target or the query; the footer message to the user may keep the full text. A unit test for each kind.

**Out:** other log lines, the footer copy.

## Acceptance Criteria

1. A regression test: `execute_log_line` (or the function that builds the logged text) for a failed `web:search` with the query `ce mai faci` and a failed `web:open` with `exemplu.ro` produces a line that contains neither the query nor the address nor the URL, and names the kind and the error. It fails on the epic head.
2. Every place: a failed `Open` for any id whose target comes from typed text is covered (only `web:` ids today, a test per kind); `clip:` redaction unchanged (its test stays green).
3. No behaviour outside the bug changes: the suite is green; no existing test edited.
4. Gates and the test quality gate green; Windows target clippy clean.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-12: In Review, local pull request #13 (`story/QB-12-web-target-in-log` into `epic/EPIC-1-quickbar-v1`), gates green; epic 0603f8f merged in (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-12: PASS on e2e9766 (both kinds log only `execute web:<kind>: <error>`; the 3 new tests fail with the fix reverted; clip redaction unchanged; Windows opener wording not verifiable here).
- 2026-12-13 review-QB-12: PASS on e2e9766 with 1 Minor (redaction tied to the executor message wording, fails closed; left as a known limitation).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as f29aa2f (PR #13, qa and review PASS on e2e9766; coverage gate re-run PASS, diff lines 24/24). Done.
