---
id: QB-23
title: Polish the minor findings of EPIC-2
status: Done
type: bug
severity: P3
effort: SMALL
epic: EPIC-2
depends_on: [QB-18, QB-19, QB-20, QB-22]
shared_files: [ui/src/app.ts, ui/src/ipc.ts, README.md, crates/quickbar-core/src/clipboard.rs, crates/quickbar-core/src/windows.rs, crates/quickbar-core/src/icons.rs, src-tauri/src/platform/icons.rs, src-tauri/src/platform/update.rs, e2e/launcher.spec.ts, e2e/qb19-windows-ui.spec.ts, CHANGELOG.md]
track: full
models: {implementer: standard, qa: standard, ui: small, review: standard}
---

# QB-23 Polish the minor findings of EPIC-2

Design: `docs/design/EPIC-2-quickbar-v2.md`. The Minor findings that QA, UI and review sessions of QB-18, QB-19, QB-20 and QB-22 left for one polish story; the list and evidence are in `.claude/skills-pack/.run-notes/EPIC-2/polish-followups.md`. No new behaviour beyond what each item says.

## Summary

Nine small fixes: two visible ones on the empty bar (the "Clipboard" header scrolled out of view, the footer cut at 150% zoom), one robustness fix in the updater (the parent of the update folder), and six fixes to wording, comments and tests that cannot fail.

## Scope

**In:**
1. Empty bar scroll (QB-18 ui and review, `ui/src/app.ts` near the `scrollIntoView` call): when the selected option is the first of its group, its group header is scrolled into view as well; with index 0 selected the list is at the top (`scrollTop = 0`). Repro: empty bar with 9 or more options, ArrowUp then ArrowDown; or type `o`, ArrowUp, Escape; or a new show after a scrolled list. Probe: `.run-notes/QB-18/review/probe-scroll.cjs`.
2. Footer at 150% zoom (QB-18 ui F1): at a 480x320 CSS viewport (720x480 at 150% webview zoom) the empty bar with both group headers shows the footer in full; the requested window height accounts for the headers (`ui/src/app.ts`, requested height near line 157), or the list scrolls inside the window instead of pushing the footer out.
3. README.md line 11: the empty bar lists "under 1 ms" instead of "under 0.5 ms at any size" (measured 0.74 to 0.81 ms at the first listing).
4. `crates/quickbar-core/src/clipboard.rs` lines 37 to 39: the comment matches the code: `push` works the id out for the new copy (line 177), and a listing does it for a copy that has none yet (line 249).
5. Empty-query hint e2e (QB-18 review): a demo hook starts the demo backend with no clipboard copies (for example a query parameter read only by `ui/src/ipc.ts`'s demo backend); one e2e test renders the empty-query hint again and keeps its height and axe checks.
6. `e2e/qb19-windows-ui.spec.ts` header lines 4 and 5: "a window by its title" instead of "by its program name" (the test types `pull`, which matches the title).
7. `crates/quickbar-core/src/windows.rs` test `a_search_and_a_publish_never_read_an_icon`: the `reads == 0` assertion runs after a search and a publish with a counting extractor, so it fails if either reads an icon; or the line goes if another test already proves it.
8. Icon sources union (QB-20 review info): the union of the apps and windows icon sources moves from the cfg(windows) `platform/icons.rs` work loop into a core function in `crates/quickbar-core/src/icons.rs` with a Linux test (each source once, order kept, empty paths skipped); the shell calls it.
9. Update folder parent (QB-22 qa round 3, `src-tauri/src/platform/update.rs` `write_installer`): create the parent with `create_dir_all` before `create_dir(dir)`, keeping the fresh-folder and `create_new` rules; a test where the parent does not exist yet.

**Out:** anything not listed; the QB-21 Everything story (separate); the version bump to 0.3.0 (done at the epic end).

## Acceptance Criteria

1. Vitest or Playwright test: after ArrowUp then ArrowDown on an empty bar with 9 options, the "Clipboard" header is visible (inside the list's visible box) and `scrollTop` is 0; a scroll test for the first option of the "Recent" group shows its header.
2. Playwright at a 480x320 viewport (and 720x480): the footer's box is fully inside the window on the empty bar with both headers; axe clean.
3. README says "under 1 ms"; the clipboard.rs comment names both places the id is worked out.
4. One e2e test with the no-copies demo hook shows the empty-query hint, with its height and axe checks; the other e2e tests are unchanged.
5. The qb19 spec header says "by its title".
6. The windows.rs test fails if `search` or `publish` calls the extractor (show it red once by calling the extractor in a throwaway change, then revert; note it in the gates file).
7. Core icons test for the union; the shell's work loop uses it; Windows CI green (the notepad icon tests still pass).
8. Update test: `write_installer` with a missing parent creates both folders and writes the file; the existing fresh-folder, `create_new` and lock tests still pass on Windows CI.
9. Gates and the test quality gate green (diff coverage at least 95%, baseline kept). One CHANGELOG line under Unreleased for the two visible fixes (scroll and footer) and the updater fix.

## UI Notes

Items 1, 2 and 5 are visible in the demo backend; the UI test checks them at 100% and 150% zoom, light and dark.

## Hand-over

None beyond the existing manual rows; item 9 shows only on a machine where `%LOCALAPPDATA%\dev.quickbar.app` does not exist yet.

## Delivery log

* 2026-12-16 coordinator: story written from `.run-notes/EPIC-2/polish-followups.md` (QB-18, QB-19, QB-20, QB-22 Minor findings), under the human's EPIC-2 approval "Aprob și construiește"; each item fixes a Minor finding and adds no behaviour beyond it.
* 2026-12-16 impl-QB-23: implemented; pull request #25 opened against epic/EPIC-2-quickbar-v2 (status In Review), gates in .claude/skills-pack/.run-notes/QB-23/gates-a1d976e*.md.
* 2026-12-16 coordinator: round 2 QA PASS, UI PASS, review PASS at 650d4f0 (round 1 review F1: the footer cap hid the Clipboard header while the real window was still short, fixed by re-selecting on resize); Windows CI runs 49781313854 (79ca6fd) and 49784642226 (650d4f0) green; merged into epic/EPIC-2-quickbar-v2 as 00808c2 (local PR #25).
