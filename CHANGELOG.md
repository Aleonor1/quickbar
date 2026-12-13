# Changelog

All notable changes to quickbar. Versions follow semver.

## [Unreleased]

- QB-4 Web search and system commands: any text ends with a "Search <engine> for ..." result that opens your browser, a typed web address opens directly, and lock, sleep, restart, shut down, sign out, and empty Recycle Bin are searchable (the destructive ones ask for a second Enter).
- QB-3 Calculator: typing an expression such as `12*7+3` shows `= 87` as the first result and Enter copies the value; supports `+ - * / ^ %`, parentheses, `sqrt abs round floor ceil ln log sin cos tan`, `pi`, `e`, and a decimal comma.
- QB-1 Foundation: Alt+Space shows a resident search bar; typing ranks results by match, learned picks, and recent use (diacritics ignored); Enter runs, Shift+Enter runs the alternate action, Esc clears then hides; quickbar commands to quit, open settings, and reload settings; `settings.json` with defaults; a demo backend for the UI in a plain browser.
- Project scaffold: Tauri 2 shell, Rust core crate, TypeScript UI, unit, coverage, and end-to-end tooling, Windows CI build.
