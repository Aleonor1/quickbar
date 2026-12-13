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

## QB-4 Web search and system commands

Do the sleep and Recycle Bin steps on a PC where you can wake it and where the bin holds files you do not need. Do the restart steps with your work saved.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Show the bar and type `ce mai faci & 100%`. | The last row is `Search Google for "ce mai faci & 100%"`, with `www.google.com` under it. |
| 2 | Press Enter on that row. | The default browser opens a Google search for exactly `ce mai faci & 100%`, and the bar hides. Type `școală`: the search is for `școală`, accents kept. |
| 3 | Type `github.com`. | The first row is `Open https://github.com`; the web search row is still last. Enter opens github.com in the default browser. |
| 4 | Type `lock` and press Enter. | The first row is Lock. The PC locks at once, with no confirmation. Unlock it. |
| 5 | Type `sleep` and press Enter. | The first row is Sleep. The bar hides first, then the PC goes to sleep with no confirmation (not hibernate). The bar is not showing when you wake the PC; show it again and it still works. |
| 6 | Put a file in the Recycle Bin. Type `trash` and press Enter. | The first row is Empty Recycle Bin. The footer says "Press Enter again to empty the Recycle Bin" and the bar stays open. |
| 7 | Press Enter again within 5 seconds. | The Recycle Bin is empty, with no Windows dialog and no sound, and the bar hides. Run the command again on the empty bin: no error appears. |
| 8 | Type `reboot`. | Restart is the first row. Press Enter once: the footer says "Press Enter again to restart" and the PC does not restart. |
| 9 | Press Esc, then Esc again. | The first Esc clears the text, the second hides the bar. The PC does not restart. |
| 10 | Show the bar, type `restart`, press Enter, wait 6 seconds, press Enter. | The footer asks again instead of restarting (the confirmation lasts 5 seconds). |
| 11 | Type `power`. | Shut down is the first row. |
| 12 | Press Enter once, then Esc. | The footer says "Press Enter again to shut down" and nothing happens to the PC. |
| 13 | Type `log off`. | Sign out is the first row. |
| 14 | Press Enter once, then Esc. | The footer says "Press Enter again to sign out" and nothing happens to the PC. |
| 15 | Change `webSearchName` and `webSearchUrl` in `settings.json` to another engine, quit and start quickbar, and type any text. | The last row names the new engine and its host. Reloading settings does not change it: restart quickbar. |

## QB-3 Calculator

| # | Step | Expected |
| --- | --- | --- |
| 1 | Show the bar and type `12*7+3`. | The first result is `= 87` with the subtitle "Calculator · Enter to copy", above any app match. |
| 2 | Press Enter, then paste into Notepad with Ctrl+V. | The bar hides and Notepad receives `87`. |
| 3 | Type `10,5*2`, press Enter, paste. | `21` is pasted. |
| 4 | Type `1/0`, then `2+`, then `chrome`. | No calculator result appears for any of them. |
| 5 | Type `calc`, run the Windows Calculator app, then show the bar with an empty query. | The calculator answer from step 1 is not listed as a recent item. |
