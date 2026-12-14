---
id: QB-15
title: App results show the app's own icon
status: Done
effort: MEDIUM
epic: EPIC-1
depends_on: [QB-2, QB-11]
shared_files: [crates/quickbar-core/src/apps.rs, crates/quickbar-core/src/lib.rs, crates/quickbar-core/Cargo.toml, src-tauri/Cargo.toml, src-tauri/src/lib.rs, src-tauri/src/platform/mod.rs, ui/src/app.ts, ui/src/ipc.ts, ui/src/style.css, docs/manual-test.md, CHANGELOG.md]
track: full
models: {implementer: large, qa: standard, ui: standard, review: large}
---

# QB-15 App results show the app's own icon

Design: `docs/design/EPIC-1-quickbar-v1.md` (Icons, Decision 16). Requested by the human after the first epic review ("As vrea sa vad la aplicatii si iconitele"); moved from Later into this epic.

## Summary

Every app row (classic programs from Start menu shortcuts and Microsoft Store apps) shows the app's real icon instead of the generic app glyph. Icons are read in the background and kept on disk, so typing and showing the bar stay as fast as before, and after the first start icons are there at once.

## User Story

As a user, I see the familiar icon next to each app in the results, so I recognise the app before I read its name.

## Scope

**In:**
- Core (`quickbar-core`, platform independent, tested):
  - An icon source per app: `AppLaunch::Shortcut(path)` -> the shortcut path; `AppLaunch::AppsFolder(app_id)` -> `shell:AppsFolder\<app_id>`.
  - An icon store: holds the icon of an app as a `data:image/png;base64,...` string; loads saved PNGs from a cache folder at startup; saves new ones there (one file per source, the file name a stable hash of the source string, so it is the same across runs and platforms); never panics on a missing, unreadable or corrupt file (that icon is simply absent).
  - `png_from_bgra(width, height, pixels)`: encodes 32-bit premultiplied BGRA rows (top-down, as Windows returns them) as an RGBA PNG (un-premultiplied); rejects a buffer of the wrong length; a fully transparent image counts as "no icon".
  - `AppsProvider` fills `ResultItem.icon` from the icon store in `search` and in `lookup` (one place builds the item, so both always agree); a missing icon stays `None`.
  - Background icon work as a function the shell calls on its own thread: for each app without a stored icon, ask the extractor (a closure the shell supplies, `Fn(&str) -> Option<Vec<u8>>` returning PNG bytes or the BGRA image), store and save the result; then, once per process start, refresh every stored icon in the background so a changed app icon is picked up. Report whether anything changed, so the shell emits one `quickbar://index-updated` per batch, not per icon.
