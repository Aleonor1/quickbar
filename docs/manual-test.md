# Manual test on Windows

What only a person can check on a real Windows desktop. Run it on the build from CI (`quickbar-windows` artifact) before a release. Each story adds its own section.

Settings and usage live in `%APPDATA%\dev.quickbar.app\` (`settings.json`, `usage.json`); the log is in `%LOCALAPPDATA%\dev.quickbar.app\logs\`.

## QB-1 Foundation

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start quickbar for the first time. | No window appears. `settings.json` exists with every default key (`"hotkey": "Alt+Space"`, `"maxResults": 8`, ...). |
| 2 | Press Alt+Space. | The bar appears at once on the monitor under the mouse pointer, centred horizontally, its top at a quarter of the screen height, with the search box focused and empty. It is not in the taskbar and stays above other windows. |
| 3 | Press Alt+Space again. | The bar hides. |
| 4 | Show the bar, type `x`, press Esc, then Esc again. | The first Esc clears the text; the second hides the bar. |
| 5 | Show the bar and click another window. | The bar hides (`hideOnBlur` is true by default). |
| 6 | Set `"hideOnBlur": false` in `settings.json`, type `reload`, press Enter, then click another window. | The footer says "Settings reloaded" and the bar stays open on blur. Set it back to `true` and reload. |
| 7 | Set `"hotkey": "Ctrl+Alt+Q"`, reload settings, press Alt+Space, then Ctrl+Alt+Q. | Alt+Space does nothing; Ctrl+Alt+Q shows the bar. Set it back to `Alt+Space` and reload. |
| 8 | Break `settings.json` (delete a closing brace), reload settings. | The footer shows a message that the file was ignored and defaults are used; the log has the same warning. Fix the file. |
| 9 | Type `settings`, select "Open quickbar settings", press Enter. | `settings.json` opens in the default editor for JSON files and the bar hides. |
| 10 | Type `rel` and run "Reload quickbar settings". Quit quickbar (type `quit`, Enter), start it again, and show the bar. | The empty bar lists "Reload quickbar settings" as a recent item: usage survived the restart. Typing `rel` lists it first. |
| 11 | Type `quit` and press Enter. | "Quit quickbar" is the first result; quickbar exits and no quickbar process is left in Task Manager. |
| 12 | Hide and show the bar 20 times quickly with Alt+Space. | It never lags or shows a stale query; each show starts empty and focused. |
| 13 | Show the bar and press Alt+F4. | The bar hides and quickbar keeps running: Alt+Space shows it again. |
| 14 | Set `"hotkey": "Ctrl+Nope"`, reload settings, then press Alt+Space. | The footer says the hotkey was not registered and that Alt+Space still opens quickbar; Alt+Space still works. Set it back to `Alt+Space` and reload. |
| 15 | Quit quickbar, set `"hotkey": "Ctrl+Nope"`, start quickbar, press Alt+Space. | The bar appears: an invalid hotkey at startup falls back to Alt+Space, and the log has the warning. Set it back to `Alt+Space`. |

## QB-2 Apps provider

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start quickbar, show the bar at once, and type the name of a classic desktop app from the Start menu (for example `notepad`). | The app is listed with the subtitle "Application", within a second of starting quickbar. |
| 2 | Press Enter on it. | The app starts and the bar hides. |
| 3 | Type the name of a Store app (for example `calculator`) a few seconds after startup, and press Enter. | "Calculator" is listed and starts through `explorer.exe`; no console window flashes. |
| 4 | Type `uninstall`. | No Start menu uninstaller shortcut is listed. |
| 5 | With a classic app selected, press Shift+Enter. | Explorer opens with the shortcut file selected. A Store app has no alternate action: Shift+Enter starts it. |
| 6 | Type `chr`, run "Google Chrome" (or any app that is not first), reopen the bar, and type `chr` again. | The app you ran is now first. |
| 7 | Install a new classic app or Store app, wait up to 10 minutes without restarting quickbar, and type its name. | It is listed, and a list already on screen refreshes by itself. |
| 8 | Disable PowerShell (for example rename `powershell.exe` in a test VM) and restart quickbar. | Classic apps still list; Store-only apps do not; the log has a "Get-StartApps" warning and nothing crashes. |

## QB-3 Calculator

| # | Step | Expected |
| --- | --- | --- |
| 1 | Show the bar and type `12*7+3`. | The first result is `= 87` with the subtitle "Calculator · Enter to copy", above any app match. |
| 2 | Press Enter, then paste into Notepad with Ctrl+V. | The bar hides and Notepad receives `87`. |
| 3 | Type `10,5*2`, press Enter, paste. | `21` is pasted. |
| 4 | Type `1/0`, then `2+`, then `chrome`. | No calculator result appears for any of them. |
| 5 | Type `calc`, run the Windows Calculator app, then show the bar with an empty query. | The calculator answer from step 1 is not listed as a recent item. |
