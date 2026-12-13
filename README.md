# quickbar

An instant, Spotlight-style launcher for Windows. Press **Alt+Space**, type, press **Enter**.

- Apps from the Start menu and the Microsoft Store
- Files in your Desktop, Documents, and Downloads folders, kept current as they change
- Calculator, web search, system commands (lock, sleep, restart, empty the Recycle Bin)
- Clipboard history, in memory only
- Fuzzy matching that ignores diacritics ("scoala" finds "Școala") and learns what you use most

## Use

| Key | Does |
| --- | --- |
| Alt+Space | Show or hide the bar (change it with `hotkey` in `settings.json`) |
| Up, Down | Move the selection |
| Enter | Run the selected result |
| Shift+Enter or Ctrl+Enter | Run its alternate action, such as showing a file in File Explorer |
| Esc | Clear the text, then hide the bar |

Type `settings` to open or reload `settings.json`, and `quit` to exit quickbar.

## Install

Download the latest `quickbar-windows` artifact from the CI run on `main`, then run the `*-setup.exe` installer (or the portable `quickbar.exe`). The build is not code-signed yet, so Windows SmartScreen asks for confirmation the first time: choose "More info", then "Run anyway".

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
