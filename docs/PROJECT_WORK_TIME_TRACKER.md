# Overlay Forge project work-time tracker

**Status:** Proposed. This note does not authorize implementation or a release.

## Goal

Show how much time I actually spend working on Overlay Forge, even when the app itself is closed. Time spent running an unattended Codex task or COMC scan is not work time. Put the view in the existing administrator-only **Projects** module and start with one tracked project: Overlay Forge.

## First usable version

- **Auto-track when the project is known.** Count time when I am active in an editor workspace or Codex session verified to belong to an explicitly configured Overlay Forge checkout. Use a supported workspace signal or an opt-in integration. The name of the foreground app, a terminal process, Git commits, or Codex output alone are not enough. Verify which signals exist on each platform; if the project cannot be identified reliably, leave that session unclassified.
- **Pause after idle.** Start with a five-minute timeout. Once it expires, end the credited interval at the last observed activity, not five minutes later. Resume only with new activity in a qualifying context. End on lock, sleep, or a switch away from the project. Short gaps between edits can count as reading or thinking time; allow corrections for longer periods.
- **Add a manual override.** One click on **Count this as Overlay Forge work** for testing a build, sketching the UI, or discussing a design. Show when it is active and make it easy to stop. Apply the same idle rule while the override is running; let me add time afterward for offline work or reading the tracker missed.
- **Show Today, This Week, and Session History.** Separate automatic and manual entries. Allow adding, editing, or deleting an interval, and show whether tracking is active, paused, or unavailable. Use the display time zone for day/week boundaries.
- **Keep data local.** Reuse the Projects entry and the existing host persistence patterns. Store only project ID, start/end timestamps, a local device identifier, and source (automatic or manual). No keystrokes, titles, chat text, screenshots, browser history, or individual input events in the database. Opt in, allow disabling and clearing history, and keep this out of family/browser views. Never commit session records to Git.

## Windows and Ubuntu

Validate the first version on one desktop before adding the second. The Projects view can stay in Overlay Forge, but capture while its process is fully quit needs an opt-in user-session helper or integration that runs independently. If that component is not running, show the coverage gap; do not backfill guesses from commits or background jobs. Start with a manual timer and one verified workspace integration rather than assuming every Codex client exposes reliable project activity.

Once data from both machines can reach the same view, use stable project/session IDs and store intervals in UTC. Sum the union of intervals for the same project, not the per-device totals. For example, Windows 1:00–1:30 and Ubuntu 1:15–1:45 count as **45 minutes**, not 60. For a Windows client controlling an Ubuntu session, require a positive project signal and human activity; a remote build or scan is not sufficient. Local import is enough to verify overlap handling before deciding whether to add any live sync. Do not expose a new network service for the first version.

## Acceptance checks

1. Working in an associated checkout counts; editing an unrelated repo does not.
2. Leaving Codex or COMC busy while away does not add time after the last human activity. Returning to the right workspace starts a new interval.
3. Lock, suspend, or collector shutdown does not bridge an unobserved gap.
4. A manual testing session can be logged and corrected; overlap with automatic time is counted once.
5. Sessions survive restart, fall under the correct local day/week, and show any collection gaps honestly.
6. Imported overlapping Windows and Ubuntu intervals count once. Re-import does not duplicate sessions.

## Decisions before implementation

Confirm the first platform and available workspace signals, whether background capture is wanted when the desktop process is fully quit, and how to move intervals between machines. Keep implementation separate from this proposal.
