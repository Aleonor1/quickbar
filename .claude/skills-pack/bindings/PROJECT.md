# Project binding

The single per-project configuration file for the Claude skills pack. Every skill reads a fact from here; nothing is hardcoded in a skill body. Fill each field. Write `(None)` where the project has nothing, and keep the heading — skills look sections up by heading.

Two families of skills read this file:

- **orchestrate-delivery** (the delivery coordinator and its role skills, including ui-test) — reads everything below except `## Skills pack`.
- **create-spec** and **project-overview** — read `## Identity`, `## Gates`, `## Documentation`, and `## Skills pack`.
- **release**, **security-audit**, **retro** — read Identity, Gates, UI testing, Sessions, and their own section under `## Skills pack`.
- **fix** — reads what orchestrate-delivery reads, plus `## Skills pack → Spec authoring` and `→ Bug fixing`.
- **rnd** and **build** — read everything, including `## Coverage`, `## UI testing`, `## Epic delivery`, `## Models`, and `## Skills pack → Research and design`.
- Every coordinator (orchestrate-delivery, ship, build, fix) reads `## Models` when it starts a session and `## Epic delivery → Budget: tokens` for the run's token budget.

Replace every `<placeholder>`.


## Identity

| | |
| --- | --- |
| Repository | `Aleonor1/quickbar` (main checkout `/home/user/quickbar`) |
| Base branch | `main` |
| Human | `Aleonor1` (the person in this Claude conversation) |
| Ticket key pattern | `QB-<N>` |
| Kit root | `.claude/skills-pack` (committed, so every worktree has it) |

## Tracker

The tracker is spec files on disk.

| Operation | How |
| --- | --- |
| Read a ticket (acceptance criteria, status, assignee, parent, links) | read the spec file at `specs/todo/QB-<N>-*.md` (or `specs/done/` once Done) |
| Read available transitions | lifecycle is fixed: Ready → In Progress → In Review → Done |
| Assign | a `status:` value in the spec frontmatter; the assignee is the session name in the Delivery log |
| Transition one step | edit the `status:` frontmatter value; Done also moves the file to `specs/done/` |
| Comment | append under a `## Delivery log` heading at the end of the spec |
| Create a follow-up ticket | write a new spec file in `specs/todo/` with the next free id |
| Status names | In Progress: `In Progress` · In Review: `In Review` · Done: `Done` |
| Acceptance-criteria field | the `## Acceptance Criteria` section of the spec |

## Repository

Host is `local` until the GitHub repository is reachable from this environment. There is **no git remote**: branches are local refs in `/home/user/quickbar`, shared by every worktree (they share the git common dir). Where a skill says `git fetch origin` skip it, and where it says `origin/<branch>` use the local `<branch>`. Never push.

| Operation | How |
| --- | --- |
| Host | `local` |
| Read a pull request (head, reviews, threads, checks) | `python3 .claude/skills-pack/orchestrate-delivery/scripts/local_pr.py view <N> --json` (diff: `local_pr.py diff <N>`) |
| Open a pull request | `python3 .claude/skills-pack/orchestrate-delivery/scripts/local_pr.py open --base <base> --head <branch> --title "<title>" --body-file <file> --require <qa,review[,ui]>` |
| Post a comment review | `local_pr.py review <N> --verdict PASS\|REVISE\|BLOCK --role <qa\|ui\|review> --body-file <file>`; inline findings: `local_pr.py comment <N> --body-file <file> --path <path> --line <line> --author <session>` |
| Reply to and resolve a review thread | `local_pr.py reply <N> --thread <id> --body-file <file> --author <session>` then `local_pr.py resolve <N> --thread <id>` |
| Dismiss this session's own earlier change-request | a newer `local_pr.py review` from the same role replaces it |
| Commit subject | ticket key, then why in the imperative, one line, e.g. `QB-3 Rank recently used apps first` |
| Pull-request title | ticket key and spec title, e.g. `QB-3 Apps provider` |
| Pull-request body, required sections | Summary. Acceptance criteria addressed. Gate results (command + observed). Documentation rows satisfied or N/A. Hand-over, or (None). |
| Release note | `CHANGELOG.md` under `## [Unreleased]` |
| Protected paths | `.claude/skills-pack/**` (the installed kit; changed only by re-installing the pack) |
| Areas this human does not own | (None) |
| Automated review comments | (None) |
| Attribution line | `Generated with Claude Code` |

