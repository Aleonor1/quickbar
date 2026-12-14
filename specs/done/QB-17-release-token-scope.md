---
id: QB-17
title: The release job hands its write token only to the publish step
status: Done
effort: SMALL
epic: EPIC-1
depends_on: [QB-16]
shared_files: [.github/workflows/release.yml, CHANGELOG.md]
track: fast
models: {implementer: standard, qa: none, ui: none, review: standard}
---

# QB-17 The release job hands its write token only to the publish step

Design: `docs/design/EPIC-1-quickbar-v1.md` (Delivery, Decision 17). Source: the epic re-review at 4332544 (finding M2 in `.run-notes/EPIC-1/review-04cf377.md`).

## Problem

In `.github/workflows/release.yml` the release job sets `GH_TOKEN` (a token with `contents: write`) in the job-level `env`, and `actions/checkout` keeps the token in `.git/config`. Every step of the job can therefore read a write token, including the install scripts that `npm ci` runs and the cargo build scripts of every dependency. Only the publish step needs it.

## Acceptance criteria

1. `GH_TOKEN` is set only in the `env` of the step that runs `gh release` (view, upload, create); no other step and no job-level `env` carries it.
2. `actions/checkout` runs with `persist-credentials: false`.
3. The job's `permissions` stay `contents: write` (the publish step needs it); the workflow-level permissions do not widen.
4. Nothing else changes: same triggers (`push` tags `v*`, `release: published`), same concurrency, same tag check, clippy, tests, build, asset names and `--clobber` / `--verify-tag` behavior. `ci.yml` is unchanged.
5. actionlint is clean on both workflows; the change is shown in the pull request with the before and after `env` placement.
6. One CHANGELOG.md line under Unreleased.

## Out of scope

Pinning actions to commit SHAs, signing, any change to the build or test steps.

## Delivery log

* 2026-12-14 impl-QB-17: pull request #19 opened against epic/EPIC-1-quickbar-v1 (head 6b9100b). Status moved to In Review (To Do through In Progress in one step; standing approval from Aleonor1 covers the routine write).
* 2026-12-14 review-QB-17: PASS on c9c2c9e (fast track; actionlint clean on both workflows; gh calls need no git credentials; no other step needs the token).
* 2026-12-14 coordinator: merged into epic/EPIC-1-quickbar-v1 as 932a3ac (PR #19, review PASS on c9c2c9e). Done. The first real run is the v0.2.0 release.
