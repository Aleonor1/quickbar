---
id: QB-21
title: Whole-disk file search through Everything
status: Done
effort: HIGH
epic: EPIC-2
depends_on: []
shared_files: [crates/quickbar-core/src/lib.rs, crates/quickbar-core/src/engine.rs, crates/quickbar-core/src/settings.rs, src-tauri/src/providers.rs, src-tauri/src/platform/mod.rs, src-tauri/Cargo.toml, Cargo.lock, README.md, docs/manual-test.md, CHANGELOG.md, ui/src/ipc.ts]
track: full
models: {implementer: large, qa: standard, ui: none, review: large}
---

# QB-21 Whole-disk file search through Everything

Design: `docs/design/EPIC-2-quickbar-v2.md` (J11, Decisions 13 to 17, Core API `everything`, Shell `platform/everything.rs`, Integrations). The human chose "Cautare pe tot discul": integration with Everything, so every file on the PC is found, not only Desktop, Documents and Downloads; without Everything the current index stays.

## Summary

While Everything (the free voidtools search app) is running, quickbar also asks it for files and folders whose names match the query, anywhere on the PC. The own index still answers at once for Desktop, Documents and Downloads; Everything's matches from everywhere else arrive a moment later and join the list without duplicates. When Everything is not installed, not running, or does not answer within a second, quickbar behaves exactly as today.

## User Story

As a user who keeps files on other drives and folders, I find any file by name from the bar, without configuring which folders quickbar indexes.

## Scope

**In:**
- Core `everything` (new module):
  - `query_text(text, excludes, windows_dir) -> Option<String>`: `None` when the trimmed text has fewer than 2 characters; otherwise each whitespace-separated word with `"` removed and wrapped in double quotes, then `!"\<name>\"` for each `fileExcludes` name and `!"<windows_dir>\"` when known, joined by spaces.
  - `EverythingProvider::new(roots, clock)`: `roots` are the own index's resolved roots (`files::resolve_roots`).
  - `search(&Query)`: answers only from an in-memory cache of the last 16 batches keyed by folded query (a hit makes a candidate exactly like the file provider's: id `file:<path>`, title = name, subtitle = parent with `~` for home, kind `File` or `Folder`, `Open` and alternate `Reveal`, matched by the core matcher on the name, `Tier::Fuzzy` with score 0 when the matcher does not score it, `order` by the file provider's recent-then-shorter rule); and records the query as wanted when it is not in flight and is either not cached or cached 10 s ago or more; an older batch keeps listing its rows until the new answer replaces it. A failure empties the cache, so nothing cached is asked again during a back-off; the one wanted query waits for the back-off to end (amended in review round 1, approved by Aleonor1).
  - `next_request() -> (key, text)`: blocks until a query is wanted, coalesced to the latest one; skips while backing off.
  - `publish(key, hits)`: hits whose path is under any root (case-insensitive, after normalising separators) are dropped; hits with the hidden (0x2) or system (0x4) attribute, or a name starting with a dot, are dropped in the core, and so is everything inside a folder whose name starts with a dot; returns whether the cache changed. `failed(key)`: starts a 10 s back-off (clock injected), drops every cached batch and, when that removes a listed row, reports that the list changed, so the shell refreshes the open bar. Every path published is remembered (at most 5,000, oldest dropped) so `lookup("file:<path>")` can rebuild its candidate without I/O; other ids give `None`.
  - `Debug` prints counts only.
