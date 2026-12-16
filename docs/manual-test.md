# Manual test on Windows

What only a person can check on a real Windows desktop. Run it on the build from CI (`quickbar-windows` artifact) before a release. Each story adds its own section; the epic section comes first.

Settings and usage live in `%APPDATA%\dev.quickbar.app\` (`settings.json`, `usage.json`); the log is in `%LOCALAPPDATA%\dev.quickbar.app\logs\`.

## EPIC-1 journeys

Run these with every provider live, on a real Windows profile: Desktop, Documents, and Downloads hold real content (hundreds of files, a few thousand if you have them, including a recently downloaded installer), several apps are installed, and some text is on the clipboard. Start quickbar fresh and wait about a minute so the app and file indexes are built. Save your work first: J5 restarts the PC.

| # | Step | Expected |
| --- | --- | --- |
| J1 | Show the bar, type `note`, press Enter. | Notepad is the first result; it starts and the bar hides. |
| J1b | Download an installer whose name starts like an installed app (for example `notepad-setup.exe` in Downloads, saved in the last minutes), then show the bar and type `note`. Then set the installer's modified date back, for example in PowerShell `(Get-Item <path>).LastWriteTime = (Get-Date).AddDays(-8)` (or use an installer that is already a week old), wait a few seconds for the index to update, and type `note` again. | The installed app is first and the installer file is below it, both times. |
| J2 | Type part of a document name from Documents, once with and once without diacritics (for example `scoala` for `școală.docx`). | The file is listed with its folder in both cases. Enter opens it; Shift+Enter shows it in File Explorer. |
| J3 | Type `12*7+3`. | The first result shows `= 87`. Enter copies 87; paste it in another app to check. |
| J4 | Type any text such as `ce mai faci`. | The last result is `Search Google for "ce mai faci"`; Enter opens the default browser on that search and the bar hides. |
| J5 | Type `lock` and press Enter, unlock, then type `sleep` and press Enter and wake the PC. Last, type `restart`, press Enter, then Enter again. | Lock and sleep run at once with no confirmation. For restart, the first Enter only asks to press Enter again; the second restarts Windows. After the PC restarts, start quickbar and wait about a minute for the indexes before J6. |
| J6 | Copy three different texts in other apps, show the bar, type `clip`, then `clip` plus a word from one of them. | The texts are listed newest first; the second query lists only the matching one. Enter puts the text back on the clipboard and Ctrl+V pastes it. |
| J7 | Type `chr` (or another query with several matches), pick the same result that is not first, three times in a row. Show the bar and type the query again. | The picked result is now first for that query. Quit quickbar (`quit`), start it, and type the query again: it is still first. |
| J8 | Show the bar and type `x`. Press Esc, then Esc again. Show it and click another window. Show it and press Alt+Space. | The first Esc clears the text; the second hides the bar. Clicking elsewhere hides it. Alt+Space while it is visible hides it. |
| L1 | With Documents holding many thousands of files and a few results used before, copy text in another app about once a second for a minute while you press Alt+Space to show and hide the bar every few seconds. | Every show is at once, with no wait after a copy, and the box is empty and focused each time with the recent items listed. |
| L2 | With Documents holding many thousands of files, type a query one letter at a time (for example `report 12`). | Every keystroke updates the list at once, with no pause that you can see. |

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

## QB-5 File index

Files and folders under Desktop, Documents, and Downloads (or `fileRoots`). The index lives in memory and is rebuilt at every start.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start quickbar, wait a few seconds, then save a new file named `Raport Școală test.txt` on the Desktop. Within 2 seconds show the bar and type `raport scoala`. | The file is listed with kind File, and its subtitle shows the parent folder as `~\Desktop`. |
| 2 | With the bar showing the result from step 1, press Enter. | The file opens in its default app and the bar hides. |
| 3 | Search for the file again and press Shift+Enter. | File Explorer opens with the file selected, and the bar hides. |
| 4 | Rename the file to `Plan final.txt` in Explorer. Within 2 seconds search `plan final`, then search `raport scoala`. | `Plan final.txt` is listed; the old name no longer is. |
| 5 | Delete `Plan final.txt` (send it to the Recycle Bin) and search `plan final` within 2 seconds. | It is no longer listed. |
| 6 | Create a folder `Alpha Folder` on the Desktop and search `alpha`. | It is listed with kind Folder; Enter opens it in Explorer. |
| 7 | Mark a file on the Desktop hidden (Properties, Hidden) and search for its name. | It is not listed. A file inside a folder marked hidden is not listed either. |
| 8 | Create `Desktop\node_modules\leftover.js` and a file nested 14 folders deep, then search `leftover` and the deep file's name. | Neither is listed. |
| 9 | Copy 200 files into `Documents\Bulk` at once, then search for one of them. | It is listed within 2 seconds and the bar never freezes while the copy runs. |
| 10 | Set `fileRoots` to a single folder in `settings.json` and restart quickbar. | Only entries under that folder are listed; Desktop files are not. Set `fileRoots` back to `[]`. |

## QB-7 Tray, launch at login, single instance, window effects

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start quickbar and look at the notification area (open the hidden icons if needed). | A quickbar icon is there. Hovering it shows "quickbar (Alt+Space)". |
| 2 | Left-click the tray icon. | The bar appears, focused, as with Alt+Space. |
| 3 | Right-click the tray icon. | The menu lists "Open quickbar", "Launch at login" (checked by default), "Open settings", and "Quit". |
| 4 | Choose "Open quickbar". | The bar appears. |
| 5 | Choose "Open settings". | `settings.json` opens in the default editor. |
| 6 | Start `quickbar.exe` a second time while the first runs. | The existing bar appears and no second process or tray icon is created (Task Manager shows one quickbar). |
| 7 | With the bar hidden, start `quickbar.exe` again. | The bar appears; still one process. |
| 8 | Open Task Manager, Startup apps. | quickbar is listed and enabled while "Launch at login" is checked. |
| 9 | Uncheck "Launch at login" in the tray menu. | quickbar is gone from Startup apps (or shown as disabled or absent in the registry key `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`); `settings.json` has `"launchAtLogin": false` and every other key is unchanged, custom keys included. |
| 10 | Check it again, then sign out and back in. | quickbar starts on its own and the tray icon is there; `settings.json` has `"launchAtLogin": true`. |
| 11 | Set `"launchAtLogin": false` by hand, quit and start quickbar. | The tray item is unchecked and quickbar is not in Startup apps. Set it back to `true`. |
| 12 | Press Alt+Space on Windows 11. | The bar shows the Mica backdrop (the wallpaper tint shows through the panel). |
| 13 | Press Alt+Space on Windows 10 (1809 or later). | The bar shows the acrylic blur behind a translucent panel. |
| 14 | Hold another program's use of Alt+Space (for example start a second tool that registers it), then start quickbar. | A balloon says "Alt+Space is in use by another app. Change it in settings."; the log has a warning; the tray menu still works and "Quit" exits. |
| 15 | In the conflict case of row 14, hover the tray icon. | The tooltip reads "quickbar (Alt+Space)" (the configured hotkey), never "quickbar ()". |
| 16 | Set `"hotkey": "Ctrl+Nope"`, quit and start quickbar. | The balloon says "Ctrl+Nope is not a valid hotkey. Change it in settings." (not "in use"); the bar still opens with Alt+Space; the tooltip reads "quickbar (Alt+Space)". |
| 17 | Set `"hotkey": "Ctrl+Alt+Q"`, type `reload` in the bar and run it, then hover the tray icon. | The tooltip reads "quickbar (Ctrl+Alt+Q)". Set it back to `Alt+Space` and reload. |
| 18 | Choose "Quit" from the tray menu. | quickbar exits and no process is left; the tray icon disappears. |

## QB-3 Calculator

| # | Step | Expected |
| --- | --- | --- |
| 1 | Show the bar and type `12*7+3`. | The first result is `= 87` with the subtitle "Calculator · Enter to copy", above any app match. |
| 2 | Press Enter, then paste into Notepad with Ctrl+V. | The bar hides and Notepad receives `87`. |
| 3 | Type `10,5*2`, press Enter, paste. | `21` is pasted. |
| 4 | Type `1/0`, then `2+`, then `chrome`. | No calculator result appears for any of them. |
| 5 | Type `calc`, run the Windows Calculator app, then show the bar with an empty query. | The calculator answer from step 1 is not listed as a recent item. |

## QB-6 Clipboard history

| # | Step | Expected |
| --- | --- | --- |
| 1 | Copy three different texts in any app (for example "alpha", "beta", "gamma"), waiting a second between copies. Press Alt+Space and type `clip`. | The three texts are listed, newest first ("gamma" at the top), each with the clipboard glyph and a subtitle like "5 characters · copied just now". |
| 2 | Type `clip be`. | Only "beta" is listed. Type `clips`: no clipboard item is listed. |
| 3 | Select "alpha" under `clip` and press Enter. The bar hides. Paste into a text editor with Ctrl+V. | "alpha" is pasted. Show the bar and type `clip`: "alpha" is now at the top and listed once. |
| 4 | In a password manager that supports clipboard exclusion (for example KeePass or Bitwarden), copy a password. Show the bar and type `clip`. | The password does not appear. The earlier texts are unchanged. |
| 4b | In a source that sets `CanIncludeInClipboardHistory` to 1 (for example Windows' own clipboard history copy of a text from Notepad, or a tool that sets the format), copy a text. | The text is listed: only a value of 0, or the exclude format, hides content. |
| 5 | Copy a text with only spaces or line breaks. | Nothing new is listed under `clip`. |
| 6 | Type `clear clipboard` and press Enter on "Clear clipboard history". Show the bar and type `clip`. | No item is listed. Copy a new text: it appears again. |
| 7 | Set `"clipboardHistorySize": 3` in `settings.json` and restart quickbar. Copy five different texts, then show the bar and type `clip`. | Only the newest three texts are listed. Set it back to `50`. |
| 8 | Quit quickbar, start it again, show the bar and type `clip`. | The earlier history is gone (it lives in memory only). Search `%APPDATA%\dev.quickbar.app\` and the log folder for a text you copied: it is nowhere. |

## QB-18 Clipboard under the bar

| # | Step | Expected |
| --- | --- | --- |
| 1 | Copy three different texts in any app (for example "alpha", "beta", "gamma"), waiting a second between copies, after running at least one app from the bar. Press Alt+Space. | Under the box a "Clipboard" header lists the three texts, newest first ("gamma" at the top, selected), each with the clipboard glyph and a subtitle like "5 characters · copied just now"; a "Recent" header below lists the recent items. Copy twelve more texts and show the bar again: at most 10 copies are listed. |
| 2 | Click "beta" (or press Down to it and Enter). The bar hides. Paste into a text editor with Ctrl+V. | "beta" is pasted. Show the bar again: "beta" is now the first copy, listed once. |
| 3 | In PowerShell run `Start-Sleep 3; Set-Clipboard 'delta'` and press Alt+Space at once, leaving the bar empty. | Within a few seconds "delta" appears at the top of the Clipboard group by itself, without typing. |
| 4 | Press Down from the last copy, then Up from the first row. | Down moves into the Recent group, skipping its header; Up from the first row wraps to the last row. The list scrolls when there are more than 8 rows, and the bar never grows taller than 8 rows. |
| 5 | In a password manager that supports clipboard exclusion (for example KeePass or Bitwarden), copy a password. Show the bar. | The password is not listed under Clipboard. |
| 6 | Set `"clipboardOnEmptyBar": 0` in `settings.json`, restart quickbar, copy a text, and show the bar. | No Clipboard group and no headers: only the recent items. Typing `clip` still lists the copy. Set it back to `10` (or remove the key) and restart. |
| 7 | Copy a single space (for example in Notepad), quit quickbar, start it again, and show the bar before copying anything else. | Only the recent items are listed, with no header (quickbar reads the clipboard once at start, and a space is not kept). Search `%APPDATA%\dev.quickbar.app\` and the log folder for a text you copied: it is nowhere. |

## QB-15 App icons

Delete `%LOCALAPPDATA%\dev.quickbar.app\icons\` before row 1 to test a first start.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start quickbar after installing it, press Alt+Space at once, and type letters while the icons load (for example `n`, `no`, `not`, then `chrome`). | Results follow every keystroke with no lag or stutter. App rows show the generic app glyph at first; within a few seconds the list refreshes by itself and the rows show icons. |
| 2 | Type the name of a classic app from the Start menu (for example `notepad`). | The row shows Notepad's own icon, 24 pixels, sharp, in place of the glyph. |
| 3 | Type the name of a Store app (for example `calculator`) a few seconds after startup. | The row shows the Calculator icon. |
| 4 | Find an app without a usable icon (for example a Start menu shortcut whose target was deleted, or an `.url` shortcut without an icon). | Its row shows the generic Windows icon (the shell draws one for most such shortcuts) or the quickbar app glyph (when the shell gives no image). For the glyph, the log has one "icon of ..." warning for it, however long quickbar runs, and nothing crashes. |
| 5 | Type `quit`, `restart`, `12*7+3`, `clip`, and a file name. | Commands, system commands, the calculator, clipboard items, and files keep their glyphs. |
| 6 | Quit quickbar from the tray, start it again, and type `notepad` at once. | The icon is there at once, with no glyph first. `%LOCALAPPDATA%\dev.quickbar.app\icons\` holds one `.png` file per app. |
| 7 | Run an app from the list, then show the bar with an empty query. | The recent app is listed with its icon. |
| 8 | Switch Windows to dark mode and show the bar with app results. | The icons are drawn as they are (no theming); the rows stay readable. |
| 9 | Quit quickbar, delete the folder `%LOCALAPPDATA%\dev.quickbar.app\icons\`, create an empty file named `icons` in its place, start quickbar, and type an app name. | Icons still show. The log has one "icons not saved: ..." warning naming that path, however many icons are read; after a restart the icons come after a few seconds instead of at once. Delete the file afterwards. |

## QB-19 Window switching

Open Excel (or any program with a document window), Chrome, and Notepad before row 1.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Press Alt+Space and type `excel`. | The Excel window is the first row (for example "Book1 - Excel", subtitle "Window · EXCEL.EXE", glyph T), the Excel app below it. |
| 2 | Press Enter. | The bar hides and the Excel window is in front, focused. |
| 3 | Minimize Excel, show the bar, type `excel`, press Enter. | Excel is restored to its earlier size and is in front. |
| 4 | Maximize Notepad, switch to another window, show the bar, type `notepad`, press Enter. | Notepad comes to the front still maximized. |
| 5 | Open Settings (a Store app), switch away, show the bar and type part of its title (`settings`). Do the same with Calculator. Then minimize Settings, wait 10 seconds, show the bar, type `settings` and press Enter. | The Settings window is listed with the subtitle "Window · SystemSettings.exe" (Calculator: "Window · CalculatorApp.exe" or the name of its exe), not ApplicationFrameHost.exe; Enter brings it to the front. Minimized, Settings is still listed by its title, though its subtitle may read "Window · ApplicationFrameHost.exe" (note which one you see); Enter restores it and brings it to the front. |
| 6 | Open a File Explorer window on `Documents`, switch away, show the bar, type `documents`. | The Explorer window "Documents" is listed (subtitle "Window · explorer.exe"); Enter brings it to the front. |
| 7 | Open a second virtual desktop (Win+Ctrl+D), open Notepad there, switch back to the first desktop, show the bar and type `notepad`. | Only the Notepad window of the current desktop is listed. |
| 8 | Open Notepad, then in a PowerShell window run `Start-Sleep 8; Stop-Process -Name notepad`. At once show the bar and type `notepad`; after the Notepad window has closed, press Enter. | The footer says "That window is closed. Search again." and the bar stays open. |
| 9 | Start PowerShell as administrator, switch away, show the bar, type `administrator`, press Enter. Then minimize the admin window and do the same again. | Each time, the admin window comes to the front (restored, the second time), or the footer says "Windows did not let quickbar switch to that window." and the bar stays. The bar never hides while the admin window stays minimized. quickbar does not crash either way. |
| 10 | With the bar open, type `quickbar`. | No row for quickbar's own window is listed (the quickbar commands still are). |
| 11 | Type `excel`, press Down to select the Excel app row and press Enter. Show the bar and type `excel` again. | The Excel app is now the first row and the window below it: what you pick for a query outranks the window. |
| 12 | Close every window, show the bar with an empty query. | No window is in the recent list, ever. Showing the bar and typing feel as instant as before this version. |

## QB-20 Window icons

Open Chrome, Excel, a File Explorer window and Calculator before row 1.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Press Alt+Space and type `chrome`. | The Chrome window row shows Chrome's icon, the same as the Google Chrome app row below it. Type `excel`, then `documents`: the Excel and Explorer windows show their programs' icons. |
| 2 | Type `calculator`. | The Calculator window row shows an icon or the T glyph, never a broken image. |
| 3 | Open Notepad after quickbar started, show the bar and type `notepad`. | The Notepad window row shows the T glyph at first and Notepad's icon after a moment (at most a few seconds), without typing again. |
| 4 | Quit quickbar from the tray, start it again, open the bar and type `chrome` at once. | The icon is there at once, with no glyph first. `%LOCALAPPDATA%\dev.quickbar.app\icons\` has a `.png` for each program that has a window. |
| 5 | Start PowerShell as administrator, switch away, show the bar and type `administrator`. | The window row shows its icon or the T glyph, and quickbar does not crash. |
| 6 | Show the bar with an empty query, and type fast. | Showing and typing feel as instant as before this version. |

## QB-22 Automatic updates

Needs the installed build (`quickbar-setup.exe`) unless a row says otherwise. Rows 1 to 3 need release `v0.3.0` published; row 5 needs a newer release, or an installed build whose version was lowered on purpose (for example 0.2.9 in `Cargo.toml`, `package.json`, and `src-tauri/tauri.conf.json`) while `v0.3.0` is the latest release.

| # | Step | Expected |
| --- | --- | --- |
| 1 | With 0.3.0 installed and `v0.3.0` the latest release, show the bar, type `update`, and press Enter on "Check for quickbar updates" (subtitle "quickbar 0.3.0"). | The footer says "quickbar 0.3.0 is up to date." and the bar stays open. |
| 2 | Right-click the tray icon. Choose "Check for updates". | The item sits above "Quit". A balloon with an information icon says "quickbar 0.3.0 is up to date." |
| 3 | Turn the network off (airplane mode), then run the command again. | The footer says "Could not check for updates: " and a reason, and the bar stays open. Turn the network back on. |
| 4 | Run `quickbar-portable.exe` of a version older than the latest release (or with a lowered version, as above) and run the command. | The footer says "quickbar <new> is available. This copy is portable: get the new one from the Releases page." Nothing downloads or installs; no `%LOCALAPPDATA%\dev.quickbar.app\update\` folder appears. |
| 5 | With the older installed build, start quickbar and keep the bar open for two minutes. Then hide it. | Within a minute of start the log has "update check: quickbar <new> is available. It installs when the bar closes." While the bar is open nothing installs. Within 30 seconds of hiding it, quickbar exits, the installer runs with no window, and quickbar starts again by itself. A balloon with an information icon says "quickbar was updated to <new>." SmartScreen does not ask. |
| 6 | After row 5, open the tray menu, type a recent query, and open `settings.json`. | Settings, learned picks (`usage.json`), and "Launch at login" (Task Manager, Startup apps) are as before. `%LOCALAPPDATA%\dev.quickbar.app\update\` is gone. The command now says "quickbar <new> is up to date." |
| 7 | Repeat row 5 but run the command instead of waiting a minute. | The footer says "quickbar <new> is available. It installs when the bar closes." Running it again before hiding the bar gives the same answer. The install follows when the bar hides. |
| 8 | Set `"autoUpdate": false`, quit and start quickbar, wait five minutes. | The log says "automatic false" and has no "update check" line. The command still checks and answers. Set it back to `true`. |
| 9 | Read the log after rows 1 to 8. | Update lines name versions, the GitHub addresses, and errors only: no file contents, clipboard text, or search text. |
| 10 | Run a development build (`npm run tauri dev`) and run the command. | The footer says "Updates are off in development builds." and the log has no "update check" line. |
| 11 | Hold Alt+Space in another program and start quickbar (QB-7 row 14). | The hotkey balloon still has the warning icon. |

## QB-21 Everything

Install Everything 1.4 from voidtools (free) with the "Everything Service" option and keep it running. Before row 1, create `D:\Proiecte\buget-2026.xlsx` (no D: drive: use `C:\Proiecte`, any folder outside Desktop, Documents, and Downloads) and `Documents\raport-qb21.docx`, and keep `useEverything` at its default (`true`).

| # | Step | Expected |
| --- | --- | --- |
| 1 | Press Alt+Space and type `buget-2026`. | Within about a second `buget-2026.xlsx` is listed with the subtitle `D:\Proiecte`, among the other results by how well it matches. |
| 2 | Press Enter. | The bar hides and the file opens in its app. |
| 3 | Show the bar, type `buget-2026`, press Shift+Enter. | File Explorer opens `D:\Proiecte` with the file selected. |
| 4 | Type `raport-qb21`. | `raport-qb21.docx` is listed once, with the subtitle `~\Documents`, not twice. |
| 5 | Type `notepad.exe`, then the name of a file inside a `node_modules` folder on another drive, if you have one. | No file row from `C:\Windows` or from a `node_modules` folder (the Notepad app may still be listed). |
| 6 | Quit Everything (tray icon, Exit). Show the bar and type `buget-2026`, then `raport-qb21`. | `buget-2026.xlsx` is not listed and no error is shown; `raport-qb21.docx` is still listed. The log has one line "Everything not available: " and a reason. |
| 7 | Start Everything again, wait 10 seconds, show the bar and type `buget 2026`. | Within about a second the file is listed again, without restarting quickbar. The log has "Everything available". |
| 8 | Set `"useEverything": false`, quit and start quickbar, type `buget-2026`. | The file is not listed, and the log has no Everything line since the start. Set it back to `true` and restart quickbar. |
| 9 | Open Everything's window and its search history (the arrow at the right of its search box, or Tools, Options, History). | quickbar's queries are not in the history. If they are, note it so the README can say so. |
| 10 | Start Everything as administrator without its service (Tools, Options, uncheck "Everything Service", then run it elevated), and type `buget-2026` in quickbar. | Only own-index files are listed, with no error; the log has "Everything not available: " once. Turn the service back on afterwards. |
| 11 | Read the log after rows 1 to 10. | The Everything lines are only "Everything available" and "Everything not available: <reason>": no query text and no path. Typing and showing the bar feel as instant as before. |
| 12 | Type `buget-2026`. Save a new file `D:\Proiecte\buget-2026-nou.xlsx`, wait 10 seconds, type `buget-2026` again. Delete that file, wait 10 seconds, type `buget-2026` again. | Within about a second of the second search the new file is listed, and within about a second of the third it is gone. |
| 13 | Type `desktop`, then `pagefile`, then `ssh`, then `id_rsa` (with a key in `~\.ssh`). | No `desktop.ini`, `pagefile.sys`, `.ssh` or `.ssh\id_rsa` row (Everything finds them; quickbar leaves hidden, system and dot-named items out, and everything inside a dot-named folder, as its own index does). |
