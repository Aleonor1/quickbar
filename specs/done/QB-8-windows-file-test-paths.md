---
id: QB-8
title: File index tests fail on Windows (mixed path separators)
status: Done
type: bug
severity: P2
effort: SMALL
epic: EPIC-1
depends_on: [QB-5]
shared_files: []
track: full
models: {implementer: standard, qa: standard, ui: none, review: standard}
---

# QB-8 File index tests fail on Windows (mixed path separators)

Design: `docs/design/EPIC-1-quickbar-v1.md` (Test strategy, Risks: Windows CI). Found by the Windows CI run of the epic head e7c0e4f during epic verification.

## Summary

Observed: on the Windows CI job "Build (Windows)", step "Tests (Windows)", two `quickbar-core` file index tests fail (195 passed, 2 failed), so the job stops before it builds the installer artifact. Expected: every test passes on Windows as on Linux, and the job uploads `quickbar-windows`.

## Reproduction

1. GitHub Actions run 49173614994 (workflow `ci`, head e7c0e4f, also head cbd267f), job "Build (Windows)", step "Tests (Windows)" (`cargo test --workspace` on windows-latest).
2. Observed output:
   - `files::tests::a_search_hands_over_only_the_best_candidates` panicked at `crates\quickbar-core\src\files.rs:948:9`: assertion `left == right` failed (`found[0].item.id` against `format!("file:{}", fresh.display())`).
   - `files::tests::a_file_picked_before_stays_listed_and_first_after_newer_matches_arrive` panicked at `crates\quickbar-core\src\files.rs:1049:9`: `engine.search("report").iter().any(|r| r.id == id)` is false.
3. On Linux both pass (epic gates on cbd267f: 200 core tests green).

## Root cause

The test helper `touch(root, relative)` in `crates/quickbar-core/src/files.rs` returns `root.join(relative)` with `relative` written with `/`, for example `"f3/note.txt"`. On Windows that path keeps the forward slashes in its string form (`C:\...\files-cap\f3/note.txt`), while the index stores the path it walked from disk (`C:\...\files-cap\f3\note.txt`). The two tests build the expected candidate id from the string form of the path `touch` returned (`format!("file:{}", path.display())`), so on Windows the expected id has `/` where the real id has `\` and never matches. Tests that compare `Path` values (`index.get(&root.join("folder29/file4.txt"))`) still pass, because `Path` equality compares components and Windows accepts both separators; only string comparisons break. The product code is not involved: ids, subtitles, and the watcher all use the native paths that come from the file system. Every place: the two tests above are the only ones that turn a nested `touch` path into a string and compare it (the Windows run shows exactly these two failures); fixing `touch` to return the native form fixes both and any later test that does the same.

## Scope

**In:** `touch` (test helper in `files.rs`) builds the path one component at a time from the `/`-separated `relative`, so it returns the native form on every OS; a test that pins this.

**Out:** product code; other test helpers; CI workflow changes.

## Acceptance Criteria

1. A regression test exists in `files.rs` tests showing that `touch(&root, "a/b/c.txt")` is, as a string, equal to `root.join("a").join("b").join("c.txt")` as a string. It fails on Windows on the epic head (the helper returns `...\a/b/c.txt`) and passes with the fix; on Linux it passes both ways (the Windows red is the two failures in the Reproduction, recorded from run 49173614994).
2. The reproduction no longer shows the symptom: the GitHub Actions `ci` run on the story head (started by the coordinator with workflow_dispatch on the pushed story branch) has "Build (Windows)" green, including "Tests (Windows)" with 0 failed, and uploads the `quickbar-windows` artifact.
3. Every other place the cause occurs is covered: no test in the workspace compares the string form of a `touch` path containing `/` with an id or subtitle produced from the walked tree (search `display()` and `to_string_lossy()` in `files.rs` tests).
4. No behaviour outside the bug changes: product code is unchanged, the existing suite is green on Linux, and no existing test body was edited (only the helper).

## Hand-over

(None)

## Delivery log

- 2026-12-13 impl-QB-8: In Progress on branch `story/QB-8-windows-file-test-paths` (standing approval from Aleonor1 covers the routine writes).
- 2026-12-13 impl-QB-8: In Review, local pull request #9 (`story/QB-8-windows-file-test-paths` into `epic/EPIC-1-quickbar-v1`), gates green on 2b14683; criterion 2 pending Windows CI run by the coordinator (standing approval from Aleonor1 covers this routine write).
- 2026-12-13 qa-QB-8: PASS on e7aaba0 (criteria 1, 3, 4 on Linux; criterion 2 by Windows CI run 49175120346: Build (Windows) success, quickbar-windows uploaded).
- 2026-12-13 review-QB-8: PASS on e7aaba0 (cause removed in the helper, both affected tests covered, no product code changed; Windows-target clippy with --all-targets clean; hygiene PASS).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 7898fa7 (PR #9, qa and review PASS on e7aaba0; coverage gate re-run PASS, diff lines 10/10). Done.