- Core `engine`: `PROVIDER_PRIORITY` gains `everything` after `files`. This line is also edited by QB-19 (`windows` after `apps`): whichever merges second keeps both entries.
- Core `settings`: `useEverything` (bool, default true), read at start.
- Shell `platform/everything.rs` (`cfg(windows)`; elsewhere no thread): when `useEverything`, registration adds the provider after the file provider and starts a thread that loops on `next_request()`, connects through the `everything-ipc` crate's window-message client (`everything_ipc::wm`), queries with at most 100 results, requesting name, path, date modified and the folder attribute, sorted by date modified newest first, with a 1 s timeout; on success it publishes and, when the cache changed, emits `quickbar://index-updated`; on any failure (no Everything window, database not loaded, refused, timeout) it calls `failed`. It logs only when availability changes ("Everything available", "Everything not available: <reason>"), never a query or a path. `windows_dir` comes from the `WINDIR` environment variable.
- `src-tauri/Cargo.toml`: `everything-ipc` as a Windows-only dependency (MIT; no DLL is shipped or loaded).
- Docs: README (Use: whole-disk search with Everything, how to install it with the "Everything Service" option, `useEverything`), `docs/manual-test.md` section "QB-21 Everything", CHANGELOG line.

**Out:** installing or bundling Everything, Everything's HTTP or ETP servers, the SDK DLL, content search, a status row in the bar when Everything is missing (Later), whole-disk files in the recent list across restarts (Later), Everything's own sort by relevance (1.5 only).

## Acceptance Criteria

1. `query_text` tests: `"a"` and `"  b "` give `None`; `buget 2026` gives `"buget" "2026"` followed by the exclude terms; a word with a `"` or an operator character (`|`, `!`, `<`) is quoted so it is matched literally; with excludes `[node_modules, .git]` and `C:\Windows` the terms are `!"\node_modules\"`, `!"\.git\"` and `!"C:\Windows\"`.
2. Cache tests: a first `search` for `buget` returns nothing and makes `next_request` return it; a second `search` before `publish` does not request again; after `publish` the same `search` returns the hits as candidates of the shape in the scope; typing `bu`, `bug`, `buge` quickly makes `next_request` return only `buge` (coalesced); the 17th batch evicts the oldest.
3. Root filter test: with root `C:\Users\Ana\Documents`, hits `c:\users\ana\documents\x.docx` and `C:\Users\Ana\Documents\Sub\y.txt` are dropped and `D:\Proiecte\buget-2026.xlsx` is kept, so the engine never lists the same file twice; with no roots nothing is dropped.
4. Back-off and freshness tests (fake clock): after `failed`, every cached batch is dropped, the change is reported, and no request is handed out for 10 s, then requests resume; during the back-off `search` lists only own-index rows. A batch younger than 10 s is not asked again; a batch 10 s old is still listed and asked again, and the new answer replaces it (a deleted hit gone, a new hit present); nothing is asked again while a request is in flight or during the back-off. (Amended in review round 1, approved by Aleonor1.)
5. Lookup test: a path published in this process is found by `lookup` with the same candidate `search` gave; an unknown `file:` id, a non-file id, and a path evicted past 5,000 give `None`.
6. Engine test: a file found only through Everything ranks among other results by tier like any file, and a usage record for its id raises it on the next search for the same query.
7. Speed and safety: `search` never blocks on the shell thread (a test holds `next_request` and shows `search` still returns at once); `Debug` of the provider prints no path or query.
8. Windows CI test (`cfg(windows)`, the Windows job, where Everything is not installed): the adapter reports "not available" within the timeout and the thread keeps running; Windows-target clippy clean with the new dependency.
9. Manual-test rows (Windows, Everything installed): a file on another drive is found within about a second and opens with Enter, Shift+Enter reveals it; a file in Documents is listed once, not twice; quitting Everything leaves only own-index results and no error; starting Everything again brings whole-disk results back within about 10 s without restarting quickbar; `useEverything: false` plus restart stops all Everything queries; Everything's own search history does not show quickbar's queries (if it does, note it in README).
10. Gates and the test quality gate green (diff coverage at least 95%, baseline kept).

## Hand-over

On Windows: install Everything from voidtools (free) with the "Everything Service" option, keep it running, then run the manual-test rows of this story.

