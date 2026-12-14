---
id: QB-16
title: A tagged version publishes the installer on the Releases page
status: Done
effort: SMALL
epic: EPIC-1
depends_on: [QB-1]
shared_files: [.github/workflows/ci.yml, README.md, CHANGELOG.md]
track: fast
models: {implementer: standard, qa: none, ui: none, review: standard}
---

# QB-16 A tagged version publishes the installer on the Releases page

Design: `docs/design/EPIC-1-quickbar-v1.md` (Delivery, Decision 17). Requested by the human: installing from a CI artifact needs a GitHub login and a zip; a release gives one direct download link.

## Summary

Pushing a tag `v*` (for example `v0.1.0`) builds quickbar on Windows and publishes a GitHub Release with the installer and the portable exe attached, under stable file names, so `https://github.com/Aleonor1/quickbar/releases/latest/download/quickbar-setup.exe` always downloads the newest installer without a login.

## User Story

As a user, I open the Releases page (or one link), download `quickbar-setup.exe`, and run it.

## Scope

**In:**
- In `.github/workflows/ci.yml` (or a separate `release.yml`, implementer's choice, stated in the pull request): a job that runs only on `push` of tags matching `v*`, on `windows-latest`, after the same gates as the Windows build job (clippy, tests), runs `npx tauri build`, and publishes a release named after the tag with `gh release create` (the runner's `gh` and `GITHUB_TOKEN`, `permissions: contents: write` on that job only; no third-party release action). Assets: the NSIS installer copied as `quickbar-setup.exe`, the portable exe as `quickbar-portable.exe`. The release notes say the build is unsigned and how to pass SmartScreen (More info, Run anyway), and link the CHANGELOG.
- The job fails without publishing when the tag does not match the version in `src-tauri/tauri.conf.json` (tag `v0.1.0` for version `0.1.0`), so a release never carries a wrong version.
- Pushes to branches and pull requests behave exactly as before (no release, same jobs).
- README: an "Install" section first: the latest-download link, the SmartScreen step, that the installer needs no admin rights, and how to uninstall (Windows Settings, Apps).

**Out:** code signing, auto-update, winget or Microsoft Store packages, release notes generated from commits.

## Acceptance Criteria

1. `actionlint` (or an equivalent YAML and workflow check, named in the pull request) passes on the changed workflow.
2. Reading the workflow shows: the release job runs only for `v*` tags; `contents: write` is granted to that job only; branch pushes and pull requests run the same jobs as before (the diff of their triggers and steps is empty).
3. The tag and version check is a small script with a test, or a step whose failing case was shown (log in the pull request): `v0.1.1` against version `0.1.0` fails before publishing.
4. README Install section present and correct (links resolve to the repository's Releases page).
5. Gates green; CHANGELOG line added.

## Hand-over

The coordinator pushes tag `v0.1.0` on the epic head after the epic is verified, and checks the Releases page and the latest-download link.

## Delivery log

- impl-QB-16: pull request #16 opened against epic/EPIC-1-quickbar-v1 (head 195a0bf), status To Do to In Review. Routine write under the standing approval from Aleonor1 for QB-16.
- 2026-12-14 review-QB-16: PASS on aa750cc (fast track, acceptance criteria confirmed; actionlint clean; tag test red with the comparison disabled; ci.yml unchanged). Minor: a pre-release tag such as v0.1.0-rc1 cannot pass the tag check (Later).
- 2026-12-14 coordinator: merged into epic/EPIC-1-quickbar-v1 as add7e5a (PR #16, review PASS on aa750cc; no covered source changed). Done. The first real run is the v0.1.0 tag.
- 2026-12-14 coordinator: this session's proxy refuses tag pushes and API ref writes, so the human starts each release. Round 2 (PR #17, story/QB-16b-release-from-ui) adds the `release: published` trigger, upload to an existing release, and per-tag concurrency; review PASS on 33ec115 (Minor: one redundant build when a web UI release also fires the tag push). Merged as 1b55756.