- Shell (`src-tauri`, Windows only, behind `cfg(windows)`; a no-op elsewhere):
  - `platform/icons.rs`: on a dedicated thread with COM initialised (apartment threaded), get each icon through `SHCreateItemFromParsingName` and `IShellItemImageFactory::GetImage` at 64x64 with `SIIGBF_ICONONLY` (plus `SIIGBF_BIGGERSIZEOK`), read the bitmap with `GetDIBits` as 32-bit top-down BGRA, free every handle (`DeleteObject`), and hand the pixels to the core encoder. Any failure returns `None` for that app and is logged once, never a panic. Use the `windows` crate (Microsoft's) for the COM interface; keep `windows-sys` for the rest.
  - Cache folder: `%LOCALAPPDATA%\dev.quickbar.app\icons\`.
  - Start the icon work after the apps index is first published and after each 10-minute refresh (only new apps need work then); it never runs on the keystroke path or the show path.
  - A Windows-only test (`#[cfg(windows)]`, runs in the CI Windows job) extracts the icon of `%SystemRoot%\System32\notepad.exe` and checks it is a PNG of at least 32x32 with visible pixels, and that a source that does not exist gives `None`.
- UI (`ui/src`):
  - A row whose item has `icon` shows it as an image (24x24 CSS pixels, decorative: empty `alt`, `aria-hidden`) in the glyph's place; any other row keeps its glyph. If the image fails to load, the glyph comes back.
  - The demo backend gives a few sample apps an icon (small inline data URLs) and leaves at least one app without one, so both paths can be seen and tested in a browser.
- `docs/manual-test.md`: rows for a classic app icon, a Store app icon (for example Calculator), an app without a usable icon (glyph), icons present at once after a restart, and no lag while icons load on the first start after install.
- README: one line that app icons are shown and where they are cached.

**Out:** icons for files and folders (Later), icons for system commands and quickbar commands (they keep their glyphs), icons inside the tray menu, icon theming for dark mode.

## Acceptance Criteria

1. `png_from_bgra` round-trip test: a known 2x2 premultiplied BGRA buffer (opaque, half-transparent, fully transparent pixels) encodes to a PNG that decodes back to the expected RGBA values; a wrong-length buffer is rejected; an all-transparent image yields no icon.
2. Icon store tests over a temporary folder: a saved icon loads back after a new store is created on the same folder (restart); the file name for a source is stable (fixed expected value in the test); a corrupt or unreadable file and a missing folder give no icon and no panic.
3. `AppsProvider` test: an app with a stored icon carries `icon: Some("data:image/png;base64,...")` in both `search` and `lookup`, identical; an app without one carries `None`; the icon source of a shortcut app is its path and of a Store app `shell:AppsFolder\<app_id>`.
4. Background work test with a counting fake extractor: missing icons are asked once each; already stored ones are not asked again in the same pass; the once-per-start refresh asks each stored source once more and replaces only changed icons; an extractor returning `None` leaves the glyph; the work reports a change only when an icon was added or replaced.
5. Speed: no icon work on the search or show path. A test proves `search` and the empty query never call the extractor; a release probe (as in QB-11) shows the keystroke and empty-query timings unchanged within noise at 10,000 files with 300 apps that have icons, and records the IPC payload size of a full result list.
6. Windows: the `cfg(windows)` notepad test passes in the CI Windows job; `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings` is clean.
7. UI: Vitest covers icon shown, glyph when absent, glyph back after an image error; an end-to-end test against the demo backend sees an icon on an app row and a glyph on a row without one; axe reports no violation with icons shown, light and dark; a screenshot of a result list with icons is attached to the pull request.
8. No behaviour outside the feature changes: ranking, ids, actions, recent items and every existing test stay as they are (an existing test is edited only where a new `icon` value is now expected, and the pull request names each one).
9. Gates and the test quality gate green (diff coverage at least 95%; the shell glue is outside coverage by the binding's scope).

## Hand-over

On Windows, after installing the build of this head: the app rows show icons (classic and Store), and after quitting and starting again the icons are there at once (manual-test rows).

## Delivery log
- 2026-12-14 impl-QB-15: In Progress on story/QB-15-app-icons from epic/EPIC-1-quickbar-v1 at 16cd507.
- 2026-12-14 impl-QB-15: pull request #18 opened against epic/EPIC-1-quickbar-v1 (head 860fb10; CI run 49231664563 green on Linux and Windows, notepad icon test passed), status In Progress to In Review. Routine write under the standing approval from Aleonor1 for QB-15.
- 2026-12-14 impl-QB-15: review round 2 on PR #18 (review REVISE at d42fc94): stored icons scaled down to at most 64x64, a source without an icon retried on each index pass, save errors returned and logged once, extractor panics counted as no icon, COM paired with CoUninitialize and saved icons loaded even without COM; manual-test row 4 corrected and row 9 added. Status stays In Review.
- 2026-12-14 qa-QB-15, ui-QB-15, review-QB-15: PASS on 7640bf8 (round 2; Windows CI run 49236617794 green, notepad icon returned and stored at 64x64). Known limitation: the release profile has panic = "abort", so the extractor's catch_unwind protects dev and test builds only.
- 2026-12-14 coordinator: merged into epic/EPIC-1-quickbar-v1 as 367e466 (PR #18, qa, ui and review PASS on 7640bf8). Done.
