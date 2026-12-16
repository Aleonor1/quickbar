# quickbar

An instant, Spotlight-style launcher for Windows. Press **Alt+Space**, type, press **Enter**.

- Apps from the Start menu and the Microsoft Store
- Files in your Desktop, Documents, and Downloads folders, kept current as they change
- Calculator, web search, system commands (lock, sleep, restart, empty the Recycle Bin)
- Clipboard history, in memory only, with your last copies right under the bar
- Fuzzy matching that ignores diacritics ("scoala" finds "Școala") and learns what you use most

Tested in a release build with up to 200,000 indexed files (the default `fileMaxEntries`), 400 apps, and 50 clipboard items of 100 KB on a 4-core PC: a keystroke takes about 1 ms with 10,000 files (11 ms for `clip`) and 17 to 38 ms with 200,000, and the empty bar lists your 10 newest copies and your recent items in under 0.5 ms at any size. Searches run off the window's thread, so a slow one never delays Alt+Space. Lower `fileMaxEntries` in `settings.json` (it applies after a restart) if typing feels slow.

## Install

1. Download [quickbar-setup.exe](https://github.com/Aleonor1/quickbar/releases/latest/download/quickbar-setup.exe) (always the newest release, no login needed). All versions are on the [Releases page](https://github.com/Aleonor1/quickbar/releases); `quickbar-portable.exe` there is the same app as a single file, with no install.
2. Run it. The installer needs no admin rights: it installs for your user only.
3. The build is not code-signed yet, so Windows SmartScreen asks for confirmation the first time: choose "More info", then "Run anyway".

Later versions arrive by themselves. An installed quickbar checks GitHub Releases a minute after it starts and then once a day; when a newer version is out it downloads `quickbar-setup.exe`, checks that its SHA-256 equals the digest GitHub reports, and installs it silently while the bar is hidden. quickbar then restarts and a notification names the new version; your settings and learned picks stay. The update is not downloaded by a browser, so SmartScreen is not expected to ask again. The portable exe only tells you that a new version exists: download it from the Releases page.

To uninstall, open Windows Settings, Apps, find quickbar, and choose Uninstall.

Maintainers: a release is made by pushing a tag `v<version>` (it must equal the version in `src-tauri/tauri.conf.json`) or by publishing a release in the GitHub web UI (Releases, "Draft a new release", new tag, Publish). CI attaches the installer and the portable exe within about 15 minutes; a release made in the UI keeps its own title and notes.

## Use

| Key | Does |
| --- | --- |
| Alt+Space | Show or hide the bar (change it with `hotkey` in `settings.json`) |
| Up, Down | Move the selection |
| Enter | Run the selected result |
| Shift+Enter or Ctrl+Enter | Run its alternate action, such as showing a file in File Explorer |
| Esc | Clear the text, then hide the bar |

Type `settings` to open `settings.json`, `reload` to re-read it, and `quit` to exit quickbar.

With nothing typed, the bar lists the last texts you copied (10 by default), newest first, in a "Clipboard" group right under the box, and your recent items below them in a "Recent" group. Click a copy, or select it and press Enter, to put it back on the clipboard; the bar hides, ready for Ctrl+V. Type `clip` to see the whole history. The history stays in memory only.

App results show the app's own icon, read in the background and cached in `%LOCALAPPDATA%\dev.quickbar.app\icons\`; an app without a usable icon shows the generic app glyph.

Open windows are results too: type part of a window's title or of its program's name (`excel`, `chrome`) and Enter brings that window to the front, restoring it when minimized. A window is listed above the app of the same name ("Book1 - Excel", subtitle "Window · EXCEL.EXE", above the Excel app), unless you usually pick the app for what you typed. A window row shows the icon of its program, read in the background like app icons. Only the windows of the current virtual desktop are listed.

Files anywhere on the PC: quickbar indexes Desktop, Documents, and Downloads itself (or the `fileRoots` folders). While [Everything](https://www.voidtools.com/) (free, by voidtools) is running, quickbar also asks it for files and folders whose names match what you typed, on every drive. Files from your own folders are listed at once; Everything's arrive a moment later and join the list, each file listed once. Enter opens one and Shift+Enter shows it in File Explorer. To set it up, install Everything from voidtools, choose "Everything Service" in the installer (so it indexes your drives without running as administrator), and keep it running. Queries need at least 2 characters. The `fileExcludes` folders, the Windows folder, hidden and system items, and dot-named files and folders (with everything inside them) are left out. An answer is asked for again when it is 10 seconds old, so new and deleted files show up. quickbar talks to Everything only on this PC, through Everything's local IPC. Without Everything, or when it does not answer within a second, quickbar lists files from its own folders only, with no error. Set `useEverything` to `false` in `settings.json` to stop asking Everything.

## Tray and settings

quickbar runs from the tray and only one copy runs at a time: starting it again shows the bar. Left-click the tray icon to open the bar; right-click for the menu.

| Menu item | Does |
| --- | --- |
| Open quickbar | Shows the bar |
| Launch at login | Starts quickbar when you sign in to Windows (on by default); the choice is saved in `settings.json` as `launchAtLogin` |
| Open settings | Opens `settings.json` in your default editor |
| Check for updates | Checks GitHub Releases for a newer quickbar now and shows the answer as a notification |
| Quit | Exits quickbar |

The settings file is `%APPDATA%\dev.quickbar.app\settings.json`. If another app already uses the hotkey, quickbar shows a notification and keeps running: change `hotkey` in the file and type `reload` in the bar. On Windows 11 the bar uses the Mica backdrop and on Windows 10 acrylic.

Reloading re-applies only some keys. The rest are read when quickbar starts, so after changing them quit quickbar and start it again.

| Keys | When a change applies |
| --- | --- |
| `hotkey`, `maxResults`, `hideOnBlur` | On reload (type `reload` in the bar) |
| `webSearchName`, `webSearchUrl`, `fileRoots`, `fileExcludes`, `fileMaxEntries`, `clipboardHistorySize`, `clipboardOnEmptyBar` | After a restart of quickbar |
| `useEverything` | After a restart of quickbar |
| `launchAtLogin` | After a restart when edited in the file; the tray menu checkbox applies it at once |
| `autoUpdate` | After a restart of quickbar |

`clipboardOnEmptyBar` (default `10`) is how many of your newest copies the empty bar lists. Set it to `0` to list none, for example before you share your screen, since the bar then shows what you copied every time it opens.

The footer says "Settings reloaded" whenever there was no problem with the file or the hotkey, whichever keys you changed.

To check for a new version now, type `update` and run "Check for quickbar updates" (or use the tray item): the footer says "quickbar 0.3.0 is up to date." or which version installs when the bar closes. `autoUpdate` (default `true`) turns the automatic check at start and once a day on or off; the command and the tray item check either way.

Privacy: nothing leaves your PC except the web searches you run and the update check against GitHub Releases, which sends only quickbar's version (GitHub also sees your IP address, as with any request). Set `autoUpdate` to `false` to stop the automatic check.

## Develop

```bash
npm ci
npm run tauri dev        # the app with hot reload
cargo test --workspace   # Rust tests
npm test                 # UI tests
npx playwright test      # UI end-to-end tests in a browser, against the demo backend
scripts/coverage.sh      # merged coverage report at coverage/lcov.info
npx tauri build          # Windows installer (run on Windows)
```

See `CLAUDE.md` for the architecture rules.