## Colliding ids

(None)

## Sessions

| Capability | This environment |
| --- | --- |
| Profile | `claude-code-agents` |
| Start a session | Agent tool: `subagent_type: general-purpose`, `run_in_background: true`, `description: <role>-<key>`, `model: <tier>`, NO `isolation` (the runtime's worktree isolation targets a different repository). Each session creates its own worktree of `/home/user/quickbar` under `/home/user/quickbar/.claude/skills-pack/.run-notes/wt/<role>-<key>` with `git -C /home/user/quickbar worktree add ...` and works only there |
| Message a session | SendMessage `to: <agent id>` with the handoff block |
| Read a transcript | the agent's last message arrives in the completion notification |
| Find a session that discussed a PR | the run ledger |
| Peer messaging | hub and spoke (handoff blocks relayed by the coordinator) |
| Start refusal | None |
| Wait | Sessions message the coordinator when they finish. Do not poll. |

| | |
| --- | --- |
| Notes folder | `.claude/skills-pack/.run-notes` |
| Worktree base | Pass the base branch; every brief branches from the local base branch ref. |
| Worktree bootstrap | `ln -sfn /home/user/quickbar/node_modules node_modules && export CARGO_TARGET_DIR=/home/user/.cache/qb-target/<role>-<key> && export RUSTC_WRAPPER=$(command -v sccache \|\| true)` (npm ci only when package-lock.json differs from the base) |

## Models

| | |
| --- | --- |
| Large | `opus` |
| Standard | `sonnet` |
| Small | `haiku` |
| Implementer | `standard` (large under the rule's move-up conditions) |
| QA | `standard` |
| UI test | `small` (standard for long journeys) |
| Code review | `standard` (large under the rule's move-up conditions) |
| Epic review | `large` |
| Epic UI test | `standard` |
| Fixed | (None) |

## Shared environment

One machine (4 cores, 15 GB RAM) shared by every session.

| | |
| --- | --- |
| Lock | `.claude/skills-pack/orchestrate-delivery/scripts/heavy-run-lock.sh` with `HEAVY_RUN_LOCK_DIR=/home/user/.cache/qb-lock` |
| Heavy commands | the end-to-end suite (it binds port 1420), `scripts/coverage.sh`, `cargo test --workspace` |
| While the lock is held by someone else | A session may run only the test files its change touches, and rely on CI for the full suite, saying so in the PR body. E2e is never skipped this way. |
| Do not | restart the machine; kill by name. Kill only pids in your own worktree. |
| Contention | port 1420 in use, "Blocking waiting for file lock", timeouts: re-run under the lock |

## Conflict check

```bash
git -C /home/user/quickbar merge-tree --write-tree --name-only <base> <branch>
```

Any line after the first names a conflicting file. Also compare Colliding ids.

## Gates

| Gate | Command |
| --- | --- |
| Install | `npm ci` (Rust dependencies build on first cargo run) |
| Lint | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --target x86_64-pc-windows-gnu -- -D warnings` |
| Types | `npm run typecheck` |
| Unit | `cargo test --workspace && npm test` |
| Integration | (None) |
| End-to-end | `npx playwright test` |
| Bring the stack up | (None): the end-to-end suite starts and stops the Vite server itself |
| Gate timeout | `unit 15m, integration 20m, end-to-end 30m, idle 10m` (applied by scripts/run_gate.py: `--timeout`, `--idle`) |
| How gates run | `python3 .claude/skills-pack/orchestrate-delivery/scripts/run_gate.py --timeout <s> --tail <Output tail> -- <command>`; heavy ones through `heavy-run-lock.sh run <owner> -- <command>`, which wraps it |
| Output tail | `40` |

## Coverage

| | |
| --- | --- |
| Coverage command | `scripts/coverage.sh` |
| Report path | `coverage/lcov.info` |
| Source globs | `crates/**/*.rs`, `ui/src/**/*.ts` |
| Exclude globs | `**/*.test.ts`, `ui/src/main.ts` (the 4-line entry point). `src-tauri/**` is not source for coverage: it is the thin OS shell (CLAUDE.md rule 2), compiled and tested on Windows CI, and reviewers reject logic placed there |
| Diff minimum | `95` |
| Global target | `95` |
| Baseline file | `.coverage-baseline.json` |
| Full test command for the flake check | `cargo test --workspace && npm test` |
| Runs | `2` |
| Gate command | `python3 .claude/skills-pack/orchestrate-delivery/scripts/coverage_gate.py --report coverage/lcov.info --base <base or epic branch> --baseline .coverage-baseline.json --diff-min 95 --target 95 --include 'crates/**/*.rs' --include 'ui/src/**/*.ts' --exclude '**/*.test.ts' --exclude 'ui/src/main.ts'` |
| CI job | `.github/workflows/ci.yml` → Gates (Linux) → Coverage gate (runs once the GitHub repository exists) |

## UI testing

| | |
| --- | --- |
| Run for | tickets with a UI section |
| App URL | `http://localhost:1420` (plain browser: the UI falls back to its built-in demo backend when Tauri is absent) |
| Bring the stack up | `npx vite --port 1420 --strictPort` in the background, under the lock; stop it when done |
| Browser mode | headless |
| Login URL | (None) |
| Seed | (None): the demo backend has fixed sample data |
| Test accounts by role | (None) |
| Playwright install | (None): Chromium for Playwright 1.63 is pre-installed |
| Browsers | `chromium` |
| Viewports | `720x480` (the launcher window) |
| Language | `en` |
| Accessibility | `axe: serious and critical are findings` |
| End-to-end folder | `e2e/` |
| Evidence folder | `.claude/skills-pack/.run-notes/evidence` |
| UI map | `e2e/UI-MAP.md` |
| Walk command | `node .claude/skills-pack/orchestrate-delivery/scripts/ui-walk.mjs --url http://localhost:1420 --out .claude/skills-pack/.run-notes/evidence/walk --viewports 720x480` |

## Epic delivery

| | |
| --- | --- |
| Epic branch prefix | `epic/` |
| Merge a story into the epic branch | `python3 .claude/skills-pack/orchestrate-delivery/scripts/local_pr.py merge <N> --message "<KEY> merge into epic"` |
| Story state after merging into the epic | `Done` |
| Max review rounds per story | `5` |
| Budget: sessions | `0` (no limit: "Full buget nelimitat", Aleonor1) |
| Budget: hours | `0` (no limit) |
| Budget: fix stories | `4` |
| Budget: tokens | `0` (no limit: "Full buget nelimitat", Aleonor1) |
| Tokens per session estimate | `120000` |
| Max parallel stories | `3` |
| Early start | `on dependency PR open` |
| Fast track | `LOW, SMALL` |
| Ledger | `.claude/skills-pack/.run-notes/<EPIC-KEY>/ledger.json`, written through `scripts/ledger.py` |
| Epic ticket | the design document is the epic |

## Obligations

Default: secrets not logged, failure behaviour stated, config from the settings file (no env vars), nothing sent off the machine except a web search the user asked for and the update check against GitHub Releases (EPIC-2 Decision 18 and 24; `autoUpdate: false` stops it), clipboard contents never written to disk or logs.

## Documentation

| Surface | Where | Required when |
| --- | --- | --- |
| README | `README.md` | a user-visible feature, shortcut, or install step changes |
| Architecture rules | `CLAUDE.md` | a rule or a gate changes |
| Changelog | `CHANGELOG.md` | always (one line under Unreleased) |
| Orientation map | `ARCHITECTURE.md` | refreshed at epic end by project-overview |

## Document review

(None)

## Definition of Ready

A ticket is ready when all hold. `create-spec` enforces these before writing; `lookup-ticket` reports which fail.

1. The problem is stated as behaviour, not as a file to edit.
2. Acceptance criteria are present and each can be shown true or false.
3. The scope names what is in and what is out.
4. Dependencies and linked designs are named, or there are none.
5. An open decision that would change the design is named, or there is none.

## Severity

Use `rules/severity-and-gates.md` as written. Local synonyms if a host tool needs them: Blocking → `Blocking`, Major → `Major`, Minor → `Minor`. A Note is never an inline comment.

## Reserved decisions

The human keeps these even under a standing approval: merging into the base branch (a story merging into its epic branch is allowed when the `build` run's standing approval names it), a deploy, lowering the coverage baseline, repo/org settings, secrets, credentials, apps, an architectural change, a change that moves an acceptance criterion, an irreversible delete, and anything they add when approving. Standing approval is whatever the human says in that conversation; not filled here in advance.

---

## Skills pack

Facts the `create-spec` and `project-overview` skills read. (orchestrate-delivery does not read this section.)

### Spec authoring (create-spec)

| | |
| --- | --- |
| Spec folder (new specs) | `specs/todo/` |
| Done folder | `specs/done/` |
| Spec filename pattern | `QB-<N>-<kebab-slug>.md` |
| Next-id rule | highest `QB-<N>` across both folders + 1 |
| Frontmatter fields | `id, title, status, effort, epic, depends_on, shared_files, track, models` |
| Effort values | `LOW \| SMALL \| MEDIUM \| HIGH \| LARGE` |
| Always-present sections | Summary, User Story, Scope, Acceptance Criteria |
| Optional layer sections | Technical Notes, UI Notes, Dependencies, Hand-over |
| Migration pattern | (None) |
| Startup env validation | (None) |
| Architecture rules doc | `CLAUDE.md` |

### Research and design (rnd, build)

| | |
| --- | --- |
| Design folder | `docs/design/` |
| Epic key pattern | `EPIC-<N>`; next id = highest across the design folder + 1 |
| Research sources | official docs (tauri.app, docs.rs, learn.microsoft.com) first; the PowerToys Command Palette source as prior art |
| Autonomy limits | (None) |
| Cost ceiling | `0 EUR` (every paid service asks) |

### Bug fixing (fix)

| | |
| --- | --- |
| Error sources | (None): reports come from the human |
| Severity scale | `P0 data loss, security, money, outage · P1 core journey broken, no workaround · P2 broken with workaround or few users · P3 cosmetic` |
| Postmortem folder | (None) |

### Release (release)

| | |
| --- | --- |
| Versioning | semver |
| Version files | `Cargo.toml` (workspace.package.version), `package.json`, `src-tauri/tauri.conf.json` |
| Tag format | `v<version>` |
| Tagging | the human tags |
| Changelog | `CHANGELOG.md` |
| Migration command | (None) |
| Migration check | (None) |
| Staging deploy | (None) |
| Staging URL | (None) |
| Staging test accounts | (None) |
| Production deploy | the human downloads the Windows build from CI and installs it; reserved |
| Production URL | (None) |
| Health check | (None) |
| Rollback | install the previous build |
| End-to-end safe against staging | no |

### Security (security-audit)

| | |
| --- | --- |
| Scanners | `cargo audit` and `npm audit` (install in a scratch folder) |
| Data classification | clipboard history and file names are personal data, kept in memory (clipboard) or in a local index (file names), never sent anywhere |
| Compliance notes | (None) |
| Audit cadence | before each release |

### Retro (retro)

| | |
| --- | --- |
| Retro folder | `docs/retros/` |
| Metrics to track | `default` |

### Project overview (project-overview)

| | |
| --- | --- |
| Output document | `ARCHITECTURE.md` |
| Related docs to link (not duplicate) | `README.md`, `CLAUDE.md`, `docs/design/` |
| Server entry point | `src-tauri/src/lib.rs` (the Tauri shell: commands, window, hotkey) |
| Client entry point | `ui/src/main.ts` |
| Schema file | (None) |
| Layer folders to enumerate | `crates/quickbar-core/src`, `src-tauri/src`, `src-tauri/src/platform`, `ui/src` |
| Adapters/integrations folder | `src-tauri/src/platform` |
| Re-run triggers | a new provider, a new OS adapter, a new Tauri command, a new settings key |
