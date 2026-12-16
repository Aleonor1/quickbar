# Changelog

All notable changes to quickbar. Versions follow semver.

## [Unreleased]

- QB-18 The last copies under the bar: with nothing typed, the bar lists your 10 newest copied texts in a "Clipboard" group right under the box, above your recent items ("Recent"); a click or Enter puts the text back on the clipboard and hides the bar. `clipboardOnEmptyBar` in `settings.json` sets how many (0 hides them, for example while sharing your screen). The history stays in memory only.
- QB-22 Automatic updates: an installed quickbar checks GitHub Releases a minute after it starts and then daily, downloads a newer `quickbar-setup.exe`, installs it only when its SHA-256 matches GitHub's digest, silently and while the bar is hidden, then restarts and says which version now runs. "Check for quickbar updates" (type `update`) and the tray item "Check for updates" check on demand; a portable copy is only told about the new version; `autoUpdate: false` turns the automatic check off.

## [0.2.0] - 2026-12-14

- QB-17 Release hardening: the release workflow now hands its write token only to the step that publishes the release, and the checkout no longer stores it, so the install scripts and build scripts of dependencies cannot read it.
- QB-15 App icons: app results (classic programs and Microsoft Store apps) show the app's own icon instead of the generic glyph. Icons are read from Windows in the background and cached in `%LOCALAPPDATA%\dev.quickbar.app\icons\`, so typing and showing the bar stay as fast as before and icons are there at once after a restart; an app without a usable icon keeps the glyph.
- QB-16 Releases: pushing a tag such as `v0.1.0`, or publishing a release in the GitHub web UI, builds quickbar on Windows and attaches to a GitHub Release (created if needed) `quickbar-setup.exe` and `quickbar-portable.exe`, so `https://github.com/Aleonor1/quickbar/releases/latest/download/quickbar-setup.exe` always downloads the newest installer without a login; a tag that does not match the version in `src-tauri/tauri.conf.json` publishes nothing. The README Install section now starts from that link.
- QB-11 Faster empty bar: recent items are found by id instead of re-running every search, searches run off the window's thread, and clipboard copies or file changes no longer trigger a search while the bar is hidden, so Alt+Space stays instant with a large file index.
- QB-10 Ranking fix: a file no longer outranks an app or command that matches what you typed better (before any use, `note` lists Notepad above a recently changed `notes.txt`, `zo` lists Zoom above `ZoomInstaller.exe`); recent changes and path length now order only files that match equally well.
- QB-12 A web search or address that fails to open no longer writes what you typed to the log; the log names the kind of result and the error.
- QB-6 Clipboard history: type `clip` (or `clip <word>`) to list the last texts you copied, newest first; Enter copies one back; "Clear clipboard history" empties the list. Kept in memory only, never logged, and skipped for password managers.
- QB-4 Web search and system commands: any text ends with a "Search <engine> for ..." result that opens your browser, a typed web address opens directly, and lock, sleep, restart, shut down, sign out, and empty Recycle Bin are searchable (the destructive ones ask for a second Enter).
- QB-2 Apps provider: typing part of an app's name lists installed apps from the Start menu shortcuts at once and from `Get-StartApps` (Microsoft Store apps) a moment later, refreshed every 10 minutes; Enter starts the app, Shift+Enter shows a classic app's shortcut in Explorer.
- QB-3 Calculator: typing an expression such as `12*7+3` shows `= 87` as the first result and Enter copies the value; supports `+ - * / ^ %`, parentheses, `sqrt abs round floor ceil ln log sin cos tan`, `pi`, `e`, and a decimal comma.
- QB-1 Foundation: Alt+Space shows a resident search bar; typing ranks results by match, learned picks, and recent use (diacritics ignored); Enter runs, Shift+Enter runs the alternate action, Esc clears then hides; quickbar commands to quit, open settings, and reload settings; `settings.json` with defaults; a demo backend for the UI in a plain browser.
- QB-5 File index: files and folders under Desktop, Documents, and Downloads (or `fileRoots`) are searchable by name, diacritics ignored, ranked by match, recent changes, and path length; Enter opens a file and Shift+Enter shows it in File Explorer; the index is kept current while quickbar runs.
- QB-7 Tray, launch at login, single instance, window effects: a tray icon with a menu (open, launch at login, settings, quit), one running copy at a time, autostart that follows `launchAtLogin` in `settings.json`, a Mica or acrylic backdrop on Windows 11 and 10, and a notification when the hotkey is taken by another app.
- Project scaffold: Tauri 2 shell, Rust core crate, TypeScript UI, unit, coverage, and end-to-end tooling, Windows CI build.
