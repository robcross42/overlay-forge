# Versioning

Use Semantic Versioning with early prereleases such as 0.1.0-alpha.1. `package.json` is authoritative. Keep package-lock root/package metadata, Cargo.toml, the application's Cargo.lock entry and tauri.conf.json synchronized. The UI reads package.json through Vite's build-time version constant. `npm run check:version` detects mirror drift.

Development changes go under Unreleased. A release issue and release/X.Y.Z[-prerelease] PR finalize the version, changelog, validation and docs/releases/v<version>.md. Release tags must exactly match version metadata and be immutable annotated tags on the reviewed merge commit. Ordinary implementation merges do not need tags.

Patch versions fix compatible behavior; minor versions add compatible features; major versions signal breaking contracts. Before 1.0, clearly document migration/behavior changes. Never reuse or move a published tag. Only an explicit owner request authorizes an executable/installer release build. The release workflow is manual-only: dispatch release.yml from reviewed main with an existing immutable tag. Tag pushes and ordinary PR/CI validation do not build application executables. The explicitly requested workflow builds the executable and creates a draft prerelease from committed notes; inspect it before publishing.
