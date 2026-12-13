---
id: QB-10
title: A recently changed file outranks the app with the same name
status: Done
type: bug
severity: P1
effort: SMALL
epic: EPIC-1
depends_on: [QB-2, QB-5]
shared_files: [crates/quickbar-core/src/provider.rs, crates/quickbar-core/src/engine.rs]
track: full
models: {implementer: large, qa: large, ui: none, review: large}
---

# QB-10 A recently changed file outranks the app with the same name

Design: `docs/design/EPIC-1-quickbar-v1.md` (J1, Design: matching and ranking, Core API). Found by the epic review (review-EPIC-1, finding F1, head cbd267f; `.claude/skills-pack/.run-notes/EPIC-1/review-cbd267f.md`).

## Summary

Observed: before any usage, typing `note` lists `notes.txt` (modified in the last 7 days) above Notepad, `zo` lists `ZoomInstaller.exe` above Zoom, and `disc` lists `DiscordSetup.exe` above Discord, so Enter opens the file or starts the installer again. Expected (J1 and the design's ranking): within a tier, the better match ("earlier, more contiguous, shorter target") ranks first, and on equal match the provider priority puts apps before files.

## Reproduction

1. The epic reviewer's probe: `.claude/skills-pack/.run-notes/EPIC-1/probes/review-cross-provider/` (`main.rs`, `Cargo.toml`), run with `cargo run --release -- rank`. It builds an engine with an apps provider (Notepad, Zoom, Discord) and the file provider over a temporary tree with `notes.txt`, `ZoomInstaller.exe`, `DiscordSetup.exe` modified one day ago, no usage.
2. Observed on cbd267f: for `note`, `zo`, `disc` the file is first and the app second.

## Root cause

`FilesProvider::search` (`crates/quickbar-core/src/files.rs:436-446`, constants at lines 26-29) replaces the matcher's score with its own order: `RECENT_BONUS (1e9)` for a file modified in the last 7 days plus `PATH_ROOM (1e6) - path length`. The engine (`crates/quickbar-core/src/engine.rs:166-176`) compares `matched.score` across providers before provider priority, and the matcher's scores are at most `1e9 - target length` (`matcher.rs:111-117`). So every recent file scores above every app of the same tier, and every older file (score below 1e6) scores below every app of the same tier even when it is the better match. The ranking rule of QB-5 criterion 5 (between two files) was implemented by changing the one number the engine compares across providers. Every place: only the file provider replaces the matcher's score (apps, system, commands, clipboard hand over the matcher's score; calc and web are pinned or fallback).

## Scope

**In:** the file provider hands the matcher's score to the engine unchanged; recency and path length order files only among candidates of the same provider with the same tier and score (for example a provider-internal order on `Candidate`, 0 by default, compared after provider priority and before the title, or an equivalent that keeps `matched.score` comparable across providers). The provider's own `MAX_CANDIDATES` selection keeps the best files by tier, then matcher score, then recency, then path length. Update the doc comments that describe the order.

**Out:** frecency, the matcher, other providers' scoring, the UI.

Behaviour change, decided under the standing approval: QB-5 criterion 5 ("of two files with the same tier and no usage, the one modified in the last 7 days ranks first; with equal dates the shorter path ranks first") now holds when the two files also have the same match score (for example the same file name in two folders); between different names the better match ranks first, as for every other provider. Tests that asserted the old order between different names are updated and named in the pull request.

## Acceptance Criteria

1. A regression test at the engine level, with an apps-like provider and the file provider: before any usage, `note` lists Notepad above a `notes.txt` modified one day ago; `zo` lists Zoom above `ZoomInstaller.exe`; `disc` lists Discord above `DiscordSetup.exe`. It fails on the epic head with the reported order and passes with the fix.
2. The reviewer's probe, run as written, lists the app first for `note`, `zo`, and `disc`.
3. Every place: no provider hands the engine a score that is not the matcher's score for its target (a test or an assertion per provider that ranks against a same-tier candidate of another provider); the file provider's own order (recent first, then shorter path) still holds between files with the same tier and score (for example `report.txt` in two folders).
4. No behaviour outside the bug changes: the rest of the suite is green; edited existing tests are only those that asserted the old order between files with different names, each named and justified in the pull request; frecency still lifts a used file above an unused app (a test).
5. Gates and the test quality gate green; Windows target clippy clean.

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-10: In Progress on branch `story/QB-10-files-outrank-apps` from `epic/EPIC-1-quickbar-v1` at 56485a7 (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-10: In Review, local pull request #12 opened against `epic/EPIC-1-quickbar-v1` (requires qa, review), gates and the test quality gate green on 0da61d0; open question on AC3 for the clipboard history items in the pull request (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 impl-QB-10: round 1 (QA and review PASS at bd74298) answered in one push: review thread 1 fixed (every provider leg of the AC3 test now sits between a better and a worse matching file), QA M2 `MAX_CANDIDATES` doc reworded, epic 7ffae46 merged (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-10: PASS on bd74298 (all 5 criteria; regression test red with the fix reverted; N1 to N10 neighbour probe 0 failures), re-confirmed PASS on 254b22c (score mutants for apps, commands, system and clipboard fail the AC3 test). M1 accepted as typed-address mode, M2 fixed.
- 2026-12-13 review-QB-10: PASS on bd74298 with 2 Minor (AC3 clipboard leg fixed in c0989b8; design doc filed to the epic-end refresh), re-confirmed PASS on 254b22c.
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as b349e4c (PR #12, qa and review PASS on 254b22c; coverage gate re-run PASS, diff lines 128/128). AC3 clipboard keyword mode decided under the standing approval (decisions-epic.md). Done.
