# Changelog

All notable changes to quickbar. Versions follow semver.

## [Unreleased]

- QB-6 Clipboard history: type `clip` (or `clip <word>`) to list the last texts you copied, newest first; Enter copies one back; "Clear clipboard history" empties the list. Kept in memory only, never logged, and skipped for password managers.
- QB-1 Foundation: Alt+Space shows a resident search bar; typing ranks results by match, learned picks, and recent use (diacritics ignored); Enter runs, Shift+Enter runs the alternate action, Esc clears then hides; quickbar commands to quit, open settings, and reload settings; `settings.json` with defaults; a demo backend for the UI in a plain browser.
- Project scaffold: Tauri 2 shell, Rust core crate, TypeScript UI, unit, coverage, and end-to-end tooling, Windows CI build.
