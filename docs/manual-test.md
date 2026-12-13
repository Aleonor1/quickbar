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

## QB-6 Clipboard history

| # | Step | Expected |
| --- | --- | --- |
| 1 | Copy three different texts in any app (for example "alpha", "beta", "gamma"), waiting a second between copies. Press Alt+Space and type `clip`. | The three texts are listed, newest first ("gamma" at the top), each with the clipboard glyph and a subtitle like "5 characters · copied just now". |
| 2 | Type `clip be`. | Only "beta" is listed. Type `clips`: no clipboard item is listed. |
| 3 | Select "alpha" under `clip` and press Enter. The bar hides. Paste into a text editor with Ctrl+V. | "alpha" is pasted. Show the bar and type `clip`: "alpha" is now at the top and listed once. |
| 4 | In a password manager that supports clipboard exclusion (for example KeePass or Bitwarden), copy a password. Show the bar and type `clip`. | The password does not appear. The earlier texts are unchanged. |
| 5 | Copy a text with only spaces or line breaks. | Nothing new is listed under `clip`. |
| 6 | Type `clear clipboard` and press Enter on "Clear clipboard history". Show the bar and type `clip`. | No item is listed. Copy a new text: it appears again. |
| 7 | Set `"clipboardHistorySize": 3` in `settings.json` and restart quickbar. Copy five different texts, then show the bar and type `clip`. | Only the newest three texts are listed. Set it back to `50`. |
| 8 | Quit quickbar, start it again, show the bar and type `clip`. | The earlier history is gone (it lives in memory only). Search `%APPDATA%\dev.quickbar.app\` and the log folder for a text you copied: it is nowhere. |