Known upstream issue (everything-ipc 0.1.4, `wm` `query()`): the crate posts a query before it stores the reply's sender, so an answer that arrives first is dropped. The request then times out after 1 s, quickbar backs off for 10 s, and the log shows "Everything not available: query timed out" followed by "Everything available". This is rare and fixes itself. Nothing in quickbar changes for it, and no upstream issue was filed from this run. A transient timeout, this race included, also clears Everything's rows for the 10 s back-off.

Known limit: a file inside a hidden folder whose name does not start with a dot (for example `C:\ProgramData`; `AppData` is already left out by the default `fileExcludes`) is still listed when its own attributes are plain, because Everything reports only the item's own attributes. No code handles it.

## Delivery log

- 2026-12-16 impl-QB-21: In Progress on branch `story/QB-21-everything-search` from `epic/EPIC-2-quickbar-v2` at 197b890 (standing approval of Aleonor1 for this build).
- 2026-12-16 impl-QB-21: PR #24 opened against `epic/EPIC-2-quickbar-v2` on head a5163fe (epic merged at 4b0f9d8); gates and test quality gate green on a5163fe; Windows CI green on adf2cb0 (run 49762274217: Build Windows, Gates Linux; both platform::everything tests passed). In Review under the standing approval from Aleonor1.
- 2026-12-16 impl-QB-21: review round 1 (REVISE at f851a45). Merged the epic at 689fa29 (QB-22). Finding 3: `*` and `?` are now dropped from words and exclude names. Finding 4: two Windows tests now run against a fake Everything window, one that never answers and one whose database is not loaded. Finding 5: recorded in the hand-over as a known upstream issue. `ui/src/ipc.ts` is added to shared_files. Findings 1 (cache expiry, which would amend criterion 4 and the scope line) and 2 (hidden and system items) are a behaviour change beyond the spec and a change to an acceptance criterion. Both wait for Aleonor1's own decision.
- 2026-12-16 impl-QB-21: Aleonor1 approved findings 1 and 2 of review round 1 in her own words, through AskUserQuestion in the coordinator session; the coordinator relayed her answers verbatim.
  - Cache: "Reîmprospătare la 10 s (Recommended)" ("Rezultatele mai vechi de 10 s rămân pe ecran, dar se cer din nou de la Everything și se înlocuiesc. Dacă Everything se închide, rezultatele lui dispar din listă.").
  - Hidden items: "Ascunde ascunse și de sistem (Recommended)" ("Nu apar fișierele ascunse, cele de sistem și cele care încep cu punct. Lista rămâne curată.").
  - Built: the `search` and `failed` scope lines and criterion 4 are amended as approved, and the core drops hidden (0x2), system (0x4) and dot-named hits (`hit` gives `None`, so they never reach `publish`). README and manual rows 12 and 13 cover both.
- 2026-12-16 impl-QB-21: review round 3 (PASS at dd53807, thread 6 Minor). A plain file inside a dot-named folder (`~\.ssh\id_rsa`) was still listed. `hit` now also drops a hit when a folder on its path starts with a dot, as the own index never walks into one. The coordinator judged this inside Aleonor1's approved answer: her question named "folderul .ssh", and she chose "Nu apar fișierele ascunse, cele de sistem și cele care încep cu punct.". The check is in `hit`, not a `!"\."` term in `query_text`, because criterion 1 lists the exact exclude terms. Files under hidden folders that are not dot-named (AppData) stay a known limit (hand-over). The hand-over also says that a transient timeout clears Everything's rows for the back-off.
* 2026-12-16 coordinator: QA PASS and review PASS at c1d757c after three rounds (round 1: cache refresh and hidden items, decided by Aleonor1: "Reîmprospătare la 10 s (Recommended)", "Ascunde ascunse și de sistem (Recommended)"; round 3: files inside dot-named folders); Windows CI run 49772939016 green on c1d757c; merged into epic/EPIC-2-quickbar-v2 as 8144441 (local PR #24). Manual rows "QB-21 Everything" 1 to 13 stay open for the Windows hand-over with Everything installed.
