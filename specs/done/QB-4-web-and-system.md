---
id: QB-4
title: Web search and system commands
status: Done
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/providers.rs, src-tauri/src/executor.rs, crates/quickbar-core/src/lib.rs, docs/manual-test.md, CHANGELOG.md, ui/src/ipc.ts]
track: full
models: {implementer: standard, qa: standard, ui: small, review: standard}
---

# QB-4 Web search and system commands

Design: `docs/design/EPIC-1-quickbar-v1.md` (J4, J5, Decision 12).

## Summary

Any query ends with a "Search <engine> for <query>" fallback; a query that is a web address opens it directly. System commands (lock, sleep, restart, shut down, sign out, empty Recycle Bin) are searchable, and the destructive ones ask for a second Enter.

## User Story

As a user, I can search the web or control my PC from the same bar, without fear of restarting by accident.

## Scope

**In:**
- Core module `web`: `search_url(template, query) -> String` (replaces `{query}` with the percent-encoded query, UTF-8, spaces as `%20`); `as_url(&str) -> Option<String>`: `http://` or `https://` URLs as typed; a single token without spaces containing a dot with a valid-looking host (letters, digits, hyphens, at least one dot, a TLD of 2 or more letters, optional port and path) becomes `https://<token>`; anything else is `None`.
- `WebProvider`: for a non-empty query, a fallback candidate: id `web:search`, title `Search <webSearchName> for "<query>"`, subtitle the engine host, kind `Web`, `Action::Open { target: url }`, `remember: false`; when `as_url` matches, also a normal candidate (tier Exact) id `web:open`, title `Open <url>`, `Action::Open`.
- Core module `system`: `SystemProvider` listing six commands with keywords: Lock ("lock", "lock screen"), Sleep ("sleep", "suspend"), Restart ("restart", "reboot"), Shut down ("shut down", "shutdown", "power off"), Sign out ("sign out", "log off", "logout"), Empty Recycle Bin ("empty recycle bin", "trash"). Each matches on its title or any keyword (best match wins). Ids `sys:lock` etc. Restart, Shut down, Sign out, Empty Recycle Bin carry `confirm: "Press Enter again to <restart / shut down / sign out / empty the Recycle Bin>"`.
- Shell `platform/power.rs` (Windows): `sleep()` via `SetSuspendState(FALSE, FALSE, FALSE)` (powrprof), `empty_recycle_bin()` via `SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)`; `executor.rs` routes `SystemCommand::Sleep` and `EmptyRecycleBin` there (the other four already map through `os::command_for`). Non-Windows: return an error "Not supported on this system".
- Demo backend: its sample data already has a confirm item (QB-1); add a "Search Google for" fallback that follows the typed query, so the UI test can see J4 and J5.

**Out:** multiple engines, search suggestions, bookmarks, hibernate.

## Acceptance Criteria

1. `search_url("https://www.google.com/search?q={query}", "ce mai faci & 100%")` = `https://www.google.com/search?q=ce%20mai%20faci%20%26%20100%25`; diacritics are UTF-8 percent-encoded ("ș" -> `%C8%99`).
2. `as_url`: "github.com" -> `https://github.com`; "https://x.ro/a?b=1" unchanged; "localhost:3000" -> None; "hello world.com" -> None; "v1.2" -> None; "file.txt" -> None (TLD must not be a common file extension: txt, pdf, doc, docx, xls, xlsx, ppt, pptx, png, jpg, jpeg, gif, zip, exe, md, json, csv).
3. For any non-empty query the web fallback is the last result; for an empty query there is none.
4. "reboot" finds Restart; "lock" finds Lock first; "power" finds Shut down; every system result has kind `System`.
5. Executing Restart once returns `Confirm` with "Press Enter again to restart"; again within 5 s returns `Run` with `shutdown.exe /r /t 0`. Lock runs at once (no confirm).
6. UI (Playwright, demo backend): typing text shows the web fallback last with the typed text; selecting a confirm item and pressing Enter shows the confirm message in the footer and keeps the bar open; Enter again calls execute a second time.
7. Windows code compiles clean for the Windows target; `docs/manual-test.md` gains lock, sleep, empty Recycle Bin, and the restart confirmation (cancel by Esc) checks.
8. Gates and test quality gate green.

## UI Notes

No new component. The footer message for `confirm` is QB-1's; the copy comes from the core.

## Delivery log

- 2026-12-13 impl-QB-4: In Progress. Branch story/QB-4-web-and-system from epic/EPIC-1-quickbar-v1 plus story/QB-1-foundation (57aaa80); standing approval from Aleonor1 for routine writes.
- 2026-12-13 impl-QB-4: In Review. Pull request #3 opened against epic/EPIC-1-quickbar-v1 (routine write under the standing approval from Aleonor1).
- 2026-12-13 review-QB-4: review PASS on d7fd4b8 (Minors: Sleep hides after wake, stale test titles); Windows-only paths NOT VERIFIABLE here; waits for qa-QB-4 and ui-QB-4 on the same head.
- 2026-12-13 qa-QB-4: acceptance PASS on d7fd4b8 (criteria 1 to 8; Windows-only behaviour NOT VERIFIABLE here, manual rows 1 to 12; ticket ambiguity on the file-extension list recorded as Minor); mutations red.
- ui-QB-4 (ui tester), head d7fd4b8: UI verdict PASS on the UI-testable scope (charters C1 to C8 PASS, axe clean, mutations red, probes green twice); Windows-only rows NOT VERIFIABLE here (manual rows 4 to 8, 10 to 12). Minor finding: manual-test rows 9 and 11 wording. Verdict recorded on PR 3.
- 2026-12-13 impl-QB-4: round 1 fixes: sleep after a short delay on its own thread, more file extensions rejected by as_url, titles and manual-test rows. Merged epic 0066777.
- 2026-12-13 impl-QB-4: round 1 follow-up: ai, rs, and sh removed from the rejected extensions so claude.ai, docs.rs, and bun.sh open as addresses.
- 2026-12-13 impl-QB-4: merged epic 9f9bffd (QB-2); no other change.
- 2026-12-13 qa-QB-4: acceptance PASS on 49887b2 (new as_url cases red without the change, sleep on a thread read, merges unchanged) and on e138852 (epic sync only, web and system tests 20 passed); Windows-only behaviour NOT VERIFIABLE here.
- 2026-12-13 review-QB-4: PASS on 49887b2 (Sleep hides first, test titles fixed, extension list widened with ai, rs, sh kept as addresses, Windows clippy clean) and on e138852 (sync-only merge of epic 9f9bffd, QB-4 sources unchanged).
- 2026-12-13 ui-QB-4: PASS on 49887b2 (full e2e 39, charters and axe green; address row covered by core as_url tests and manual row 3) and on e138852 (sync-only, launcher spec 13 passed).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 363ebf8 (PR #3, qa, review and ui PASS on e138852; coverage gate re-run PASS, diff lines 432/432). Done.
