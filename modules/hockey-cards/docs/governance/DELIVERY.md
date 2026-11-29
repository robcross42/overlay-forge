# Delivery and release governance

Adapted from robcross42/zomboid-companion on 2026-09-07. Keep this repository private and independently scoped.

1. Create an issue with objective, scope, acceptance, risks, dependencies and validation. Use epic/child relationships for larger outcomes and check for duplicates before deferring work.
2. Branch from main using feat/<issue>-description, fix/, docs/, chore/ or release/<version>. The minimal README/gitignore bootstrap is the only material direct-main exception.
3. Use focused imperative Conventional Commits, locked dependencies, docs and CHANGELOG updates. Never stage runtime data or secrets.
4. Open a PR closing the issue. Record validation, data/security impact, migration, rollback and limitations. Record solo-maintainer self-review explicitly; do not claim independent review.
5. Ordinary validation uses frontend checks, dependency audit, Rust format/check/tests/Clippy and whitespace checks. Do not build application executables/installers for PRs or ordinary CI. Windows test harness compilation is permitted; DPAPI tests remain on Windows. Require passing Windows validate CI and relevant local checks before merge. Do not bypass safeguards. Branch protection status must be verified and documented; when plan restrictions prevent protection, enforce this procedure manually.
6. Squash merge and delete merged branches. Keep main clean and linked to origin/main. Close epics only after their accepted children are done.

Canonical labels live in `.github/labels.yml`. Synchronize only this repository's names, descriptions and colors. Deferred work must have clear acceptance criteria and remain outside the current release.

## Release

Create a release issue and release/<exact-version> PR; finalize authoritative metadata/mirrors, changelog, release notes and validation. Build the native executable only when the owner explicitly requests a release build. Creating a PR, merging or pushing a tag is not release-build authorization. Merge only after checks and self-review. Annotate the reviewed merge commit using `git tag -a v<version> <merge-sha> -m "Release <version>"`, then push that exact tag. Only after that explicit request, manually dispatch release.yml from reviewed main with the immutable tag as input. Tag pushes do not trigger builds. This release workflow verifies annotated tag ancestry/version and creates a draft from committed notes with the executable. Inspect notes/artifact and publish as a prerelease for alpha versions. Never call unsigned artifacts signed.

Verified 2026-09-07: GitHub returned HTTP 403 for private-repository branch protection, requiring GitHub Pro or public visibility. This repository remains private. Branch protection is not enabled; passing checks and review are enforced procedurally. Squash-only merges and automatic merged-branch deletion are configured.

## Retrying release automation

The checkout action can rewrite its runner-local annotated tag to a peeled commit. Release validation therefore refreshes the exact canonical tag from origin, verifies its annotation, verifies HEAD matches its peeled commit, and checks main ancestry. This fetch changes only the ephemeral local checkout, never the remote tag.

After an automation fix is reviewed and merged and the owner explicitly requests the release rebuild, use `gh workflow run release.yml --ref main -f tag=v<existing-version>` to rebuild an existing immutable tag. The workflow definition comes from reviewed main; source, version, notes and executable come from the selected tag. Tag-mode version checks are explicitly enabled for manual runs. Do not move or recreate a tag to recover a failed workflow. Inspect the resulting draft before publication. A release whose draft already exists requires deliberate draft handling; the workflow does not overwrite published assets.
