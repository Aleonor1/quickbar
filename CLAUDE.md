# CLAUDE.md

quickbar is an instant, Spotlight-style launcher for Windows: Alt+Space opens a search bar for apps, files, a calculator, web search, system commands, and clipboard history. Rust + Tauri 2, plain TypeScript UI.

## Architecture rules

1. **Logic lives in `crates/quickbar-core`.** Matching, ranking, providers, parsers, stores, and settings are platform-independent Rust with unit tests. The core never calls Windows APIs, spawns processes, or touches the real clipboard: it talks to the OS through small traits (for example a launcher, a clipboard, a clock) that the shell implements and tests fake.
2. **`src-tauri` is a thin shell.** It wires the core to Tauri commands, the window, the global hotkey, the tray, and the OS adapters. Code there is glue: no branching business logic. Windows-only code sits behind `#[cfg(windows)]` in `src-tauri/src/platform/`. Coverage is measured on the core and the UI, so anything worth testing belongs in the core.
3. **Instant by construction.** The process stays resident and the window is hidden, never destroyed. Showing it does no I/O and no indexing: every index is built in the background at startup and kept current by watchers. A keystroke searches in memory only; anything slower runs asynchronously and never blocks the list.
4. **The UI is dumb.** `ui/src` renders what the backend returns and sends keys and selections back through one IPC module (`ui/src/ipc.ts`). Tests mock that module; the Playwright suite mocks the Tauri IPC.
5. **Windows and Linux both build.** Linux runs every gate; Windows CI builds the installer and runs the tests. Never use a POSIX-only path or API in the core.
6. **Privacy.** Clipboard history stays in memory only and skips content password managers mark as excluded. Nothing leaves the machine except the web search the user asks for and the update check against GitHub Releases (the request carries only quickbar's version), which `autoUpdate: false` turns off.

## Gates

| Gate | Command |
| --- | --- |
| Lint | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` |
| Types | `npm run typecheck` |
| Unit | `cargo test --workspace && npm test` |
| Coverage | `scripts/coverage.sh` (writes `coverage/lcov.info`) |
| End-to-end | `npx playwright test` |
| Windows check | `cargo check --workspace --target x86_64-pc-windows-gnu` |

## Writing rules

- No em dashes and no emoji in generated text, UI copy, or docs.
- UI copy is English.
- The skills pack lives in `.claude/skills-pack`; its binding is `.claude/skills-pack/bindings/PROJECT.md`.
