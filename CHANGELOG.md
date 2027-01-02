# Changelog

All notable changes to Overlay Forge are documented in this file.

Changelog entries keep local date and time stamps so a day's work can be reviewed quickly.

## Changelog Policy

Overlay Forge uses traceability-first `MAJOR.MINOR.PATCH` project versions. Keep `## Unreleased` only for uncommitted work; every completed change commit receives a unique version, matching changelog section, synchronized metadata, and annotated Git tag.

Version rules:

- `MAJOR`: a new broad product generation or fundamental cross-product change.
- `MINOR`: a substantial cohesive capability, expansion, or major rework.
- `PATCH`: the default for one independently completed change, including fixes, refinements, documentation, validation, internal work, and modest additions.

Before committing, split unrelated releasable work or automatically promote cohesive work that exceeds the planned version level. See `docs/VERSIONING.md` for the circuit breaker and traceability workflow.

Use local Toronto time for timestamped entries unless otherwise requested.

## Unreleased

## 1.24.0 - 2027-01-02

### 2027-01-02

#### Added

- 00:38:58 EST - Add Endeavours to the browser with private workspaces, selective family sharing, a calendar, quick tasks, progress history, contacts, discussions and a single activity-aware reminder panel (#164).

## 1.23.1 - 2027-01-01

### 2027-01-01

#### Changed

- 04:20:09 EST - Refresh watchlist asks and show visible competing Buy Now price levels alongside exact-condition sales. Recheck eligibility when the ask changes (#162).

## 1.23.0 - 2027-01-01

### 2027-01-01

#### Added

- 03:48:21 EST - Add owner-managed Hockey Cards player tiers, scheduled read-only watchlist and discovery scans, local sale comparisons and bounded scanner recovery with copyable diagnostics (#160).

## 1.22.2 - 2027-01-01

### 2027-01-01

#### Fixed

- 03:39:58 EST - Give timed-out COMC discoveries one bounded follow-up on a later broad scan and retain fixed-price copies alongside auctions in saved results (#157).

## 1.22.1 - 2026-12-28

### 2026-12-28

#### Fixed

- 22:52:26 EST - Enforce approved family permissions in the browser preview, show Account for approved users, and document direct HTTPS hosting (#39).

## 1.22.0 - 2026-12-28

### 2026-12-28

#### Added

- 18:37:23 EST - Add owner-only Physical Inventory with local screenshot recognition, confirmed catalogue matches, and button-triggered COMC pricing for physical copies (#59).

## 1.21.13 - 2026-12-25

### 2026-12-25

#### Fixed

- 03:48:23 EST - Retry aborted COMC sales fetches and record unavailable catalogue cards when retries are exhausted (#122).

## 1.21.12 - 2026-12-25

### 2026-12-25

#### Fixed

- 03:40:52 EST - Include matching saved cards in targeted COMC results when a scan skips sales checks or finds only part of the existing catalogue (#120).

## 1.21.11 - 2026-12-25

### 2026-12-25

#### Added

- 03:30:36 EST - Add a Run scan button to each saved COMC search so it can run independently (#120).

## 1.21.10 - 2026-12-25

### 2026-12-25

#### Documentation

- 03:25:31 EST - Document the completed Windows-triggered Young Guns scan, the COMC response-header delay, and the steps taken to reduce scan overhead (#122).

## 1.21.9 - 2026-12-25

### 2026-12-25

#### Documentation

- 02:41:20 EST - Update the Young Guns baseline to the completed 50 ms run and document response-header wait as the largest measured delay (#122).

## 1.21.8 - 2026-12-25

### 2026-12-25

#### Changed

- 01:51:52 EST - Default background COMC sales checks to a 50 ms base wait and record the completed Young Guns run as the pacing baseline (#122).

## 1.21.7 - 2026-12-25

### 2026-12-25

#### Fixed

- 00:46:58 EST - Route a confirmed Cloudflare 403 on a COMC sales fetch into the existing browser verification flow. Honor provider waits before any retry (#122).

## 1.21.6 - 2026-12-25

### 2026-12-25

#### Changed

- 00:42:42 EST - Default background COMC sales checks to signed-in HTML fetch after establishing the COMC origin, and lower the post-step delay to 100 ms (#122).

## 1.21.5 - 2026-12-25

### 2026-12-25

#### Added

- 00:36:25 EST - Add a local development probe to compare COMC Recent Sales navigation with a signed-in HTML fetch using the same parser. Handle all HTTP 4xx and 5xx responses with status-specific pause, retry, cooldown or resource logging (#122).

## 1.21.4 - 2026-12-25

### 2026-12-25

#### Changed

- 00:27:28 EST - Halve built-in COMC sync waits again for the Young Guns pacing trial while honoring provider Retry-After minimums (#122).

## 1.21.2 - 2026-12-24

### 2026-12-24

#### Changed

- 23:51:33 EST - Collapse the individual COMC search stats and links under Per-search progress on the Scan screen (#153).

## 1.21.1 - 2026-12-24

### 2026-12-24

#### Changed

- 23:47:35 EST - Halve COMC sync pacing, retry and rate-limit delays, and Scan status polling intervals. Keep server-provided Retry-After minimums (#122).

## 1.20.6 - 2026-12-23

### 2026-12-23

#### Changed

- 22:39:32 EST - Limit background COMC syncs to the newest Recent Sales page per card, including resumed queues. Preserve older saved observations and use card-level history tools for deeper reads (#152).

#### Validation

- Ubuntu native debug build passed with the existing unused-field warning. Reviewed the background page limit, manual history entry points, and partial-coverage behavior. Independently checked all 14 version fields and Git diff. Deployed with the Young Guns queue paused and verified that its 36 completed and 2,414 pending checks were preserved. No new provider scan or automated test suite ran.

## 1.20.5 - 2026-12-22

### 2026-12-22

#### Fixed

- 03:38:13 EST - Retry ambiguous empty COMC scoped search pages up to three times at least 30 seconds apart. Pause at the affected page if results remain empty, retaining prior completed search observations and the durable pending page (#151).

#### Validation

- Reviewed the prior 17 HTTP 200 zero-row page captures, including seven first pages, and confirmed the current 18-search run found listings in every search. Reviewed the scoped-reader guard, existing durable retry loop, and branch storage sequence. Ubuntu native debug build passed with its existing unused-field warning. All 14 version fields and Git diff checks passed. The live sync remains on v1.20.4; no live provider scan or automated test suite ran for this change.

## 1.20.4 - 2026-12-22

### 2026-12-22

#### Fixed

- 03:22:11 EST - Record COMC transaction Grade & Notes, retain graded and noted-condition observations, and restrict acquisition results, raw price history, sales activity and price decisions to verified unmarked raw sales. Preserve legacy observations as unverified and distinguish raw-only deferral evidence (#150).

#### Validation

- Frontend, browser server debug and native Ubuntu debug builds passed; all 14 version fields and Git diff checks passed. Inspected archived COMC Recent Sales evidence showing graded and condition notes on base-card pages. A targeted parser review preserved all four transactions and calculated price/activity from the two unmarked raw rows. Reviewed additive migration, deduplication, legacy evidence rejection, raw-only History and scan ranking against a temporary database. The live migration retained all 1,796,664 existing observation rows. Deployed while the prior sync was idle, confirmed COMC sign-in and started the owner-authorized 18-search Young Guns rescan (generation 37). No automated test suite ran.

## 1.20.3 - 2026-12-22

### 2026-12-22

#### Changed

- 03:06:29 EST - Require a recorded USD sale within the preceding seven calendar days for individual and collection scan results. Exclude older or missing sale evidence before ranking and pagination while preserving their historical records (#148).

#### Validation

- Frontend, browser server debug and Ubuntu native debug builds passed. All 14 version fields and Git diff checks passed. Read all three pages of the actual saved Young Guns collection and confirmed 124 eligible listings, reduced from 535, with 23 rainbow, 13 green and 88 yellow. All latest sale dates were on or after December 15, 2026, including three listings dated exactly seven days earlier. Reviewed the first page of all 18 saved individual searches for the same restriction. The browser and native preview were updated while the sync was idle, retaining the 897 completed checks. No new scan or automated test suite ran.

## 1.20.2 - 2026-12-22

### 2026-12-22

#### Added

- 03:00:06 EST - View combined scan results for any saved COMC collection. Reuse the existing sale-price filters, deduplicate catalogue/format observations across member searches, rank results before pagination, and retain the full card details. Scan again opens the selected collection in the Scan workspace (#148).

#### Fixed

- Restore the native `typenum` lockfile entry to its original dependency version and checksum after the previous application-version bump changed that entry.

#### Validation

- Frontend, browser server debug and Ubuntu native debug builds passed; all 14 version values matched and Git diff checks passed. Read the saved Young Guns collection through the new shared result query: 535 unique filtered listings over 11 pages, including 156 rainbow, 43 green, 268 yellow and 68 unknown comparisons. Confirmed global rank, deduplication, card details and individual search results; no provider requests or automated test suite ran. Deployed the new browser and native preview after verifying the full 18-search sync was finished, preserving its 897 completed sales checks. The Ubuntu COMC session reconnected after the idle restart.

## 1.20.1 - 2026-12-22

### 2026-12-22

#### Fixed

- 01:14:10 EST - Show why a selected collection cannot start beside its Run button, including when the current sync is running or paused. The same readiness checks control the individual search run action (#148).

#### Validation

- Frontend build passed and all 14 version locations match (PowerShell unavailable). Updated the browser frontend assets without restarting either service and verified the active sync continued. The backend behavior is unchanged. No automated tests or new live syncs ran.

## 1.20.0 - 2026-12-22

### 2026-12-22

#### Added

- 01:03:42 EST - Save and select named collections of COMC search profiles in the native and browser Scan workspace. Run a collection as one targeted sync with deduplicated search branches, independent checkpoints, and persisted membership (#148).

#### Validation

- Frontend, browser server debug and Ubuntu native debug builds passed. All 14 version fields matched independently (PowerShell unavailable). On an isolated copy of the saved profiles, reviewed the additive migration, collection edits, duplicate names, missing-profile rollback, profile removal, delete behavior, and legacy worker payload with all 18 Young Guns branches. Created the owner’s Young Guns collection in the private sales database and verified the ongoing generation 34 remained active with the same 14-branch plan and desktop PID before and after the browser-only deployment. Browser server returned HTTP 200 and rejected an unsigned request. Native activation is deferred while the sync runs. No new live sync or automated test suite ran.

## 1.19.0 - 2026-12-21

### 2026-12-21

#### Added

- 23:45:33 EST - Bring the current administrator navigation and Hockey Cards workspace to browser clients. View saved scan results and profiles and control the existing Ubuntu COMC sync worker through an owner-authorized private local socket. Use the desktop’s saved inventory and sale stores for browser reads (#41, #120).

#### Fixed

- Restore the browser server build by correcting its unavailable `bytes` lockfile version to 1.12.2.
- Wait for the asynchronously loaded COMC sign-in form and surface failed or timed-out sign-in attempts to browser administrators so they can retry or reset the private COMC browser session.

#### Validation

- Frontend, Ubuntu native debug and browser server debug builds passed; all 14 version metadata fields and Git diff checks passed (PowerShell unavailable). Verified the same-user private socket rejected a non-owner and accepted the current verified owner. In an isolated local browser-server verification instance, owner-authorized inventory, saved profiles, paginated scan results and desktop sync status returned successfully; non-owner and invalid-CSRF requests were forbidden and an invalid remote start was rejected without modifying generation 31. A remote connection request opened the existing COMC sign-in window; provider sign-in confirmation was still pending during observation. The deployed browser service returned healthy on the existing SSH-forwarded port 3000 with the new frontend, preserved owner sessions and shared sales database, and pointed its inventory at the current read-only desktop snapshot. No new live sync or automated test suite ran. The owner confirmed the updated administrator UI is visible in Windows Edge; COMC sign-in requests and a private browser-session reset reached the provider; the provider returned a website error and HTTP 404 after verification.

## 1.18.1 - 2026-12-21

### 2026-12-21

#### Changed

- 21:38:56 EST - Rank manual COMC scan results by rainbow, green, yellow, then unknown comparison and hide red listings before pagination. Share the comparison classification between the scan result repository and UI (#120).

#### Validation

- Frontend and Ubuntu native debug builds passed, along with the diff and 14 version metadata checks (PowerShell unavailable). Opened live saved 2025–26 Series 1 scan results after updating the preview and verified the first entries were rainbow comparisons. Reviewed the classification and pre-pagination red exclusion against the saved sales history. Safely checkpointed active generation 31 at 566 of 1,128 checks, restarted, reconnected, and resumed the same run; its checked count continued increasing. No automated tests were run.

## 1.18.0 - 2026-12-21

### 2026-12-21

#### Added

- 21:05:57 EST - Automatically check disconnected COMC sessions and submit saved credentials when entering Hockey Cards, interacting with its buttons, or detecting expired sign-in. Add owned-copy counts, the five latest logged USD sales, complete saved price-history graphs, and colour-coded listing-to-sale comparisons to targeted scan results (#79, #120).

#### Validation

- Frontend and Ubuntu native debug builds passed; all 14 version metadata fields and diff checks passed (PowerShell was unavailable). In the running desktop preview, opened Hockey Cards with COMC signed out and verified automatic saved-password submission and confirmed connection without manual input. Reviewed the live saved Series 1 results at standard and maximized window widths, including owned and zero-copy counts, five latest sales, full-history graphs, yellow and red comparisons, and the rainbow indicator for a $9.00 listing against an $18.65 recorded sale. The completed generation 30 remained inactive. No new live scan or automated test suite was run.

## 1.17.2 - 2026-12-21

### 2026-12-21

#### Fixed

- 20:52:10 EST - Exclude cards with verified recent-sale evidence below $1 or above $250 from targeted scan results before pagination, using the existing exact-card price deferral validation (#140).

#### Validation

- Frontend and Ubuntu native debug builds passed. A read-only review of the latest Series 1 rookie scan verified 32 below-minimum and two above-maximum exclusions, leaving 148 of 182 saved listing results (50, 50 and 48 per page). The updated desktop preview preserved completed generation 30 with all 53 sales checks. Diff and 14 version metadata checks passed; PowerShell and automated tests were not run.

## 1.17.1 - 2026-12-21

### 2026-12-21

#### Changed

- 20:42:46 EST - Expose the year-specific product filter in targeted scans and indexed browsing, and accept COMC product search URLs with the `ss` sort token. Require pasted URLs to be applied or cleared before running, and validate catalogue links against the selected product or exact set before queueing sales. Preserve independent Recently Added checkpoints and saved profiles (#120).

#### Validation

- Frontend and Ubuntu native debug builds passed. Reviewed the saved year-scoped rookie scan (182 Upper Deck Series 1 and 52 MVP results) and verified the product-family classification on those catalogue URLs. Restarted the desktop preview and confirmed generation 29 stayed finished with all 67 checks completed. Diff and all 14 version metadata checks passed. PowerShell version-check was unavailable. No new live COMC scan or automated tests were run.

## 1.17.0 - 2026-12-20

### 2026-12-20

#### Added

- 00:16:53 EST - Add configurable market sales-activity rules for inactive cards, cards with no recorded sales, and optional minimum sale counts. Preserve exact-card observations, configurable cooldowns, latest sale date and complete or partial recent activity counts. Exclude active price and activity deferrals before committing the sales queue, keeping normal owned, full catalogue and manual reads available (#145, #143).

#### Validation

- Frontend and native debug builds passed. Reviewed the additive migration on an in-memory database copy, and confirmed the updated desktop preview retained all 684 eligible no-sales observations with their original check timestamps and seven-day deadlines. The completed sync remained inactive. No live discovery scan or automated test suite was run.

## 1.16.3 - 2026-12-19

### 2026-12-19

#### Added

- 22:49:27 EST - Allow an administrator to end a paused sales-phase COMC sync, retain saved captures and archive unchecked cards, and start a new scan without loading the entire unfinished queue (#141).

#### Validation

- 22:51:12 EST - Frontend and Ubuntu native debug builds passed. Validated the end-run archive transaction on an in-memory copy, then invoked End sync early in the updated desktop app. Confirmed generation 21 ended with 2,634 exact unchecked references archived, 9,143 listing results retained, 237 completed checks and 8,870 added sale rows preserved, and no active job. No automated tests were run.

## 1.16.2 - 2026-12-19

### 2026-12-19

#### Changed

- 21:47:06 EST - Default market discovery to 25 pages with a selectable per-search limit of 1–100. For non-owned market discoveries, retain recent-sale evidence outside the inclusive $1–$250 range, stop deeper paging when the newest date is verified and defer repeat checks for seven days. Show price-deferral details and counts while retaining owned/full sales checks and active run checkpoints (#140).

#### Validation

- 21:52:45 EST - Frontend and Ubuntu native debug builds passed, as did the Recent Sales reader syntax check. Validated the additive SQL migration and 25 new SQL statements against an in-memory copy of the paused run. Confirmed market-only eligibility, strict inclusive price-range boundaries, cached completion counts, unchanged recheck date, and immutable saved page cap. Updated the desktop preview and confirmed generation 21 remained paused with 100 discovery pages, 237 sales checks completed and 2,634 pending. No live sync or automated test suite was run.

## 1.16.1 - 2026-12-19

### 2026-12-19

#### Changed

- 21:22:40 EST - Default Recently Added and ordinary targeted scans to Buy Now, keeping auction discovery explicit. Preserve fixed-price captures from the paused mixed-format broad run and skip its remaining auction-only matching and sales work (#120).

#### Validation

- 21:24:03 EST - Frontend and Ubuntu debug builds passed. Reviewed the migration against an in-memory copy of the paused run, which retained 9,143 fixed-price results and produced an expected 2,871-card sales queue after owned matching. Updated the running preview and confirmed all 100 captured discovery pages remained saved, the auction matching queue was empty, and the sync stayed paused. Live sales checks were not restarted.

## 1.16.0 - 2026-12-19

### 2026-12-19

#### Added

- 08:04:16 EST - Add 2020s Recently Added discovery, year and indexed-set browsing, named and ad hoc COMC search profiles, attribute/availability/listing-format filters, Match any and Match all, and scoped results with auction bids and exact catalogue links. Preserve separate branch checkpoints and deduplicate the shared sales queue (#120).

#### Validation

- 08:07:59 EST - Verified the supported filters and auction catalogue link against COMC's live browse controls. Frontend and Ubuntu native debug builds passed. Reapplied the schema to an in-memory copy of the existing sales database, verified the original row counts and foreign keys, and prepared the new scoped SQL statements. Restarted the idle desktop preview and confirmed the existing 1,748,486 sale rows and finished sync were preserved. Live scoped scans and automated test suites were not run.

## 1.15.0 - 2026-12-19

### 2026-12-19

#### Added

- 04:57:25 EST - Run COMC sync in an app-owned background worker with saved running intent, scope, checkpoints, and up to three bounded retries of recoverable failures. Preserve provider Retry-After, report retry state in Scan, and keep sales imports and their queue checkpoints atomic (#116).

#### Validation

- 05:06:08 EST - Ubuntu preview advanced sales checks while Home was open, recovered a deliberately brief SQLite write lock on the first automatic retry, and retained a stopped checkpoint across restart. An interrupted active job was reclaimed after administrator login and paused safely for COMC sign-in. A real card-page timeout exhausted the 0/5/30-second retry sequence and displayed the paused checkpoint. Frontend and native debug builds passed. Server check was blocked by the existing locked `bytes` dependency version being unavailable from the configured registry.

## 1.14.8 - 2026-12-19

### 2026-12-19

#### Changed

- 04:33:39 EST - Tune COMC request pacing using a 500 ms base delay and a minimum 1.5-second interval between sync step starts. Use a single bounded preview override for the base delay and preserve provider Retry-After cooldowns (#122).

#### Validation

- 04:50:31 EST - Completed the remaining 460 sales checks with zero HTTP 429 responses, including 388 unchanged checks. One unrelated page timeout retained the checkpoint and resumed after the monitor selected Resume. Minimum observed successful step-start spacing was 1,506 ms. Frontend and Ubuntu native debug builds passed.

## 1.14.7 - 2026-12-18

### 2026-12-18

#### Changed

- 03:55:32 EST - Trial 75 ms pacing between COMC sync steps, inventory pages, and Recent Sales pages following observed HTTP 429 rate limiting (#122).

## 1.14.6 - 2026-12-18

### 2026-12-18

#### Added

- 02:41:27 EST - Include sanitized HTTP request and response headers in COMC scan diagnostics, including rate-limit, cache, and Cloudflare values (#134).

## 1.14.5 - 2026-12-18

### 2026-12-18

#### Added

- 02:26:55 EST - Back off automatically on COMC HTTP 429 responses, starting at five seconds, increasing on repeated rate limiting, and honoring longer Retry-After values. Preserve saved progress and show the cooldown in Scan (#132).

## 1.14.4 - 2026-12-18

### 2026-12-18

#### Changed

- 01:27:42 EST - Trial 50 ms pacing between COMC sync steps, inventory pages, and Recent Sales pages.

## 1.14.3 - 2026-12-18

### 2026-12-18

#### Changed

- 01:22:24 EST - Trial 100 ms pacing between COMC sync steps, inventory pages, and Recent Sales pages.

## 1.14.2 - 2026-12-17

### 2026-12-17

#### Changed

- 03:46:55 EST - Reduce the manual COMC sync delay between successful steps from 500 to 250 ms for an Ubuntu preview trial.

## 1.14.1 - 2026-12-17

### 2026-12-17

#### Fixed

- 03:18:34 EST - Report Recently Added pages, checkpoint overlap, and why the listing pass ended (#119).
- 03:18:34 EST - Keep saved sales totals current and label them as database-wide (#107).

## 1.14.0 - 2026-12-17

### 2026-12-17

#### Changed

- 01:44:38 EST - Organize the native Hockey Cards workspace into Inventory, My COMC History, Sales Index, Scan, and Settings. Move COMC session controls into Settings and disable hourly desktop watch (#117).

## 1.13.10 - 2026-12-17

### 2026-12-17

#### Changed

- 01:36:28 EST - Use a permanent compact desktop navigation rail and remove the quick-prompt button above Hockey Cards (#117).

## 1.13.9 - 2026-12-17

### 2026-12-17

#### Added

- 01:16:11 EST - Add a Market only COMC sync that skips inventory refresh and owned-only sales checks (#126).

## 1.13.8 - 2026-12-17

### 2026-12-17

#### Fixed

- 01:02:46 EST - Show the COMC verification window without blocking the Ubuntu WebView callback (#87).

## 1.13.7 - 2026-12-17

### 2026-12-17

#### Changed

- 00:29:57 EST - Discover Buy Now hockey listings in COMC Text view from page one while retaining sales checks for owned cards (#120).

## 1.13.6 - 2026-12-17

### 2026-12-17

#### Changed

- 00:09:27 EST - Shorten the pause after each successful COMC sync step from 1.5 seconds to 0.5 seconds (#122).

## 1.13.5 - 2026-12-17

### 2026-12-17

#### Changed

- 00:02:06 EST - Skip image loads during COMC scans and read later Recently Added pages in Text view (#120).

## 1.13.3 - 2026-12-16

### 2026-12-16

#### Changed

- 21:04:07 EST - Finish COMC Recently Added after finding at least 95% of the previous checkpoint and save the current first page (#112).

## 1.13.1 - 2026-12-16

### 2026-12-16

#### Fixed

- 16:55:31 EST - Read COMC listings with graded aftermarket autograph URLs and keep their catalogue IDs and condition links (#114).

## 1.13.0 - 2026-12-16

### 2026-12-16

#### Changed

- 00:04:03 EST - Limit the regular COMC sales check to owned cards and new Recently Added discoveries. Offer a separate full catalogue scan and preserve the scope of paused runs (#112).

## 1.12.3 - 2026-12-15

### 2026-12-15

#### Fixed

- 18:54:24 EST - Continue the Recently Added sync through pages containing only recognized COMC eBay auction tiles. Preserve the listing checkpoint until coverage is verified (#110).

## 1.12.2 - 2026-12-15

### 2026-12-15

#### Fixed

- 02:50:21 EST - Allow the browser-local COMC verification frame during confirmed challenges and show the challenge during interactive scans. Retain the original HTTP status on failures, and reset the private COMC session without losing saved scan progress. Log access failures and verification outcomes in the desktop journal (#87).

## 1.11.8 - 2026-12-14

### 2026-12-14

#### Changed

- 01:01:45 EST - Limit unified COMC sync to five Recent Sales pages per card while preserving saved history and existing checkpoints (#105).

## 1.11.7 - 2026-12-14

### 2026-12-14

#### Added

- 00:26:42 EST - Add opt-in COMC sync diagnostics for timestamped HTTP requests and statuses, scan decisions, SQLite timing, and pacing (#103).

## 1.11.6 - 2026-12-13

### 2026-12-13

#### Documentation

- 14:06:14 EST - Record planned Dashlane vault connectivity and the direct API-key option (#97).

## 1.11.5 - 2026-12-11

### 2026-12-11

#### Fixed

- 05:34:22 EST - Open the desktop Quit confirmation over the current workspace and show any shutdown blocker in the dialog. Require the running development preview to use the latest intended app revision.

## 1.11.4 - 2026-12-11

### 2026-12-11

#### Changed

- 05:30:53 EST - Capture one opt-in Ubuntu COMC sign-in timeline with request outcomes, pending snapshots, and sanitized challenge diagnostics. (#93)

## 1.11.3 - 2026-12-09

### 2026-12-09

#### Fixed

- 20:28:59 EST - Stop COMC Recent Sales pagination at verified overlap with saved sales, including completed Card Index reads, while preserving duplicate sale counts. (#89)

## 1.11.2 - 2026-12-09

### 2026-12-09

#### Fixed

- 20:15:45 EST - Prevent concurrent Card Index and COMC Sync startup from failing to load the saved run. Report sync storage failures with sync-specific wording. (#89)

## 1.11.1 - 2026-12-09

### 2026-12-09

#### Fixed

- 20:03:02 EST - Use verified COMC card links to map owned item IDs to catalogue IDs during sync. Resuming an older matching pass refreshes those links before retrying unmatched copies. (#89)

## 1.11.0 - 2026-12-09

### 2026-12-09

#### Added

- 03:29:41 EST - Add a resumable manual COMC sync for owned inventory, Recently Added hockey listings, and saved-card Recent Sales. Retain owned copy IDs, market checkpoints, and verified sales progress. (#89)

#### Validation

- 03:31:02 EST - Frontend build, Rust development check, JavaScript syntax checks, an in-memory SQLite migration check, version-field review, and diff review passed. PowerShell was unavailable. Automated tests and a live COMC sync were not run.

## 1.10.12 - 2026-12-06

### 2026-12-06

#### Fixed

- 03:31:39 EST - Restore collection-wide saved sale-row and card counts in Sales History, refresh them while the view is open, and wait for a card selection before showing individual sales. (#76)

#### Validation

- 03:33:15 EST - Frontend and Rust development builds, version-field review, and scoped diff review passed. The desktop app displayed the database-wide totals without selecting a card. Live count increments were not observed because indexing remained paused. Tests not run (rapid-development policy).

## 1.10.11 - 2026-12-06

### 2026-12-06

#### Fixed

- 03:02:42 EST - Keep automatic Recent Sales security checks in the background for up to 60 seconds; pause with the card pending if COMC does not clear them. (#76)

#### Validation

- 03:04:45 EST - Frontend and Rust development builds, version-field review, and scoped diff review passed. Live Recent Sales acceptance was blocked by COMC's unresolved automatic verification during saved sign-in. Tests not run (rapid-development policy).

## 1.10.10 - 2026-12-06

### 2026-12-06

#### Fixed

- 02:56:01 EST - Show the app-owned COMC verification window during a challenged Recent Sales card read, then continue the same read after verification. (#76)

#### Validation

- 03:00:21 EST - Rust development build and version-field review passed. The desktop index resumed after COMC verification and saved additional cards. Tests not run (rapid-development policy).

## 1.10.9 - 2026-12-06

### 2026-12-06

#### Fixed

- 02:20:45 EST - Retry an initial COMC Recent Sales page timeout once, then defer only that pending card for the current index run so other hockey cards continue. A full-read timeout defers without an immediate retry. (#75, #76)

## 1.10.8 - 2026-12-06

### 2026-12-06

#### Documentation

- 02:05:18 EST - Add an agent rule to clean verified inactive Overlay Forge build caches when disk space is low, while preserving running builds and user data.

## 1.10.7 - 2026-12-06

### 2026-12-06

#### Changed

- 01:59:47 EST - Submit the saved COMC sign-in form from the app-owned window during desktop testing, leaving security verification to the user. (#79)

## 1.10.6 - 2026-12-05

### 2026-12-05

#### Changed

- 20:49:07 EST - Limit the COMC catalogue and Recent Sales index to hockey; preserve previously indexed other-sport cards and their saved cursors without continuing their scans. (#75, #76)

## 1.10.5 - 2026-12-05

### 2026-12-05

#### Fixed

- 20:25:00 EST - Select COMC All Items before validating catalogue results and recognize its verified empty page-one search layout, while still rejecting blank later pages. (#75, #76)

## 1.10.4 - 2026-12-05

### 2026-12-05

#### Fixed

- 20:07:42 EST - Cover COMC catalogue searches beyond its readable page-100 boundary with saved Newest and Oldest passes at 100 cards per page; include Bowman - Chrome set variants and reject empty result pages. (#75, #76)

#### Validation

- 20:07:42 EST - Built the frontend and Rust desktop app; verified COMC's 168-page Bowman search, blank page 101, the page-100 Newest-to-Oldest handoff, and 90 matching cards saved from Oldest page 1 in the app-owned session.


## 1.10.3 - 2026-12-05

### 2026-12-05

#### Fixed

- 19:12:15 EST - Accept COMC catalogue pager links that reorder the same search filters, preserving consecutive page and search validation. (#75, #76)

## 1.10.2 - 2026-12-05

### 2026-12-05

#### Fixed

- 16:57:35 EST - Follow COMC Recent Sales beyond 100 pages without truncating saved prices; use canonical card subjects for catalogue titles, including numbered and checklist cards. (#75, #76)

## 1.10.1 - 2026-12-05

### 2026-12-05

#### Fixed

- 16:48:00 EST - Keep graded listing and condition labels out of COMC catalogue card titles. Existing newly indexed titles were normalized in the private database. (#75, #76)

## 1.10.0 - 2026-12-05

### 2026-12-05

#### Added

- 01:38:44 EST - Add a resumable COMC catalogue index for recent Young Guns, rookie and numbered product families, and their dated Recent Sales in the app-owned session. (#75)

## 1.8.11 - 2026-12-04

### 2026-12-04

#### Added

- 05:57:20 EST - Check the COMC homepage once after interactive desktop sign-in and keep verification in the same window. (#72)

## 1.8.10 - 2026-12-04

### 2026-12-04

#### Added

- 05:47:38 EST - Show COMC verification during a manual watch scan and resume the same page when verification completes. (#71)

## 1.8.9 - 2026-12-04

### 2026-12-04

#### Fixed

- 05:38:20 EST - Check the existing COMC session without starting sign-in again and surface provider verification on blocked background reads. (#69)

## 1.8.8 - 2026-12-04

### 2026-12-04

#### Added

- 05:26:16 EST - Log COMC desktop HTTP headers with redaction, navigation and TLS status, and TCP snapshots by default. (#69)

## 1.8.7 - 2026-12-04

### 2026-12-04

#### Added

- 00:50:33 EST - Open COMC sign-in directly and optionally fill credentials saved in the Ubuntu desktop keyring. (#68)

## 1.8.6 - 2026-12-04

### 2026-12-04

#### Added

- 00:38:27 EST - Restore an opted-in Google desktop session across restarts using the existing protected credential store. (#66)

## 1.8.5 - 2026-12-04

### 2026-12-04

#### Removed

- 00:30:20 EST - Remove legacy COMC popup importing and display. Recent Sales remains the COMC completed-sales workflow. (#64)

## 1.8.4 - 2026-12-04

### 2026-12-04

#### Fixed

- 00:19:12 EST - Release the administrator-session lock during the Recent Sales read and reacquire it before saving, following the inventory refresh workflow. (#64)

## 1.8.3 - 2026-12-04

### 2026-12-04

#### Fixed

- 00:14:43 EST - Open the COMC card in the desktop session before reading Recent Sales and distinguish card-page errors from numbered pager errors. (#64)

## 1.8.2 - 2026-12-04

### 2026-12-04

#### Added

- 00:01:37 EST - Read and save Recent Sales for one COMC Hockey card directly from the signed-in Ubuntu desktop app. (#64)

## 1.8.1 - 2026-12-03

### 2026-12-03

#### Fixed

- 23:25:55 EST - Start the native COMC inventory read when the form is ready, recognize COMC sign-in redirects, and follow numbered and named inventory page links. (#62)

#### Validation

- 23:31:34 EST - Verified the signed-out prompt and a complete signed-in Ubuntu desktop refresh. The saved SQLite row count matched the desktop count.

## 1.8.0 - 2026-12-03

### 2026-12-03

#### Added

- 22:53:47 EST - Refresh COMC inventory through the signed-in Ubuntu desktop app and save complete observations to the same format as the browser inventory. (#62)

## 1.7.1 - 2026-12-03

### 2026-12-03

#### Fixed

- 00:13:59 EST - Import consecutive COMC Recent Sales pages from a sanitized HAR, including verified pagination responses. Preserve repeated sale observations across pages. (#58)

#### Validation

- 00:13:59 EST - Verified all 84 Phil Kessel Young Guns sales from a five-page capture and confirmed that reimport adds zero duplicates.

## 1.6.0 - 2026-12-02

### 2026-12-02

#### Added

- 17:35:16 EST - Shared the Admin Home integrations dashboard and the User view toggle across native and browser Overlay Forge. Native GitHub and Local LLM Chat reuse the browser provider services. (#55)

#### Fixed

- 17:35:16 EST - Return to Overlay Forge after confirming COMC sign-in. Use software rendering for the Ubuntu COMC views and report interrupted scan processes. (#55)

## 1.5.0 - 2026-12-02

### 2026-12-02

#### Added

- 16:59:31 EST - Added native Ubuntu COMC sign-in and a resident hourly listings watch using a private app-owned WebKit profile. The watch reuses the existing COMC parser and digest. (#53)

## 1.4.0 - 2026-12-01

### 2026-12-01

#### Added

- 00:52:37 EST - Added an optional hourly COMC watch in Brave and an unread Ubuntu digest for first-seen numbered rookie hockey cards and scarce asking-price drops. (#52)

## 1.2.0 - 2026-11-30

### 2026-11-30

#### Added

- 21:40:57 EST - Added the Ubuntu Hockey Cards Research Scanner for stacked Recently Added filters, exact-condition saved sales, and a cached fixture workflow. Live COMC lookup remains blocked. (#50)

#### Fixed

- 22:04:09 EST - Skip COMC eBay auction promotion tiles during Recently Added capture. The patched parser read 98 cards from the signed-in page. (#50)

## 1.1.1 - 2026-11-28

### 2026-11-28

#### Changed

- 22:22:31 EST - Track the Hockey Cards source directly under `modules/hockey-cards`. The integrated views use the existing separate Hockey Cards databases. (#46)

## 1.1.0 - 2026-11-28

### 2026-11-28

#### Added

- 01:37:41 EST - Added owner-only Hockey Cards in the desktop and opt-in browser host. Combine card search, year, COMC sale status and USD price filters with sorting over saved inventory. The browser can import inventory and Recent Sales captures and look up saved sales by catalog ID. An optional Brave extension can read and save inventory from a signed-in COMC tab, with verified partial results and progress retained if its popup is closed. It can also save Recent Sales automatically when the user opens a COMC Hockey card, including catalog history displayed on a graded listing. It reads all verified Recent Sales pages in one deduplicated observation. The pane has top buttons for Inventory, Market, and Sales History. Refresh Market reads the latest Recently Added page in Brave and keeps the active filters. It uses a direct COMC tab handoff and reports whether the snapshot was saved. (#37)

## 0.7.0 - 2026-11-27

### 2026-11-27

#### Added

- 19:47:40 EST - Added owner-only Local LLM Chat beside Media in the browser app with an in-memory transcript, follow-ups and a new chat action. The Ubuntu backend uses Ollama with the installed `qwen3:8b` model on loopback. (#35)

#### Validation

- 19:47:40 EST - The owner marked Local LLM Chat validated after deployment to browser port 3000. On the identical preview build, Qwen recalled a test code on follow-up, and an approved non-owner could load Media and received HTTP 403 from chat.

## 0.6.1 - 2026-11-27

### 2026-11-27

#### Fixed

- 18:36:04 EST - Clarified that desktop Google client import and local administrator setup are separate prerequisites for sign-in. The sign-in screen shows how to complete missing administrator setup.

## 0.6.0 - 2026-11-27

### 2026-11-27

#### Added

- 17:37:23 EST - Added Rob's private Projects catalog inside the existing host shell: add/edit, search, stage and Waiting on me filters, archive/restore, and named permanent deletion from Archived. Linked work stays untouched.
- 17:37:23 EST - Added host-owned SQLite records, a delete-archive trigger and a transactional seed ledger for 24 curated project entries. Family and browser Media clients have no Projects access.

#### Validation

- 17:37:23 EST - Focused native project checks passed for persistence, archive/delete guards, named confirmation, filters, safe references and seed idempotency; frontend build passed. Runtime acceptance details are recorded in docs/VALIDATION.md.

## 0.5.1 - 2026-11-25

### 2026-11-25

#### Changed

- 15:54:44 EST - Reused one accessible < or > sidebar-border toggle across native and browser shells, keeping existing collapse persistence. Pinned the Media content-tab/search refinement (#27).
- 15:54:44 EST - Added a fixed safe missing-credential response through the HTTP error abstraction and documented backend provider setup for the Ubuntu user service.

#### Validation

- 15:54:44 EST - Changed-component syntax and targeted TypeScript checks, Rust formatting, version consistency and scoped diff review passed. Tests not run (rapid-development policy). Builds and browser runtime acceptance not performed.
- 15:54:44 EST - Read-only inspection confirmed the running Ubuntu service lacks TMDB and Google Books credentials. The owner will transfer the TMDB token later; live search remains unvalidated.

## 0.5.0 - 2026-11-24

### 2026-11-24

#### Added

- 16:30:07 EST - Added a headless browser server with Google Web OAuth, manually approved Gmail/Workspace addresses, first-login Google subject pinning and independent revocable browser sessions (#25).
- 16:30:07 EST - Added browser transport for the shared family Media UI, client-side link opening and per-account navigation preference, without exposing desktop administration, file import or server-side program launching.
- 16:30:07 EST - Reused Media's headless services and extracted shared Google signature/claim verification for native and browser authentication. Added HTTPS proxy, local development and approval-management setup.

#### Validation

- 16:30:07 EST - Frontend build, headless server check/Clippy, native library check and scoped authentication review passed. Linux dependency-tree inspection confirms no GUI runtime in server mode. Tests not run (rapid-development policy). Public URL, Google Web client, real login, public TLS/proxy and Ubuntu runtime acceptance remain owner configuration/validation.

## 0.4.1 - 2026-11-24

### 2026-11-24

#### Fixed

- 16:06:46 EST - Fit navigation to the actual viewport height with responsive spacing and single-line labels. All entries and footer controls fit the owner's maximized desktop window without a sidebar scrollbar; genuinely short windows retain accessible overflow (#23).

#### Validation

- 16:06:46 EST - Observed the sidebar overflow before the fix and all controls fitting without a scrollbar afterward in the running maximized Windows app. Other monitor/scaling combinations and Linux remain unverified. Tests not run (rapid-development policy).

## 0.4.0 - 2026-11-24

### 2026-11-24

#### Changed

- 15:46:49 EST - Replaced repeated page headings and the explanatory Home/chat content with a graphical connections dashboard. Chat stays in Chat; product links move into shared navigation (#22).
- 15:46:49 EST - Linked Media's owning repository as a pinned source submodule, embedding its existing UI and native services in the host without a second product executable or server. Preserved its separate database and standalone developer mode.
- 15:46:49 EST - Added native session authorization for embedded Media, administrator-only settings/import operations, and a family shell with integrated Media while keeping host AI administration private.

#### Validation

- Frontend build, host native development compilation/relaunch, Media standalone frontend/native builds, warning-free library Clippy, version consistency and final diff review passed. One host executable was observed with no separate Media executable. Tests not run (rapid-development policy); updated UI/provider and Linux integrated acceptance remain pending.

## 0.3.6 - 2026-11-23

### 2026-11-23

#### Fixed

- 22:59:26 EST - Open Google OAuth in the Ubuntu default browser through GIO and document local Google setup.

#### Validation

- Ubuntu frontend and native debug builds passed, along with all 33 native tests. Live Google sign-in opened Brave and returned to Overlay Forge with a verified family session.

## 0.3.5 - 2026-11-23

### 2026-11-23

#### Changed

- 22:11:52 EST - Persist dashboard navigation collapse state in host SQLite and restore it after restart. Authorized native commands own storage; failed saves are visible and restore the previous state (#20).

#### Validation

- Frontend build, native development compilation/relaunch, version consistency and diff review passed. Restart persistence awaits owner confirmation. Tests not run (rapid-development policy).

## 0.3.4 - 2026-11-23

### 2026-11-23

#### Changed

- 21:50:21 EST - Added a keyboard-accessible dashboard navigation toggle and independent main/navigation scrolling, retaining the selected page and draft when collapsed (#20).

#### Validation

- 21:50:21 EST - Frontend TypeScript/Vite build passed. Tests not run (rapid-development policy); visual acceptance remains pending.

## 0.3.3 - 2026-11-23

### 2026-11-23

#### Fixed

- 19:27:59 EST - Return successful Google sign-in to the main Overlay Forge dashboard instead of automatically launching the last-used product. Authentication and ChatGPT administration remain host-owned (#17).

## 0.3.2 - 2026-11-23

### 2026-11-23

#### Changed

- 19:22:54 EST - Updated the Google Desktop OAuth client ID to the owner's new Overlay Forge client; native JSON import continues to require an exact client match (#17).

## 0.3.1 - 2026-11-23

### 2026-11-23

#### Fixed

- 19:12:04 EST - Import the configured Google Desktop client's application secret into native protected storage and include it in token exchange. Added bounded native JSON import and safe rejection diagnostics after browser authorization failed to establish an app session (#17).

## 0.3.0 - 2026-11-23

### 2026-11-23

#### Added

- 19:02:27 EST - Added Google desktop sign-in and family/admin roles. Only the pinned administrator can access the existing protected ChatGPT connection, chat history, drafts and requests. Family members can open products; curated AI media actions remain future work (#17).

## 0.2.1 - 2026-11-23

### 2026-11-23

#### Fixed

- 18:11:57 EST - Restore a minimized quick prompt before focusing it through the shared window manager, including the shortcut and main-app button (#15).

## 0.2.0 - 2026-11-16

### 2026-11-16

#### Added

- 19:44:37 EST - Added a resident ChatGPT composer, browser sign-in, streamed multi-turn replies on the connected ChatGPT plan, and protected local conversation history (#15).
- 19:44:37 EST - Added the dashboard and compact prompt with a shared native request registry, local status checks, and tray access.

#### Validation

- The Windows preview completed ChatGPT verification, streamed follow-ups with earlier context, and restored three completed turns after restart. See [Host Validation](docs/VALIDATION.md).

## 1.0.4 - 2026-10-20

### 2026-10-20

#### Added

- Added the closed Journal product target with fixed loopback service identity discovery, browser dispatch, requested/last-used launch support, and product refresh (#13). Journal data and credentials remain in its independent repository.

#### Validation

- Reviewed the scoped diff and direct/resume/fallback paths. Tests not run (rapid-development policy); no desktop build, packaging, or launcher runtime validation performed. Existing unrelated documentation edits are excluded.

## 1.0.2 - 2026-08-14

### 2026-08-14

#### Documentation

- 17:12:00 EDT - Recorded `LanInputBridge` as a deferred Overlay Forge Windows module concept with explicit input-safety, authenticated LAN transport, protocol, security, verification, exclusion, and implementation-gate requirements.
- 17:12:00 EDT - Linked deferred module concepts from the project overview and scope while preserving the current host-only implementation boundary.

#### Validation

- 17:12:00 EDT - Passed the frontend production build, backend build, version-consistency check, and diff validation; no module implementation or runtime behavior changed.

## 1.0.1 - 2026-08-04

### Changed

- Audited every active host Markdown file for the repository split, linked the three private product repositories, and clarified the historical boundary for pre-1.0 changelog entries.

## 1.0.0 - 2026-08-04

### 2026-08-04

#### Changed

- 04:16:20 EDT - Rebuilt Overlay Forge as a private typed launcher that dispatches directly to independently owned Media, Gaming, and Retirement products, resumes the last-used valid product, and shows only a minimal fallback picker.

#### Removed

- 04:16:20 EDT - Removed all embedded product, organizer, health-tracking, scheduler, shared-chat, legacy resale, game, media, and retirement business logic from the host.

#### Data

- 04:16:20 EDT - Isolated host state in `overlay-forge-host.sqlite3`; the original `overlay-forge.sqlite3` remains unchanged as a recoverable product-import source.

> Changelog entries below this point describe the former monolithic application before the 1.0 repository split. They are retained only as historical release records; their modules, paths, and ownership statements are not current host architecture.

#### Validation

- 04:16:20 EDT - Validated the frontend production build, Rust build, Clippy review, version consistency, and whitespace checks.

## 0.11.3 - 2026-08-02

### 2026-08-02

#### Added

- 04:52:55 EDT - Added the Retirement Planning foundation workspace with Dashboard, Finances, Budget & Goals, Scenarios, Income Experiments, Simulations, Homes, and Readiness Checklist navigation backed by a local CAD profile.

#### Changed

- 04:52:55 EDT - Replaced the active Repair Resell navigation surface with Retirement Planning and moved the inactive legacy React surface into the archive.

#### Documentation

- 04:52:55 EDT - Added the Retirement Planning guide, archived the prior Repair Resell boundary, and updated the project architecture, data model, scope, validation, deferred-work, overview, and routing documentation.

#### Validation

- 04:52:55 EDT - Validated the foundation with the frontend production build, backend build, all 44 Rust tests, the archive-preservation migration regression test, Clippy, and git diff validation. Clippy reports only the pre-existing legacy Repair Resell high-arity warning.
- 21:01:54 EDT - User manually validated the Retirement Planning module framework for release.

#### Changed

- 21:01:54 EDT - Updated all project version metadata to 0.11.3 for the Retirement Planning foundation.

#### Validation

- 21:03:59 EDT - Revalidated release 0.11.3 with the version-consistency check, frontend production build, backend build, all 44 Rust tests, Clippy, and git diff validation. Clippy reports only the documented legacy Repair Resell high-arity warning.

## 0.11.2 - 2026-08-02

### 2026-08-01

#### Added

- 01:30:18 EDT - Added a Trailmakers Gaming entry focused on vehicle-building chats, build references, screenshots, and future Lua mod work, backed by normalized game and authority-source settings.
- 01:30:18 EDT - Added Trailmakers-specific chat context that prioritizes the requested live gameplay wiki, the official modding guide, and the installed Lua API documentation for version-sensitive mod guidance.

#### Changed

- 01:30:18 EDT - Generalized the existing supported-game section renderer so Trailmakers and future configured games can reuse the shared Gaming module scaffold without game-specific rendering branches.

#### Documentation

- 01:30:18 EDT - Added the Trailmakers guide and routed it through the curated AGENTS.md, README, architecture, data model, feature scope, deferred work, project overview, and validation documentation.

#### Validation

- 01:32:41 EDT - Validated the Trailmakers entry with npm.cmd run build, cargo build, all 43 Rust tests, cargo clippy --all-targets, the focused normalized-schema seed test, git diff --check, and local checks confirming the configured mods directory and trailmakers_docs.lua exist. Clippy reports only the documented pre-existing Repair Resell high-arity warning; repository-wide Rust formatting still has pre-existing drift in untouched code.

### 2026-08-02

#### Changed

- 00:46:52 EDT - Updated all project version metadata to 0.11.2 for the Trailmakers Gaming entry.

#### Validation

- 00:46:52 EDT - User manually validated the Trailmakers game addition for release.
- 00:48:41 EDT - Revalidated release 0.11.2 with the version-consistency check, frontend production build, backend build, all 43 Rust tests, Clippy, and git diff validation. Clippy reports only the documented pre-existing Repair Resell high-arity warning.

## 0.11.1 - 2026-07-29

### 2026-07-29

#### Documentation

- 01:13:29 EDT - Added Media Library routing to `AGENTS.md`, clarified that its documentation map is a curated entry-point index rather than a Markdown inventory, and preserved root-to-subtree instruction and documentation nesting rules for future files.
- 01:27:38 EDT - Replaced mandatory reasoning-level resubmission gates with an execution-first Medium default, current Light/Medium/High/Extra High/Ultra guidance, and automatic higher-effort sub-agent delegation when useful so submitted tasks continue without a reasoning-setting interruption.
- 01:49:49 EDT - Reworked project versioning around one completed change, commit, version, changelog section, and annotated tag; added automatic scope promotion and splitting circuit breakers plus a version-consistency check.
- 01:49:49 EDT - Adopted `0.11.1` as the one-time transition version for the accumulated post-`v0.11.0` documentation-policy work without rewriting the already-pushed commit history.

#### Validation

- 01:53:22 EDT - Validated `0.11.1` metadata and version documentation with `npm.cmd run version:check`, `npm.cmd run build`, `cargo build --manifest-path src-tauri/Cargo.toml`, and `git diff --check`.

## 0.11.0 - 2026-07-22

### 2026-07-20

#### Added

- 19:39:50 EDT - Added a dedicated local-first Books section to Media Library with work/edition modeling, manual books and editions, preferred editions, ownership, Read Next, content-aware reading statuses, page/percent/minute/chapter progress, series overrides, and safe user/provider links.
- 19:39:50 EDT - Added backend-owned Google Books primary search, Open Library fallback/enrichment with documented request identification and throttling, and optional read-only Hardcover exact-ISBN enrichment with partial-provider failure isolation.
- 19:39:50 EDT - Added normalized book work, edition, source identity, author, reader state, link, and series SQLite tables plus fixture-backed provider, ISBN, matching, progress, queue, URL, migration, refresh-preservation, and provider-failure tests.

#### Changed

- 19:39:50 EDT - Changed `obj_media_title.content_type` to accept `BOOK` through an idempotent transaction-safe table rebuild that preserves IDs, existing TMDB identities, indexes, and foreign keys.
- 19:39:50 EDT - Changed all project version metadata from `0.10.0` to `0.11.0` for the Books capability release.

#### Documentation

- 17:34:04 EDT - Deferred backend-owned YouTube full-movie candidate discovery for Media Library titles, including API-only search, official-source preference, completeness/authorization caution, validated direct links, stale-result handling, and *Ghosts of Mars* as an initial user-reported manual validation case.
- 18:29:32 EDT - Deferred a music-specific library for artists, releases, tracks, YouTube music-video/live-performance references, authorized direct MP3 acquisition, and local collection indexing, while explicitly excluding YouTube audio extraction, DRM bypass, and unauthorized downloading or rehosting.
- 19:39:50 EDT - Documented Books architecture, provider/security boundaries, exact matching, progress rules, SQLite ownership, validation matrix, environment configuration, and deferred integrations.

#### Validation

- 20:32:05 EDT - Validated 0.11.0 with `npm run check`, all 43 Rust tests, `cargo clippy --all-targets`, touched-Rust formatting, `git diff --check`, and a logged Tauri desktop startup that completed the live database migration; provider behavior is fixture-tested because Google Books, Hardcover, and Open Library identification environment values were not configured in the validation shell.

### 2026-07-22

#### Validation

- 03:51:01 EDT - User confirmed the full 0.11.0 validation and manual acceptance work complete for release.
- 03:54:18 EDT - Revalidated the release with `npm.cmd run check`, all 43 Rust tests, `npm.cmd run cargo:clippy`, touched-Rust `rustfmt --check`, and `git diff --check`; Clippy reports only the documented pre-existing Repair Resell high-arity warning, while repository-wide formatting remains deferred for untouched legacy Rust files.

## 0.10.0 - 2026-07-20

### 2026-07-20

#### Added

- 14:26:25 EDT - Added the local-first Media Library module with backend-owned TMDB catalogue search, manual entries, movie and episodic progress, Watch Next ordering, tags, Canadian provider availability, manual streaming links, settings, and required attribution.
- 14:26:25 EDT - Added normalized SQLite media title, library entry, season, episode, progress, provider snapshot, availability, streaming link, tag, mapping, and settings tables with transactional refresh preservation.

#### Changed

- 17:08:45 EDT - Changed all project version metadata to `0.10.0` for the Media Library and accumulated post-0.9 capability release cut.

#### Fixed

- 16:38:47 EDT - Fixed Media Library navigation buttons rendering with native browser styles by replacing the retired workspace-tab dependency with shared module-tab styling also used by Repair Resell.

#### Documentation

- 14:26:25 EDT - Added the Media Library guide and updated project architecture, data model, feature scope, deferred scope, validation, README capability, and backend credential documentation.
- 16:12:36 EDT - Deferred backend-owned movie and episode streaming deep links, including TMDB-to-provider mapping, Canadian SQLite caching, clickable provider icons, manual-link fallback, and the no-fabrication/no-scraping boundary.

#### Validation

- 14:30:40 EDT - Validated Media Library with `npm run check`, full Rust tests (13 passed), media-specific Rust tests (8 passed), `cargo clippy --all-targets --no-deps`, Rust formatting, and `git diff --check`; Clippy reports only the 15 documented pre-existing high-arity warnings.
- 15:37:13 EDT - Validated the Media Library merge with current `develop` using `npm run build`, `cargo build`, full Rust tests (16 passed), media-only `rustfmt --check`, `cargo clippy --all-targets`, and `git diff --check`; Clippy reports one pre-existing Repair Resell high-arity warning, while repository-wide `cargo fmt --check` remains blocked by pre-existing formatting drift in the merged upstream changes.
- 16:38:47 EDT - Validated shared Media Library and Repair Resell module-tab styling with `npm run build` and `git diff --check`.
- 16:43:37 EDT - User completed the full Media Library manual acceptance checklist successfully after confirming the module-tab styling fix; the native-styled navigation buttons were the only discovered defect.
- 17:15:25 EDT - Validated the `0.10.0` release metadata with `npm run build`, `cargo build`, and `git diff --check`; the repository stop script released the running debug executable before the successful Rust build.

### 2026-07-11

#### Added

- 18:41:54 EDT - Added The Spell Brigade as a seeded Gaming module with shared chats and screenshots plus Wizards, Spells, Upgrades, Synergies, and Runs planning scaffolds.
- 18:51:50 EDT - Added a game-context picker as the first Gaming workspace toolbar control so games can be switched without expanding the left navigation tree.

#### Changed

- 18:41:54 EDT - Centralized supported game-module section metadata so Path of Exile 2 and The Spell Brigade use the same module navigation and home-scaffold abstraction.
- 19:00:45 EDT - Changed the primary Overlay Forge window to be non-topmost and hide on focus loss while preserving always-on-top behavior for standalone game chat and build-guide windows.

#### Documentation

- 18:41:54 EDT - Documented The Spell Brigade module scope, current scaffold, persistence definition, and deferred game-specific data integrations.
- 18:51:50 EDT - Documented the toolbar game picker as the primary direct path into The Spell Brigade.
- 19:00:45 EDT - Documented the primary-window focus-loss boundary and its manual regression check.

#### Validation

- 18:41:54 EDT - Validated The Spell Brigade module with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, `npm run cargo:clippy`, and `git diff --check`.
- 18:51:50 EDT - Validated the Gaming toolbar game-context picker with `npm run build` and `git diff --check`.
- 19:00:45 EDT - Validated the primary-window focus behavior with `npm run cargo:build`, `npm run cargo:test`, `npm run build`, Windows HWND visibility/topmost inspection, and `git diff --check`; the main window was non-topmost and hid after focus moved, while standalone window policies remained topmost in runtime inspection and unit tests.

### 2026-07-02

#### Added

- 04:18:02 EDT - Added the Repair Resell module with SQLite-backed sources, search profiles, listing imports, snapshots, deterministic keyword/category flags, watchlist toggles, conservative manual source refresh, and manual deal estimates.

#### Changed

- 05:04:12 EDT - Collapsed the Repair Resell tab to a button-only UI shell while leaving the underlying data model and stored records untouched.
- 05:05:49 EDT - Changed the main overlay shell so the left navigation pane starts collapsed by default on app launch.
- 05:09:31 EDT - Unwired Scratchpad, Tasks, and Notes from the main shell navigation/render path while keeping their existing code and data paths intact.
- 05:13:33 EDT - Removed the former Projects module from the active shell, frontend feature/service layer, project chat UI, project-scoped GitHub helper, and registered Tauri command surface while preserving legacy SQLite data.

#### Documentation

- 04:18:02 EDT - Documented the Repair Resell local-first boundary, scraper safety limits, SQLite table family, and deferred LLM/inventory/repair/sales work.
- 04:34:15 EDT - Documented the Repair Resell future vision around restoration-funded learning, multi-item auction pickups, pickup economics, parts harvesting, trailer-enabled hauling, return-load opportunities, and repair knowledge-base history.
- 04:44:22 EDT - Archived the legacy numbered progress model into project history, removed it from active documentation surfaces, and replaced app status wording with neutral current-state language.
- 05:09:31 EDT - Marked Scratchpad, Tasks, Notes, and Calendar for later organizer consolidation review.
- 05:13:33 EDT - Documented the retired Projects module boundary and added future review items for restore, replacement, migration, export, or deletion decisions.

### 2026-06-29

#### Changed

- 00:59:10 EDT - Changed generated build-guide diagram backgrounds to use barely visible gray transparency.
- 13:53:41 EDT - Removed the standalone build-guide overlay titlebar so guide content uses the full window height.
- 13:57:19 EDT - Changed the standalone build-guide overlay so empty guide space, including the toolbar gap left of the zoom buttons, can drag the window.
- 14:04:33 EDT - Added explicit GearBlocks X/Y/Z coordinate rules and visible X, Y, and Z axis markers to generated build-guide diagrams.
- 14:06:56 EDT - Defined the standard GearBlocks car orientation as length on the Z-axis, front toward +Z, rear toward -Z, width on X, and height on Y.
- 14:19:04 EDT - Added a build-guide overlay action that saves a Step 1 review HTML snapshot with the rendered diagram, caption text, step body, placement cues, and related parts.
- 14:21:35 EDT - Added visible build-guide toolbar feedback for Step 1 review snapshot export success and failure states.
- 14:26:11 EDT - Changed Step 1 review HTML snapshots to override captured app overflow styles so exported review files can scroll.
- 14:38:07 EDT - Moved build-guide diagram axis markers to the far-left grid corner and reduced them to one displayed direction per axis.
- 14:39:31 EDT - Added a Codex workflow rule to reopen edited local dev/review HTML files in the default browser after changes.
- 14:56:24 EDT - Changed build-guide Step 1 visuals to promote a named structural anchor such as `Beam x3` before other parts and number each rendered part label by placement order.
- 15:00:35 EDT - Limited GearBlocks build-guide imports to the first three parsed assembly steps for the current Step 1 review loop while preserving full raw Markdown.
- 15:08:01 EDT - Changed GearBlocks build-guide import buttons to show animated `Importing.`, `Importing..`, and `Importing...` labels on the active import action.
- 15:09:39 EDT - Changed the build-guide review export action to save a 3-step HTML review containing diagrams, captions, bodies, placement cues, and related parts for each imported step.
- 15:24:34 EDT - Changed GearBlocks build-guide display text to strip redundant size-class parentheticals from visual labels, captions, placement cues, and 3-step review snapshots while preserving functional descriptors and tooth counts.
- 16:02:07 EDT - Added a direct GearBlocks BepInEx Unity part-preview renderer command that captures the camera-center hit object into an isolated PNG under `OverlayForgePlugin\renders`.
- 16:39:30 EDT - Changed the configured Mouse5 preview-loop shortcut to write incrementing GearBlocks BepInEx `capture_center_part_preview` test commands such as `test-part-preview-1` instead of triggering screenshot capture.
- 16:43:38 EDT - Changed GearBlocks BepInEx part-preview captures to add dark crease and boundary edges so white or low-contrast part faces remain readable.
- 16:59:59 EDT - Changed GearBlocks BepInEx part-preview edge rendering to use thinner adaptive edge lines and a stricter crease threshold.
- 17:08:22 EDT - Added explicit GearBlocks BepInEx part-preview object rotation fields for X, Y, and Z degree sweeps while keeping camera yaw and pitch separate.
- 17:30:43 EDT - Added persisted GearBlocks part render profiles, rotation snap-angle constants, Tauri commands for saving profiles from BepInEx preview status captures, and frontend quaternion transform helpers for build-guide rotation composition.
- 18:44:12 EDT - Removed the temporary GearBlocks build-guide three-step import cap and added a build-guide overlay phase-2 workflow with a full staging manifest, latest-export import trigger, runtime instance count, and full build-review snapshot export.
- 19:03:47 EDT - Added a GearBlocks build-guide manifest expansion helper that turns high-level combustion-engine guide rows into exact staged part instances with paint slots, relative placement hints, rotation hints, and size/config notes.
- 19:23:50 EDT - Changed GearBlocks build-guide staging manifests so paint slots are assigned only to duplicated paintable parts; unique paintable parts now show no paint needed.
- 19:31:41 EDT - Changed GearBlocks build-guide staging manifests to list duplicated paintable parts first by duplicate count, then solo paintable parts, duplicated unpaintable parts, and solo unpaintable parts.
- 19:43:42 EDT - Changed the GearBlocks build-guide overlay to start without stale Latest Export data, add an in-guide Export All action, remove compact summary/status pills, remove scale and geometry panels, and move Glossary to the bottom.
- 20:03:39 EDT - Changed GearBlocks build-guide staging manifests so paint slot numbers restart at slot 1 for each duplicated part type.
- 20:17:17 EDT - Changed GearBlocks build-guide staging manifests to split slash-separated part names and include Corner 90 Pipe in the combustion-engine intake-manifold expansion.
- 20:52:29 EDT - Changed GearBlocks build-guide staging instructions to allow temporary white jig blocks for initial attachment while excluding them from final build design.
- 21:27:55 EDT - Changed GearBlocks combustion-engine staging manifest `Beam x3` uprights to use `90,0,0` rotation instead of `0,0,90`.
- 21:43:38 EDT - Changed the GearBlocks build-guide staging manifest display to show only render-placement fields: Type, Name, Paint, and Rotation.

#### Fixed

- 16:13:15 EDT - Fixed the GearBlocks BepInEx part-preview renderer to fall back from non-renderable physics composite hit roots to the nearest enabled Unity renderer at the raycast hit point.
- 16:17:53 EDT - Fixed the GearBlocks BepInEx part-preview renderer fallback to always use the nearest enabled Unity renderer when collider hierarchy lookup fails, with selection diagnostics in the status JSON.
- 16:23:32 EDT - Fixed the GearBlocks BepInEx part-preview renderer discovery to scan all loaded Unity renderers and remove the strict MeshRenderer/SkinnedMeshRenderer filter that excluded GearBlocks visual meshes.
- 16:31:54 EDT - Changed GearBlocks BepInEx part-preview captures to render only the isolated part/object on a neutral background, leaving grid and axis composition to build-step images.
- 16:59:59 EDT - Fixed GearBlocks BepInEx part-preview fallback selection so huge environment renderers such as the boundary indicator are ignored, crank sub-renderer hits can promote to a reasonable parent part group, and non-readable Unity meshes skip edge extraction without mesh-access errors.
- 21:33:58 EDT - Fixed the GearBlocks build-guide overlay so unfocused-window translucency applies to gray backgrounds instead of reducing guide text readability.

#### Documentation

- 19:43:42 EDT - Documented the GearBlocks build-guide Export All workflow and the simplified Build Info view.
- 20:10:03 EDT - Documented the 32 default GearBlocks paint palette slots for build-guide staging references.
- 20:17:17 EDT - Documented that combustion-engine staging manifests can use parts from multiple GearBlocks categories, including Pipes.
- 20:52:29 EDT - Documented that temporary white jig blocks are placement aids only and must not be counted as build-guide parts.
- 21:27:55 EDT - Documented observed GearBlocks `Beam x3` rotation behavior for build-guide staging.
- 21:43:38 EDT - Documented that the build-guide staging list is for render capture and shows only part type, instance name, paint slot, and rotation.

#### Validation

- 00:59:10 EDT - Validated the generated diagram background transparency update with `npm run build` and `git diff --check`.
- 13:53:41 EDT - Validated the build-guide overlay titlebar removal with `npm run build` and `git diff --check`.
- 13:57:19 EDT - Validated the build-guide empty-space drag behavior with `npm run build` and `git diff --check`.
- 14:04:33 EDT - Validated GearBlocks coordinate-axis rules and build-guide diagram axis markers with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run build`, `npm run cargo:build`, and `git diff --check`.
- 14:06:56 EDT - Validated the GearBlocks standard car-orientation rule with `npm run cargo:build` and `git diff --check`.
- 14:19:04 EDT - Validated the Step 1 review snapshot export with `npm run build` and `git diff --check`.
- 14:21:35 EDT - Validated Step 1 review snapshot toolbar feedback with `npm run build` and `git diff --check`.
- 14:26:11 EDT - Validated scrollable Step 1 review snapshot exports with `npm run build` and `git diff --check`.
- 14:38:07 EDT - Validated far-corner single-direction build-guide axis markers with `npm run build` and `git diff --check`.
- 14:39:31 EDT - Validated the local dev HTML browser-refresh workflow rule with `git diff --check`.
- 14:56:24 EDT - Validated Step 1 structural-anchor promotion and numbered part labels with `npm run build` and `git diff --check`.
- 15:00:35 EDT - Validated the GearBlocks three-step import cap with `npm run cargo:test`, `npm run cargo:build`, `npm run build`, and `git diff --check`.
- 15:08:01 EDT - Validated GearBlocks build-guide import button progress labels with `npm run build` and `git diff --check`.
- 15:09:39 EDT - Validated the 3-step build-guide review HTML export with `npm run build` and `git diff --check`.
- 15:24:34 EDT - Validated GearBlocks build-guide size-parenthetical display cleanup with `npm run build`, a cleaned local 3-step review HTML text check, and `git diff --check`.
- 16:02:07 EDT - Validated the direct GearBlocks BepInEx part-preview renderer with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj` and `git diff --check`; install/run validation was skipped because GearBlocks was running.
- 16:13:15 EDT - Validated the GearBlocks BepInEx non-renderable hit-root fallback with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`.
- 16:17:53 EDT - Validated the GearBlocks BepInEx nearest-renderer preview fallback with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`.
- 16:23:32 EDT - Validated the GearBlocks BepInEx all-loaded-renderers preview discovery with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`.
- 16:31:54 EDT - Validated the GearBlocks BepInEx neutral-background part-only preview change with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`.
- 16:39:30 EDT - Validated the Mouse5 GearBlocks part-preview command shortcut with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run cargo:build`, and `git diff --check`.
- 16:43:38 EDT - Validated the GearBlocks BepInEx part-preview edge overlay with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`, installed the rebuilt DLL into the local GearBlocks BepInEx plugin folder while GearBlocks was closed, and ran `git diff --check`.
- 16:59:59 EDT - Validated the GearBlocks BepInEx part-preview selection and edge-safety fixes with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`; install/run validation was skipped because GearBlocks process `9380` was running.
- 17:08:22 EDT - Validated GearBlocks BepInEx part-preview rotation command support with `dotnet build gearblocks-bepinex-workspace\OverlayForgeGearBlocksPlugin\OverlayForgeGearBlocksPlugin.csproj`, `cargo fmt --manifest-path src-tauri\Cargo.toml`, and `npm run cargo:build`, then installed the rebuilt DLL into the local GearBlocks BepInEx plugin folder while GearBlocks was closed.
- 17:31:38 EDT - Validated GearBlocks part render profiles and rotation transform helpers with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run cargo:build`, `npm run cargo:test`, `npm run build`, and `git diff --check`.
- 18:45:15 EDT - Validated the full GearBlocks build-guide import and phase-2 latest-export workflow with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run cargo:build`, `npm run cargo:test`, `npm run build`, and `git diff --check`.
- 19:04:30 EDT - Validated GearBlocks build-guide manifest expansion with `npm run build` and `git diff --check`.
- 19:23:50 EDT - Validated duplicate-only GearBlocks staging-manifest paint slots with `npm run build` and `git diff --check`.
- 19:31:41 EDT - Validated GearBlocks staging-manifest list ordering with `npm run build` and `git diff --check`.
- 19:45:20 EDT - Validated the GearBlocks build-guide Export All and simplified info view changes with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run build`, `npm run cargo:build`, and `git diff --check`.
- 20:04:06 EDT - Validated per-part-type GearBlocks staging-manifest paint slots with `npm run build` and `git diff --check`.
- 20:10:03 EDT - Validated GearBlocks default paint palette documentation with `git diff --check`.
- 20:17:17 EDT - Validated GearBlocks slash-separated pipe staging manifest parsing with `npm run build` and `git diff --check`.
- 20:52:29 EDT - Validated temporary white jig block staging guidance with `npm run build` and `git diff --check`.
- 21:28:14 EDT - Validated GearBlocks `Beam x3` upright rotation correction with `npm run build` and `git diff --check`.
- 21:34:18 EDT - Validated GearBlocks build-guide unfocused background translucency styling with `npm run build` and `git diff --check`.
- 21:44:00 EDT - Validated GearBlocks render-focused staging manifest columns with `npm run build` and `git diff --check`.

### 2026-06-28

#### Changed

- 11:28:32 EDT - Changed the GearBlocks build-guide overlay into a step-focused view with a static Overlay Forge-generated isometric placement diagram, step navigation, current-step instructions, and related placement parts.
- 12:48:56 EDT - Changed the GearBlocks build-guide overlay to separate Build Info from Build Steps, with Build Steps showing generated isometric diagrams and detailed placement/attachment captions only.
- 21:04:32 EDT - Changed GearBlocks build-guide diagrams to use semi-realistic procedural catalog profiles for combustion-engine parts, including a composite cylinder-and-axle rendering for `Engine Rear (Driven) Crank x2 & Axle`.
- 22:58:17 EDT - Added generic local game character build records and changed the Path of Exile 2 Builds section to list, edit, activate, and delete POE2 build records from SQLite.

#### Fixed

- 12:24:13 EDT - Fixed Tauri shutdown lifecycle handling so background GearBlocks import, scheduler, and mouse-shortcut worker loops stop before continuing to access app state during process exit.

#### Documentation

- 11:28:32 EDT - Documented that GearBlocks build-guide visuals are rendered in Overlay Forge from parsed guide steps and part rows without requiring GearBlocks script windows, BepInEx, or a persisted visual-step table.
- 12:48:56 EDT - Documented the Build Info and Build Steps view split for GearBlocks build-guide overlays.
- 21:04:32 EDT - Documented GearBlocks build-guide procedural part profiles for catalog parts whose dimensions should not be interpreted as generic boxes.
- 22:58:17 EDT - Documented the Path of Exile 2 build-planner foundation, `obj_game_character_build`, and the boundary that passive tree, item, gem, and calculation layers remain future work.

#### Validation

- 11:31:38 EDT - Validated the GearBlocks static isometric build-step overlay with `npm run build` and `git diff --check`.
- 12:24:13 EDT - Validated the Tauri shutdown lifecycle fix with `npm run cargo:build`.
- 12:48:56 EDT - Validated the GearBlocks build-guide view split with `npm run build`.
- 21:04:32 EDT - Validated GearBlocks build-guide procedural part profiles with `npm run build`.
- 22:59:10 EDT - Validated the Path of Exile 2 local build-record foundation with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run build`, `npm run cargo:build`, `npm run cargo:test`, `npm run cargo:clippy`, and `git diff --check`.

### 2026-06-26

#### Changed

- 01:49:27 EDT - Changed GearBlocks runtime sync so automatic scene-delta monitoring is disabled and GearBlocks chat submission requests/imports a rich full-scene export before prompt context is assembled.
- 02:10:56 EDT - Added the Mobalytics Ice Shot Deadeye leveling guide as the currently played Path of Exile 2 build and surfaced it in the POE2 Builds section.
- 21:56:15 EDT - Changed GearBlocks runtime export storage so successful imports populate normalized part definition and latest scene instance rows instead of retaining raw full-scene export JSON in SQLite.
- 21:58:50 EDT - Cleaned the local SQLite database by backing up the pre-cleanup file, backfilling latest GearBlocks runtime part instances, clearing historical raw runtime export JSON, checkpointing WAL, and vacuuming the database.
- 22:07:42 EDT - Added normalized GearBlocks definition and value tables for runtime metadata fields, attachment types, part settings, and output/control channels.
- 22:23:44 EDT - Changed GearBlocks chat prompt context to use a backend scene-context service that reads normalized SQLite scene rows and definition/value tables before falling back to legacy raw export JSON.
- 22:51:22 EDT - Changed GearBlocks chat Send / Enter to use the latest normalized SQLite scene context without requesting a runtime export, log import, or scene diff.
- 22:51:22 EDT - Added a short GearBlocks chat `Diff` action that explicitly refreshes the runtime scene, computes the latest scene diff, and includes that diff in the prompt.
- 23:20:50 EDT - Changed the GearBlocks chat diff action to include the latest stored scene diff without requesting a new runtime export or parsing logs.
- 23:20:50 EDT - Changed GearBlocks chat input buttons to compact `G`, `D↑`, and `↑` labels in a shared action strip so controls reserve space instead of overlapping.

#### Fixed

- 00:00:07 EDT - Fixed GearBlocks chat context for repeated structural parts by adding parent construction group summaries and duplicate-safe construction/id/index references to runtime prompt context.
- 21:23:23 EDT - Fixed GearBlocks chat submission so prompts are persisted before prompt-time scene refresh and scene-refresh failures are passed to chat as context warnings instead of aborting the response.
- 21:33:47 EDT - Fixed the standalone game chat overlay layout so the message area fills expanded empty space while the screenshot summary and prompt composer stay pinned to the bottom.

#### Documentation

- 00:00:07 EDT - Documented parent construction groups as part of GearBlocks semantic runtime context and troubleshooting for repeated part IDs.
- 00:59:03 EDT - Documented the user-tested GearBlocks player character height as 20 units / 20 blocks / 200 cm for human-scale build design.
- 01:49:27 EDT - Documented the GearBlocks prompt-time full-scene export workflow that replaces passive scene-delta monitoring.
- 02:10:56 EDT - Documented the Path of Exile 2 current-build setting stored in `obj_game_setting`.
- 21:56:15 EDT - Documented normalized GearBlocks runtime export storage, `def_gearblocks_part`, and latest-scene runtime part instances.
- 22:07:42 EDT - Documented GearBlocks metadata, attachment, setting, and output/control channel definition tables.
- 22:23:44 EDT - Documented the GearBlocks DB-backed chat scene-context path and deferred the optional derived scene-facts cache.
- 22:51:22 EDT - Documented that normal GearBlocks chat sends use DB scene context and the `Diff` action is the explicit scene-refresh/diff path.
- 23:20:50 EDT - Documented that the `D↑` chat action includes the latest stored scene diff and manual scene refresh is responsible for computing a fresh diff.

#### Validation

- 00:01:27 EDT - Validated GearBlocks parent construction group prompt context with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, and `git diff --check`.
- 00:59:52 EDT - Validated GearBlocks player-character height prompt context with `npm run build`, `npm run cargo:build`, and `git diff --check`.
- 01:51:29 EDT - Validated GearBlocks prompt-time rich export sync with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, `git diff --check`, and installed-script delta-monitor checks.
- 02:15:07 EDT - Validated the Path of Exile 2 current-build setting and Builds display with `npm run build`, `npm run cargo:build`, and `npm run cargo:test`.
- 21:23:23 EDT - Validated GearBlocks chat submission hardening with `npm run build`, `npm run cargo:build`, and `npm run cargo:test`.
- 21:33:47 EDT - Validated the standalone game chat overlay layout fix with `npm run build`.
- 21:56:15 EDT - Validated normalized GearBlocks runtime export storage with `npm run cargo:build`, `npm run build`, `npm run cargo:test`, and `git diff --check`.
- 21:58:50 EDT - Verified the local SQLite cleanup left zero raw runtime export payload rows, retained 1,465 runtime export manifest rows, backfilled 55 latest runtime part instance rows, and reduced `overlay-forge.sqlite3` to 49,303,552 bytes.
- 22:07:42 EDT - Validated GearBlocks metadata definition tables with `cargo fmt --manifest-path src-tauri/Cargo.toml`, `npm run build`, `npm run cargo:test`, `npm run cargo:build`, and `git diff --check`.
- 22:23:44 EDT - Validated GearBlocks DB-backed chat scene context with `cargo fmt --manifest-path src-tauri/Cargo.toml`, `npm run cargo:build`, `npm run build`, `npm run cargo:test`, `npm run cargo:clippy`, and `git diff --check`.
- 22:51:22 EDT - Validated GearBlocks chat diff gating with `cargo fmt --manifest-path src-tauri/Cargo.toml`, `npm run cargo:build`, `npm run build`, `npm run cargo:test`, and `git diff --check`.
- 23:20:50 EDT - Validated GearBlocks stored-diff chat sends and compact chat controls with `cargo fmt --manifest-path src-tauri/Cargo.toml`, `npm run cargo:build`, `npm run build`, `npm run cargo:test`, and `git diff --check`.
- 23:29:13 EDT - Validated all uncommitted Overlay Forge work with `cargo fmt --manifest-path src-tauri\Cargo.toml`, `npm run build`, `npm run cargo:build`, `npm run cargo:test`, `npm run cargo:clippy`, and `git diff --check`.

### 2026-06-25

#### Fixed

- 23:37:43 EDT - Fixed GearBlocks runtime log imports after `Player.log` rotation so completed full-scene exports near the beginning of a replacement log are recovered instead of being skipped by the incremental tail-read limit.

#### Documentation

- 23:37:43 EDT - Documented GearBlocks runtime export recovery behavior for successful in-game exports that were missed after log rotation.

#### Validation

- 23:38:54 EDT - Validated GearBlocks runtime log rotation recovery with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, and `git diff --check`.

### 2026-06-24

#### Changed

- 19:26:50 EDT - Expanded GearBlocks runtime export and chat context so build-guide reasoning can use paint/material details, attachment and link-node types, tweakables, resizable settings, controllable state, engine relationships, and per-part coordinates from the latest export or scene delta.

#### Documentation

- 19:26:50 EDT - Documented the GearBlocks API surfaces that support build-guide context and clarified which live runtime values are included for chat.

#### Validation

- 19:27:56 EDT - Validated GearBlocks build-guide runtime detail exports with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, and `git diff --check`.

## 0.9.0 - 2026-06-24

### 2026-06-24

#### Changed

- 19:00:46 EDT - Changed project version metadata to `0.9.0` for the stable build-guide release cut.
- 18:23:14 EDT - Associated GearBlocks chat context with the active/latest build guide and changed generated build guides to include glossary and relative-placement instructions.
- 14:52:37 EDT - Tightened the GearBlocks Builder script window with compact numeric fields, small Back/Snap buttons, top-row builder toggles, and a smaller default Builder window size.
- 13:44:03 EDT - Added an explicit GearBlocks API screen import that indexes the official Doxygen API docs into the local normalized API catalog.
- 13:05:09 EDT - Changed standalone overlay scrollbars, prompt/message borders, and build-guide section outlines to use the same focus-aware transparency contract as standalone window backgrounds.
- 12:52:35 EDT - Refactored backend overlay window lifecycle handling into a Rust window domain module with `WindowKind`, composed config structs, and `WindowManager`.
- 12:52:35 EDT - Changed SQLite connection locking to return a repository error instead of panicking on a poisoned database mutex.
- 12:52:35 EDT - Centralized repeated frontend unknown-error formatting and screenshot timestamp label helpers under shared utility modules.
- 12:52:35 EDT - Added root `npm` validation scripts for backend build, backend tests, Clippy, and combined frontend/backend checks.

#### Fixed

- 16:46:30 EDT - Fixed Ctrl+Shift+G build-guide overlay hiding by routing visibility checks and hides through native-aware window manager fallbacks.
- 16:31:46 EDT - Fixed GearBlocks Builder script button and checkbox text disappearing by removing compact font property writes from script controls.
- 13:23:54 EDT - Fixed build-guide standalone overlay focus detection by adding the build-guide window to the default Tauri capability scope so it can read its own focused state.
- 13:21:21 EDT - Fixed standalone overlay focus styling so a build-guide window only becomes opaque when that build-guide window itself has focus, not when chat or the main Overlay Forge window has focus.

#### Documentation

- 13:33:39 EDT - Tightened Codex reasoning preflight rules to explicitly stop before any tool use or context gathering when Low reasoning should escalate to Medium, and documented the observed Low-to-Medium enforcement failure.
- 12:52:35 EDT - Updated architecture and validation rules with shared utility guidance, high-arity typed-parameter guidance, Clippy review expectations, and large-module cleanup guardrails.
- 12:52:35 EDT - Added high-arity repository/command refactors and large backend module splitting to deferred architecture cleanup.

#### Validation

- 19:03:00 EDT - Validated the `0.9.0` stable build-guide release cut with `npm run build`, `npm run cargo:build`, `npm run cargo:test`, and `git diff --check`.
- 12:53:33 EDT - Validated architecture cleanup with `npm run check`, `npm run cargo:test`, `npm run cargo:clippy`, and `git diff --check`; Clippy now reports only documented high-arity refactor warnings.

## 0.8.0 - 2026-06-24

### 2026-06-24

#### Added

- 09:52:14 EDT - Added GearBlocks chat-to-build-guide generation so a chat draft or latest user message can produce a Markdown guide, save it under app data, and import it into the Build Guides list automatically.

#### Changed

- 10:21:59 EDT - Changed chat and build-guide overlay title bars to remain pinned and draggable while removing the chat overlay side controls.
- 10:42:42 EDT - Changed standalone overlay windows to use shared focus-aware opacity so unfocused chat and build-guide windows are twice as transparent as their focused state.
- 10:46:28 EDT - Changed standalone overlay unfocused opacity to be barely visible while the game has focus.
- 10:50:38 EDT - Changed standalone overlay focus dimming to use CSS background transparency so chat and build-guide text stays fully opaque while the game has focus.
- 10:55:45 EDT - Added a shared `standalone-overlay-window` class so chat, build guides, and future standalone overlays use the same focused and unfocused background transparency contract.
- 11:09:07 EDT - Changed standalone overlay focus detection to follow whether any Overlay Forge window is focused and route chat and build-guide backgrounds through shared standalone window variables.
- 11:14:12 EDT - Changed standalone overlay focus detection to use the OS foreground window instead of Tauri's app-local focused window state.
- 11:26:47 EDT - Changed Tauri standalone overlay windows to use transparent window backing and full native opacity so CSS background alpha can reveal the game while text remains opaque.
- 11:34:09 EDT - Changed standalone overlay transparency to default to the near-transparent state and only switch opaque when Overlay Forge foreground focus is positively identified.
- 11:49:17 EDT - Changed the root HTML background fallback to transparent so standalone overlay window transparency is not blocked by the document backing layer.
- 12:17:37 EDT - Changed project version metadata to `0.8.0` for the stable build cut.

#### Fixed

- 10:31:23 EDT - Fixed the chat overlay layout so the pinned title bar no longer pushes the prompt input below the visible window area.
- 10:55:45 EDT - Fixed standalone overlay transparency regressions so chat no longer stays fully opaque and build guides no longer fall back to native low-opacity text.
- 11:09:07 EDT - Fixed standalone window transparency state so chat and build-guide overlays share the same near-transparent game-focus background behavior.
- 11:14:12 EDT - Fixed standalone overlays staying opaque while GearBlocks has focus by comparing the actual Windows foreground window against Overlay Forge windows.
- 11:26:47 EDT - Fixed standalone overlays appearing fully opaque in-game by enabling transparent Tauri window surfaces and removing native low-opacity restores from standalone windows.
- 11:34:09 EDT - Fixed stale foreground detection by returning the foreground Overlay Forge window label and ignoring stale current-standalone foreground results when the standalone webview is not focused.
- 11:49:17 EDT - Fixed the remaining opaque standalone overlay backing layer caused by `index.html` forcing `html`, `body`, and `#root` to a solid background color.

#### Documentation

- 09:52:14 EDT - Documented the GearBlocks chat-generated build guide workflow.
- 10:56:45 EDT - Added a design notes document for recording future design thoughts without creating implementation commitments.
- 11:04:29 EDT - Updated reasoning model selection rules so Codex stops only when the current setting is too low for the task or unnecessarily High / Very High for Low / Medium work.
- 11:49:17 EDT - Added a known issues document and recorded the deferred Codex reasoning escalation enforcement issue.
- 12:14:48 EDT - Updated Codex and architecture rules with abstraction-first implementation guidance, stack-appropriate Rust/TypeScript patterns, and first-class window domain requirements.

#### Validation

- 09:52:14 EDT - Validated GearBlocks chat-to-build-guide generation with `npm run build`, `cargo check`, `cargo build`, and `git diff --check`.
- 10:22:24 EDT - Validated overlay titlebar and scrollbar updates with `npm run build` and `git diff --check`.
- 10:31:23 EDT - Validated the chat overlay height fix with `npm run build`.
- 10:42:42 EDT - Validated standalone overlay focus-opacity handling with `npm run build`.
- 10:46:28 EDT - Validated the lowered unfocused standalone overlay opacity with `npm run build`.
- 10:50:38 EDT - Validated CSS-based standalone overlay focus dimming with `npm run build`.
- 10:55:45 EDT - Validated the shared standalone overlay class and transparency regression fix with `npm run build`.
- 11:09:07 EDT - Validated global standalone overlay focus-state handling with `npm run build`.
- 11:14:12 EDT - Validated OS foreground based standalone overlay focus handling with `npm run build` and `cargo check`.
- 11:26:47 EDT - Validated transparent standalone window backing and native opacity cleanup with `npm run build` and `cargo check`.
- 11:34:09 EDT - Validated safe-default standalone transparency and foreground label handling with `npm run build` and `cargo check`.
- 11:49:17 EDT - Validated root HTML transparency and known-issue documentation with `npm run build` and `git diff --check`.
- 12:15:10 EDT - Validated architecture-rule documentation updates with `git diff --check -- AGENTS.md docs/ARCHITECTURE.md CHANGELOG.md`.
- 12:18:57 EDT - Validated the `0.8.0` stable build cut with `npm run build`, `cargo build`, and `git diff --check`.

### 2026-06-23

#### Changed

- 00:30:00 EDT - Changed GearBlocks chat so in-game marker prompting and marker action buttons are disabled while the marker feature is paused.
- 00:30:00 EDT - Changed GearBlocks runtime coordinate context to support spatial reasoning without asking chat to emit marker blocks.
- 00:47:51 EDT - Changed GearBlocks runtime prompt context to include user-defined friendly names for exact part instances when those aliases are imported from the in-game script.
- 23:06:16 EDT - Changed the GearBlocks build-guide overlay to support three local text sizes with Ctrl+Shift+mousewheel.

#### Fixed

- 22:33:00 EDT - Fixed the GearBlocks Build Guides view so it no longer collides with the Path of Exile 2 Builds section and added a Ctrl+Shift+G fallback that opens the Build Guides panel when no guide overlay is active.
- 22:47:43 EDT - Fixed the GearBlocks build-guide overlay so it loads the selected imported guide reliably, removes the redundant titlebar buttons, and uses the guide title box as the window drag handle.
- 22:53:40 EDT - Fixed the GearBlocks build-guide overlay selection handoff by storing the clicked guide ID before opening the separate overlay window and removing the duplicate empty-state title text.
- 23:06:16 EDT - Fixed GearBlocks build-guide Markdown cleanup so table separators, horizontal rules, and fenced code markers are filtered from parts, steps, and section text.

#### Added

- 00:47:51 EDT - Added a GearBlocks script `Names` section that emits targeted or pivot-part friendly name aliases into `Player.log`.
- 00:47:51 EDT - Added SQLite persistence for GearBlocks runtime part aliases keyed by physical part instance.
- 22:08:09 EDT - Added GearBlocks Markdown build guide import, normalized build-guide persistence, and an independent narrow build-guide overlay window with persisted bounds.

#### Documentation

- 00:30:00 EDT - Documented GearBlocks markers, BepInEx plugin status UI, and GearLib plugin work as backlog items until the marker feature is explicitly resumed.
- 00:47:51 EDT - Documented the GearBlocks friendly part naming workflow and runtime alias table.
- 22:08:09 EDT - Documented the GearBlocks build-guide overlay workflow and SQLite build-guide tables.

#### Validation

- 00:30:58 EDT - Validated the GearBlocks marker unwiring with `npm run build`, `cargo build`, and `git diff --check`.
- 00:48:56 EDT - Validated GearBlocks friendly part names with `npm run build`, `cargo check`, `cargo build`, `git diff --check`, and installed-script marker checks.
- 22:09:34 EDT - Validated the GearBlocks build-guide overlay with `npm run build`, `cargo check`, `cargo build`, and `git diff --check`.

### 2026-06-22

#### Documentation

- 22:12:09 EDT - Reworked README, changelog, and repository Markdown structure around direct Codex use in VS Code.
- 22:12:09 EDT - Added semantic versioning rules so version numbers change for meaningful release scope rather than each work session.

## 0.7.0 - 2026-06-22

Version section for the Path of Exile 2 game module work.

### 2026-06-22

#### Added

- 21:23:27 EDT - Added a seeded Path of Exile 2 game module scaffold with Home, Chats, Builds, Skill Tree, Items, Skill Gems, Support Gems, Loot Filter, and Trade sections.

#### Changed

- 21:23:27 EDT - Changed project version metadata to `0.7.0`.

#### Documentation

- 21:23:27 EDT - Documented the Path of Exile 2 game module scaffold and updated the active version reference to `0.7.0`.

#### Validation

- 21:27:10 EDT - Validated the Path of Exile 2 game module scaffold with `npm run build`, `cargo check`, `cargo test`, and `git diff --check`.

## 0.6.1 - 2026-06-21

Version section for the SQLite naming normalization and scheduler-backed persistence migration.

### 2026-06-22

#### Changed

- 00:06:33 EDT - Changed GearBlocks chat-send runtime importing to reconcile the full `Player.log` and `Player-prev.log` after cursor-based diff imports so missed completed exports are persisted before prompt context is assembled.
- 00:06:33 EDT - Changed GearBlocks runtime prompt context to include the exact latest export ID and exported timestamp used by chat.
- 00:18:24 EDT - Changed GearBlocks chat submission to avoid triggering a full in-game scene export and instead only import/reconcile completed `Player.log` additions before prompt context is assembled.
- 00:35:49 EDT - Changed the GearBlocks Lua script to emit compact scene-delta log records for added, changed, and removed parts after a full scene export baseline.
- 01:18:15 EDT - Changed the `npm run tauri:dev` workflow to write a PowerShell transcript log for each dev session under `logs\tauri-dev`.
- 01:24:28 EDT - Changed the Tauri dev logging wrapper to redirect the full `tauri dev` output to a session log and mirror new log lines back to the visible terminal.
- 01:36:26 EDT - Changed the GearBlocks BepInEx marker plugin template to include the Unity IMGUI reference used for screen-space marker crosshairs and labels.

#### Fixed

- 00:35:49 EDT - Fixed GearBlocks chat context missing copied parts after the last full export by importing scene deltas from `Player.log` and applying them as synthetic `sceneDeltaPatch` runtime snapshots before prompt context is assembled.
- 00:48:08 EDT - Fixed GearBlocks Chats shortcut freezes by keeping the passive runtime import monitor cursor-only, seeding missing monitor cursors at the log tail, and reserving full-log reconciliation for explicit refresh/import actions.
- 00:59:31 EDT - Fixed the remaining first-open GearBlocks Chats freeze by removing the chat-view runtime import polling loop, capping stale runtime log catch-up reads, filtering player-character scene deltas, and quieting the Lua delta monitor so player animation and world-position drift are not logged as scene edits.
- 01:09:43 EDT - Fixed intermittent chat input lag by removing the dedicated chat overlay's GearBlocks runtime import polling loop and the main app's 500ms pending-shortcut polling fallback.
- 01:13:20 EDT - Fixed the debug restart helper so automated Overlay Forge restarts launch the visible app window instead of starting the process hidden.
- 01:36:26 EDT - Fixed GearBlocks marker visibility by adding a screen-space Unity crosshair and label over spawned marker world positions in addition to the runtime scene marker objects.

#### Known Issues

- 01:48:22 EDT - GearBlocks marker commands are reaching the BepInEx plugin, but visual markers are still not appearing in-game; marker rendering work is paused while in-game chat usage is prioritized.

#### Documentation

- 00:35:49 EDT - Documented GearBlocks baseline export plus scene-delta prompt context behavior in the runtime exporter and data model docs.
- 01:12:02 EDT - Documented that Overlay Forge restarts should be automated with the repo stop/start scripts when safe, while GearBlocks and other stateful user apps still require explicit user action or warning.
- 01:16:34 EDT - Documented that automated Overlay Forge restarts during development should prefer the visible `npm run tauri:dev` workflow so both Vite and Tauri are running.
- 01:18:15 EDT - Documented the Tauri dev-session terminal log location and latest-log pointer file.
- 01:36:26 EDT - Documented the GearBlocks marker plugin's Unity IMGUI reference requirement and screen-space marker behavior.

#### Validation

- 00:06:33 EDT - Validated GearBlocks chat-send runtime reconciliation with `cargo check`, `cargo test`, `npm run build`, and `git diff --check`.
- 00:18:24 EDT - Validated diff-only GearBlocks chat submission importing with `cargo check`, `npm run build`, and `git diff --check`.
- 00:35:49 EDT - Validated GearBlocks scene-delta importing with `cargo check`, `cargo test`, `npm run build`, and `git diff --check`; regenerated the installed GearBlocks script with the new delta monitor.
- 00:48:08 EDT - Validated the GearBlocks passive import freeze fix with `cargo check`, `cargo test`, `npm run build`, and `git diff --check`.
- 00:59:31 EDT - Validated the GearBlocks chat-view polling and scene-delta spam fix with `cargo check`, `cargo test`, `npm run build`, and `git diff --check`; regenerated the installed GearBlocks script with the quieter delta monitor.
- 01:09:43 EDT - Validated the chat input lag fix with `npm run build`, `cargo check`, and `git diff --check`.
- 01:13:20 EDT - Validated the visible Overlay Forge restart by stopping the hidden debug process, rebuilding, starting a visible debug process, and confirming PID `8072`.
- 01:16:34 EDT - Validated the corrected dev restart by stopping the raw debug executable, launching `npm run tauri:dev` in a visible PowerShell session, and confirming Node/Vite plus `overlay-forge.exe` child processes.
- 01:18:15 EDT - Validated the dev terminal logging wrapper with PowerShell parser syntax validation, package script inspection, and `git diff --check`.
- 01:24:28 EDT - Validated the corrected dev terminal logging wrapper by launching `npm run tauri:dev`, confirming Vite/Tauri output in `logs\tauri-dev\latest.txt`, and confirming the `overlay-forge.exe` dev process.
- 01:36:26 EDT - Validated the screen-space GearBlocks marker plugin update with `dotnet build` and installed the rebuilt BepInEx plugin DLL into the local GearBlocks install.

### 2026-06-21

#### Added

- 20:07:26 EDT - Added normalized `def_game`, `obj_game`, and `obj_game_setting` persistence so static game definitions, local game rows, and deep per-game settings do not require table-per-game schemas.
- 21:06:34 EDT - Added a source-only GearBlocks BepInEx/GearLib plugin template folder with local reference guidance and ignored workspace conventions.
- 22:11:56 EDT - Added a direct Overlay Forge GearBlocks BepInEx plugin template with a file-backed command channel and temporary center-raycast marker command.
- 22:47:46 EDT - Added a general GearBlocks chat marker capability where assistant responses can include user-approved `overlay-forge-markers` JSON plans that Overlay Forge sends to the BepInEx plugin as temporary world-coordinate marker commands.

#### Changed

- 19:56:38 EDT - Changed project version metadata to `0.6.1`.
- 20:07:26 EDT - Changed SQLite initialization to non-destructively rename legacy tables into the `obj_`, `def_`, and `n2n_` naming convention and add `schema_json` plus `modified_at` metadata columns.
- 22:47:46 EDT - Changed GearBlocks runtime prompt context to include marker guidance and functional-part world coordinates so chat can point at connection points without using custom parts.
- 23:38:51 EDT - Changed GearBlocks runtime part indexing to store first-class world and local coordinates for every exported part and backfill existing rows from stored runtime JSON.
- 23:47:57 EDT - Changed GearBlocks marker commands and the BepInEx plugin template to use larger default markers with runtime Unity sphere objects plus thicker crosshair lines.

#### Fixed

- 20:15:11 EDT - Fixed partially migrated SQLite databases by copying legacy rows into normalized tables and dropping copied legacy duplicates so normalized unique indexes can be recreated for `ON CONFLICT` upserts.
- 22:23:52 EDT - Fixed the direct GearBlocks BepInEx plugin command parser to avoid Newtonsoft's IL2CPP generic deserialize path and remove the unsupported custom command parameter warning.
- 23:47:57 EDT - Fixed chat-authored GearBlocks markers being too small and line-only to reliably see in the Unity scene.

#### Documentation

- 20:07:26 EDT - Documented the 0.6.1 SQLite naming normalization, game definition model, and normalized-table project rules.
- 21:06:34 EDT - Documented GearLib as a third-party user-installed dependency and linked the new BepInEx template guidance from project docs.
- 22:11:56 EDT - Documented the direct GearBlocks BepInEx plugin path, runtime marker command folder, supported commands, and install location.
- 22:47:46 EDT - Documented chat-authored marker blocks, world-coordinate marker commands, and the user-approved marker dispatch workflow.
- 23:15:00 EDT - Documented that one `npm run tauri:dev` run hit a Rust `STATUS_ACCESS_VIOLATION` and required exiting GearBlocks before continuing BepInEx plugin development.
- 23:38:51 EDT - Documented GearBlocks runtime part world/local coordinate columns and marker coordinate context for structural-only parts.
- 23:47:57 EDT - Documented the larger GearBlocks marker size and runtime Unity object marker behavior.
- 23:55:22 EDT - Documented that restart, relaunch, and reload requirements must be shown as bold red user-facing warnings.

#### Validation

- 20:09:58 EDT - Validated the 0.6.1 database migration with `cargo test`, `cargo check`, `npm run build`, and `git diff --check`.
- 20:15:30 EDT - Validated the partial SQLite migration repair with `cargo test`, `cargo check`, `npm run build`, `git diff --check`, and a live startup check against the app-data database.
- 21:08:49 EDT - Validated the GearBlocks BepInEx/GearLib template scaffold with .NET SDK and BepInEx template checks plus `git diff --check`.
- 22:11:56 EDT - Validated the direct GearBlocks BepInEx plugin template by building the ignored working copy with `dotnet build` and installing the compiled DLL into the local GearBlocks BepInEx plugins folder.
- 22:47:46 EDT - Validated the chat marker capability with `npm run build`, `cargo check`, and `dotnet build`; live DLL replacement is pending until GearBlocks releases the loaded plugin file.
- 23:38:51 EDT - Validated runtime coordinate indexing with `cargo test`, `cargo check`, `npm run build`, and `git diff --check`.
- 23:47:57 EDT - Validated visible GearBlocks marker updates with `dotnet build`, `cargo check`, `npm run build`, and `git diff --check`; installing the rebuilt DLL is pending because GearBlocks has the current plugin DLL locked.
- 23:54:33 EDT - Installed the rebuilt visible-marker GearBlocks BepInEx plugin DLL after GearBlocks released the loaded file lock.

## 0.6.0 - 2026-06-21

Version section for work starting on 2026-06-21 after the completed `0.5.0` GearBlocks scene-context workflow session.

### 2026-06-21

#### Added

- 15:37:18 EDT - Added a local Smoking Cessation module with SQLite cigarette event tracking, a configurable record-cigarette keybind, Nicoderm Step 1 patch marker, and day/week/month/year charts.
- 19:44:22 EDT - Added a local scheduler framework with `def_scheduler_type`, `obj_scheduler`, and `obj_scheduler_run` tables, safe Rust-handler dispatch, run history, and a seeded Smoking Cessation export refresh job.

#### Changed

- 12:09:22 EDT - Changed project version metadata to `0.6.0`.
- 12:30:17 EDT - Changed GearBlocks script integration so scene export, BuilderToolExt helpers, and WeldTool controls share one resizable Overlay Forge script window with clickable section navigation.
- 12:49:09 EDT - Changed the GearBlocks script window navigation to start on a compact vertical home menu, replace content per tool view, and expose a top Back button for returning home.
- 14:06:17 EDT - Changed GearBlocks scene export UI feedback to show export progress, success, and part count in the Scene view while preserving window position across section changes.
- 14:22:08 EDT - Changed GearBlocks script window positioning so the initial home window opens centered before section navigation starts remembering moved positions.
- 14:28:28 EDT - Changed GearBlocks section navigation to avoid reapplying window alignment after initial load so moved script windows no longer jump to the top-left corner.
- 14:51:50 EDT - Changed GearBlocks runtime context importing so manual script exports are indexed from `Player.log` by a passive monitor and before chat responses, and changed Ctrl+Shift+C to toggle the GearBlocks chat overlay window.
- 14:53:46 EDT - Changed GearBlocks runtime log importing to reconcile completed full-log exports newer than the database latest when the incremental cursor has already advanced past them.
- 16:07:40 EDT - Changed game chat overlay placement so each chat persists its last window coordinates in SQLite and restores them across app restarts.
- 16:42:40 EDT - Changed Ctrl+Shift+C chat overlay cycling so selected chats are focused from game context and hidden only when the chat overlay is already foreground.
- 17:21:53 EDT - Changed GearBlocks chat context and rules to use the developer-confirmed scale of 1 GearBlocks unit = 10 cm and avoid imperial-distance build advice unless requested.
- 17:41:21 EDT - Added a GearBlocks Home status skeleton for detecting user-installed BepInEx and GearLib third-party dependencies without bundling or installing them.
- 18:21:15 EDT - Changed the GearBlocks BepInEx status check to read local BepInEx logs and report installed version, install correctness, and chainloader activation.
- 18:46:40 EDT - Changed the Smoking Cessation record/delete workflows to maintain a ChatGPT-readable Markdown export of patch status, cigarette counts, and event history.
- 18:54:36 EDT - Changed the Smoking Cessation module to track current cigarette inventory, decrement it when recording cigarettes, graph recent minutes-between-cigarettes spacing, and estimate run-out time.
- 19:16:24 EDT - Changed module headers to remove the global shortcut label from Cessation and other module views.
- 19:44:22 EDT - Changed the Smoking Cessation predicted run-out display to refresh on a one-minute UI clock while the scheduler keeps the ChatGPT export fresh in the background.

#### Fixed

- 15:44:33 EDT - Fixed the Ctrl+Shift+C chat overlay shortcut so it does not re-show the main Overlay Forge window when an active game chat context is already selected.
- 16:14:26 EDT - Fixed Ctrl+Shift+C so it toggles the active chat overlay directly from the backend even when the main Overlay Forge window is hidden.
- 18:56:56 EDT - Fixed the Smoking Cessation minutes-between-cigarettes graph so it stays clipped within its card and no longer overlaps the history panel.
- 19:01:52 EDT - Fixed the Smoking Cessation dashboard layout so the rate graph keeps its full height and pushes content into vertical scrolling instead of shrinking at the bottom.

#### Documentation

- Added project reasoning model selection rules that default work to Medium Reasoning and define High / Very High escalation criteria.
- Added a reasoning escalation gate requiring Codex to stop and ask the user to switch VS Code/Codex reasoning settings before High or Very High tasks.
- Added a reasoning calibration rule requiring Codex to flag after Medium Reasoning tasks when Low Reasoning would likely have been sufficient.
- Added the forward SQLite table naming convention for new `obj_`, `def_`, `o2o_`, and `n2n_` tables plus scheduler safety rules.

## 0.5.0 - 2026-06-20

Version section for GearBlocks scene-context workflow work starting on 2026-06-20 after the completed `0.4.0` documentation rules session.

### 2026-06-20

#### Changed

- Changed the GearBlocks Lua exporter workflow so the default export path is the full live scene instead of a targeted construction.
- Removed the GearBlocks targeted export button binding from the installed exporter UI.
- Added the backend/runtime plumbing needed to fingerprint GearBlocks scene context changes after new `Player.log` exporter chunks appear.
- Added explicit `Refresh Scene Context` controls to GearBlocks Chat and Parts so scene-specific chat context can be updated after running `Export Scene`.
- Changed GearBlocks runtime export import to use per-log SQLite cursors so explicit refresh reads only new `Player.log` / `Player-prev.log` additions when possible.
- Added a compact runtime scene diff summary between the latest and previous scene exports and included it in GearBlocks chat prompt context.
- 18:45:48 EDT - Changed chat prompt keyboard submission so pressing Enter on a blank line submits the prompt.
- 18:55:37 EDT - Changed GearBlocks tool access by adding an Overlay Forge Tools view, installer, no-window script channel, and whitelisted BuilderToolExt / WeldTool actions.
- 20:37:52 EDT - Changed GearBlocks scene context refresh so it requests a fresh in-game scene export before importing new `Player.log` context.

#### Fixed

- Disabled GearBlocks runtime context polling from the React chat entry path so opening GearBlocks Chats does not synchronously parse and index full-scene `Player.log` exports.
- Changed GearBlocks chat send context to import new `Player.log` additions through the runtime cursor before using the latest indexed runtime scene snapshot.

## 0.4.0 - 2026-06-17

Version section for work starting on 2026-06-17 after the completed `0.3.0` session.

### 2026-06-18

#### Documentation

- Clarified versioning so version metadata changes only when a meaningful version is intentionally cut.
- Converted the project rules into a root `AGENTS.md` instruction file and kept `AGENTS.md` as a compatibility pointer.

### 2026-06-17

#### Changed

- Set Overlay Forge version metadata from `0.3.0` to `0.4.0` for a new capability group.

## 0.3.0 - 2026-06-16

Version section for work started on 2026-06-16. Related changes that continued into the early AM hours are retained in this `0.3.0` section.

### 2026-06-16

#### Added

- Added normalized GearBlocks runtime indexes for part API attributes, discovered `value` fields, properties, and attachments so repeated exports update searchable rows instead of relying only on each part's full JSON blob.
- Added canonical GearBlocks API catalog tables for documented construction namespace types, members, and parameters, plus a runtime part/member channel that maps observed API availability back to canonical member IDs.
- Expanded the canonical GearBlocks API catalog seed to include documented construction namespace classes and enum values, including Lua constant names where documented.
- Added a backend command and TypeScript service payload for browsing the indexed GearBlocks API catalog types, members, parameters, and enum values.
- Added a GearBlocks API tab for browsing indexed API types, members, method parameters, and enum values from the Gaming workspace.
- Added a GearBlocks runtime part API member detail query and changed the part detail view to show canonical API member availability from the indexed part/member channel when available.

#### Changed

- Set Overlay Forge version metadata from `0.2.0` to `0.3.0` for a new capability group.
- Marked 2026-06-16 work under the `0.3.0` changelog section, including related early-AM rollover changes.
- Added project rules for cutting a new semantic version only when a meaningful version boundary is intentionally cut.

#### Fixed

- Reduced GearBlocks exporter payload bloat by keeping cached known API indexes limited to top-level part availability metadata and removing the remaining behaviour reference value from `apiAttributes`.
- Changed the GearBlocks exporter log payload to emit part API availability metadata once in an `apiAttributeCatalog`, with parts referencing compact `apiAttributeKey` values that Overlay Forge expands during import.

### 2026-06-17

#### Changed

- Renamed the GearBlocks runtime log action to `Refresh Runtime Log` so the workflow is clear: export the current in-game build state, then refresh Overlay Forge's indexed runtime context without rebuilding the whole reference catalog.
- Restored GearBlocks saved construction refresh for chat context by decoding the latest modified `construction.bytes` before building the prompt, including saved-file part additions/removals alongside runtime export context.

#### Documentation

- Documented the GearBlocks runtime refresh workflow for syncing current build changes into chat context after an explicit in-game export.
- Documented that saved construction refresh reflects removals after the build is saved, while runtime log refresh remains the source for live runtime metadata.

## Earlier development notes

### 2026-06-14

#### Fixed

- Fixed simple Gaming chat overlay screenshot context feedback so the overlay always shows whether the current prompt has screenshots attached after captures or cleared context.
- Changed Gaming chat screenshot shortcut requests to use a monotonic nonce instead of `Date.now()` so rapid repeated capture requests cannot be missed.
- Fixed overlay shortcut flicker by making React the single owner of show/hide decisions after hotkeys report the pre-shortcut window visibility.
- Changed `Ctrl+Shift+C` into a contextual Gaming chat focus key: it opens the game chat list when no chat is selected, focuses the selected simple chat prompt from game context, and returns focus to the remembered game window from chat context without hiding the chat overlay.

#### Validation

- Validated with `npm run build`, `cargo check`, and `git diff --check`.

### 2026-06-13

#### Added

- Added `Ctrl+Shift+C` as a global shortcut to open or refocus the simplified Gaming chat overlay for the currently selected existing game chat.
- Added a Settings keybind editor with configurable key1/key2/key3 shortcut cells for global app functions.
- Added SQLite-backed keybind persistence and live global shortcut re-registration.
- Added a simple Gaming chat overlay capture button that reuses the working game screenshot capture flow and automatically attaches the saved screenshot to the current prompt.
- Added `Capture Screenshot For Gaming Chat` as a configurable keybind function in Settings.
- Added mouse button support for configurable keybinds, including `Mouse4`, `Mouse5`, and modifier combinations such as `Ctrl+Mouse4`.
- Added Windows native opacity control for the simple Gaming chat overlay.
- Added GearBlocks Home controls for setting game-scoped Save Location and Alternate Data Location folders through a native directory picker.
- Added persisted `game_data_locations` records for game-scoped local data folders.
- Added a GearBlocks Construction Decoder on the selected-game Home screen for local `construction.bytes` files.
- Added raw DEFLATE + BSON decoding for GearBlocks construction saves, including composite, part, asset GUID, attachment, link, and decoded JSON summaries.
- Added a GearBlocks Lua construction exporter installer that writes an Overlay Forge script mod for runtime construction metadata export.
- Added the `OverlayForgeConstructionExporter` script mod template with targeted-construction and all-loaded-constructions JSON export actions.
- Added automatic GearBlocks chat context generation from the latest runtime construction export, including structural aggregation and functional-system purpose inference.

#### Changed

- Made the left navigation pane scroll independently with a compact slider-only scrollbar so smaller overlay window sizes can still access all navigation items.
- Changed the Settings panel to use the same compact slider-only scrollbar styling as the left navigation pane.
- Changed keybind editing so `key1`, `key2`, and `key3` represent the ordered parts of one shortcut, such as `Ctrl`, `Shift`, `Space`.
- Changed Settings keybind capture so mouse clicks can be assigned from the same keybind prompt.
- Changed Gaming chat Enter-submit behavior from a trailing backslash to two trailing spaces before pressing Enter.
- Changed the simple Gaming chat overlay to use a smoky translucent treatment inspired by GearBlocks' in-game control panels.
- Replaced the transparent-window experiment with simple-chat native window opacity so WebView2's black backing still renders translucently over the game.
- Reapplied simple-chat native opacity before showing the hidden chat overlay so `Ctrl+Shift+C` reopen does not return as opaque black.
- Removed the titlebar minimize button so Overlay Forge is not minimized to the taskbar from the app controls.
- Removed the simple chat overlay move and resize buttons; the left rail now drags the overlay, and resizing remains handled by window edges/corners.
- Changed overlay window dragging to use manual positioning on Windows so the main overlay and simple chat overlay can be placed tight against screen borders without triggering Windows auto-snap.
- Changed the simple chat overlay close button to hide the overlay window instead of flashing back to the full Overlay Forge shell.
- Changed `Ctrl+Shift+C` so it opens the current game's Chats page when no game chat is currently selected.
- Made Gaming chat overlay shortcut requests durable so `Ctrl+Shift+C` still routes correctly when Overlay Forge is hidden or waking from focus.

#### Fixed

- Removed the simple Gaming chat overlay selection step; chat capture now takes a full game screenshot for fast repeated mouse-bound captures.
- Fixed Gaming chat screenshot shortcuts so they no longer focus Overlay Forge before capture, preserving the foreground game target.
- Separated simple chat overlay shortcut behavior from the main Overlay Forge toggle: `Ctrl+Shift+C` toggles the simple chat overlay, while `Ctrl+Shift+Space` restores the main shell.
- Fixed shortcut state handling so `Ctrl+Shift+C` sees the current simple chat overlay state and `Ctrl+Shift+Space` is not double-triggered by key repeat.
- Fixed `Ctrl+Shift+C` reopening a hidden simple chat overlay and immediately hiding it again by preserving the window visibility state from before the shortcut was handled.
- Fixed `Ctrl+Shift+Space` main-shell toggling so React decides whether to hide the main shell or switch out of simple chat mode using the window visibility state from before the shortcut was handled.
- Added a compact screenshot attachment indicator inside the simple Gaming chat overlay prompt area.
- Fixed GearBlocks Lua exporter installation so script mods always install under GearBlocks' standard `AppData\LocalLow` `ScriptMods` folder instead of deriving the script path from configured data locations.
- Fixed the GearBlocks Lua exporter path for GearBlocks' blocked `io.open` sandbox by falling back to marked `Player.log` JSON chunks and adding an Overlay Forge runtime-log importer.

#### Documentation

- Documented the Gaming chat overlay shortcut in README and project context.
- Documented Settings as the place to configure Overlay Forge keybinds.
- Documented game data-location persistence in the data model and architecture notes.
- Documented the GearBlocks construction decoder, local save format discovery, and runtime API boundary.
- Documented the GearBlocks Lua exporter install path, export directory behavior, and in-game validation boundary.
- Documented `%USERPROFILE%\AppData\LocalLow\SmashHammer Games\GearBlocks\` as GearBlocks' default user data location and the source for default subpaths.
- Documented the GearBlocks runtime construction understanding model used for chat context.

#### Validation

- Marked the 2026-06-13 Overlay Forge, Gaming chat overlay, screenshot capture, keybind, and window behavior changes as implemented, successful, and validated.
- Validated with `npm run build`, `cargo build`, and runtime confirmation that simple chat translucency renders correctly and screenshots transmit correctly.
- Validated the GearBlocks data-location implementation with `npm run build` and `cargo build`.
- Validated the GearBlocks construction decoder implementation with `npm run build` and `cargo build`.
- Validated the GearBlocks Lua exporter installer and command wiring with `npm run build` and `cargo check`; `cargo build` was blocked by Windows denying replacement of the locked `target\debug\overlay-forge.exe`.
- Validated the GearBlocks runtime-log importer with `npm run build`, `cargo check`, and `git diff --check`.
- Validated the GearBlocks construction understanding context with `npm run build`, `cargo check`, and `git diff --check`.

### 2026-06-06

#### Documentation

- Added project rules requiring future changelog entries to be grouped by change date.
- Added `AGENTS.md` to document the daily changelog tracking convention.
- Added `docs/GAMING_SCREENSHOT_VALIDATION.md` to document Gaming Screenshot Capture as complete, passed, and successful.
- Added `docs/GEARBLOCKS_PARTS_CATALOG.md` as a shareable ChatGPT reference for GearBlocks categories and cataloged parts.
- Updated README, project plan, architecture, data model, and project docs with the validated screenshot capture status.

#### Added

- Added a top-level Gaming section with add/remove controls for game workspace sections.
- Added the initial GearBlocks game section.
- Added expandable Gaming child rows in the left navigation for game sections.
- Added persisted SQLite tables for games, game catalog objects, game catalog references, and game screenshot file-path metadata.
- Added Tauri commands and frontend services for listing, creating, and deleting persisted games.
- Added selected-game toolbar buttons for screenshot capture, object creation, and reference creation.
- Documented the internal game-engine PNG screenshot workflow for GearBlocks-compatible captures.
- Wired the Capture Screenshot button to create a capture manifest JSON and unique PNG path under gitignored `game-screenshots/`.
- Changed Capture Screenshot to test Windows GDI foreground-window capture while hiding Overlay Forge before saving the PNG.
- Added a scrollable selected-game content area with a collapsible Screenshots thumbnail section showing capture date/time.
- Replaced the screenshot success alert with a temporary floating `Successful` bubble.
- Added a right-click screenshot context menu with visual test actions and a delete action.
- Added screenshot deletion that removes the saved PNG, capture manifest JSON, and screenshot database row.
- Changed the selected-game toolbar's second action to `Parts`.
- Added a GearBlocks parts catalog import that upserts recognizable parts from the screenshot set into `game_catalog_objects`.
- Added a selected-game Parts chart showing category icon, thumbnail source, part name, and practical physics-use description.
- Doubled the Parts chart text size and widened chart rows/columns to support the larger typography.
- Replaced Parts chart category text indicators with a filter button row that uses cropped GearBlocks category icons from the source screenshots.
- Rebuilt GearBlocks Parts filters around all 21 left-panel part categories in source screenshot order, including selectable categories with no cataloged rows yet.
- Changed selected game sections to open a blank main pane without Gaming or game-title labels.
- Removed the selected-game blank pane border so no top separator line appears.

#### Fixed

- Enabled Tauri asset loading for the `game-screenshots/` folder so saved screenshots can render as in-app thumbnails.
- Filtered missing screenshot files out of the preview list so manually deleted captures do not leave broken thumbnail cards.

#### Validation

- Documented Gaming Screenshot Capture as complete, passed, and successful after validating capture, saved files, thumbnail previews, and screenshot delete cleanup.

### Milestone Status

- Milestone 0 - Overlay Shell Validation is complete, passed, and successful.
- The Milestone 0 scratchpad component is complete and passed.
- Scratchpad content saves to SQLite and restores between app sessions.
- Milestone 1 - Calendar, To-do, Notes, and Scratchpad Expansion is complete, passed, and successful.
- Current user-validated project baseline is Milestone 13.
- Milestone 2 - Local Projects component is complete, passed, and successful.
- Milestone 3 - OpenAI Planning Chat component is complete, passed, and successful.
- Milestone 4 - GitHub Integration is complete, passed, and successful.
- Milestone 5 - Controlled YouTube Component is complete, passed, and successful.
- Milestone 6 - Project Workspace Chat is complete, passed, and successful.
- Milestone 7 - Project Workspace Layout Refinement is complete, passed, and successful.
- Milestone 8 - Projects Navigation Tree Actions is complete, passed, and successful.
- Milestone 9 - Manual Context Attachments is complete, passed, and successful.
- Milestone 10 - Prompt Preview is complete, passed, and successful.
- Milestone 11 - Implementation Request Drafts is complete, passed, and successful.
- Milestone 12 - Project Markdown Context is complete, passed, and successful.
- Milestone 13 - Project Workspace UI Consolidation is complete, passed, and successful.
- Milestone 13 refinement moves conversation attached context and local Markdown implementation request drafts into a collapsible right-hand chat pane.
- Milestone 13 refinement changes the project row `...` Chat action to `New Chat`, which opens a new-conversation area instead of auto-selecting an existing chat.

### Added

- Created the initial Tauri v2 desktop application scaffold.
- Added React + TypeScript frontend structure.
- Added Rust backend command structure for Tauri.
- Added a dark always-on-top overlay shell.
- Added `Ctrl+Shift+Space` global hotkey registration to toggle the overlay.
- Added a component host with an initial scratchpad component.
- Added SQLite initialization through the Rust backend.
- Added persisted scratchpad storage in SQLite.
- Added automatic scratchpad restoration across app restarts.
- Added a custom draggable titlebar for the borderless overlay window.
- Added custom minimize, maximize/restore, and hide overlay controls.
- Added edge and corner resize handles for adjusting the overlay size and shape.
- Added root documentation for Milestone 0, architecture, project plan, and implementation requests.
- Added `docs/PROJECT_OVERVIEW.md` as the manual repository context file.
- Added Scratchpad, Tasks, Notes, and Calendar component navigation.
- Added SQLite `tasks`, `notes`, and `calendar_events` tables.
- Added Tauri CRUD commands for tasks, notes, and calendar events.
- Added Tasks component with create, select, edit, delete, deadline, body, list, and restart restore support.
- Added Notes component with create, select, edit, delete, list, and restart restore support.
- Added Calendar component with create, edit, delete, list, and restart restore support.
- Added `docs/DATA_MODEL.md` for the current SQLite schema.
- Added Projects component navigation.
- Added SQLite `projects` table.
- Added Tauri CRUD commands for local projects.
- Added Projects component with create, select, read-only view, edit, delete, list, status, and restart restore support.
- Added Planning Chat component navigation.
- Added SQLite `planning_conversations` and `planning_messages` tables.
- Added Tauri planning chat commands for conversation listing, creation, deletion, message listing, and backend message sending.
- Added a backend OpenAI Responses API integration using `OPENAI_API_KEY`.
- Added Planning Chat project selection, conversation list, new conversation action, message history, message input, loading state, and readable error display.
- Added SQLite `project_github_repositories` table initialization for project-scoped GitHub repository linkage and metadata/status.
- Added Rust/Tauri GitHub integration commands for getting, saving, deleting, and fetching project repository metadata.
- Added backend-only GitHub metadata fetch behavior using `GITHUB_TOKEN`.
- Added frontend GitHub project-link UI inside the Projects component.
- Added readable missing-token, invalid repository full-name, and GitHub request error handling.
- Added YouTube component navigation.
- Added SQLite `youtube_references` table initialization for local YouTube reference persistence.
- Added Rust/Tauri YouTube reference commands for list, get, create, update, delete, and external open.
- Added frontend YouTube reference CRUD UI with create, selected read-only view, edit, delete, list, and optional user-entered metadata.
- Added YouTube URL validation for common watch, short link, and shorts URL forms.
- Added external-open behavior for saved YouTube URLs through the system browser.
- Added Project workspace sections for Overview, GitHub, and Chat.
- Added project-scoped Chat inside the selected project workspace.
- Added a required conversation title field before creating a project workspace chat conversation.
- Added a refined selected-project workspace header in Projects.
- Added Overview, GitHub, Chat, and References workspace sections.
- Added a minimal References section with project-local context category summaries.
- Added the Projects navigation tree pattern in the left navigation shell.
- Added an expandable Projects module row.
- Added saved project child rows under Projects.
- Added a compact Projects `+` creation action.
- Added compact project row `...` edit/delete actions.
- Added manual context attachment support for project chat conversations.
- Added SQLite `planning_conversation_context` table initialization for conversation-scoped context attachment links.
- Added backend commands for listing, adding, and removing planning conversation context attachments.
- Added a frontend Attached Context area inside project Chat.
- Added support for attaching project, GitHub repository, note, task, calendar event, YouTube reference, and scratchpad context.
- Added automatic GitHub repository context attachment for selected project chat conversations when a repository is linked in the GitHub section.
- Added Prompt Preview action in project workspace Chat.
- Added backend prompt preview command that assembles local preview data without calling OpenAI.
- Added display of selected project, selected conversation, draft message, and attached context in Prompt Preview.
- Added display of assembled prompt preview.
- Added implementation request draft generation from selected project chat conversations.
- Added SQLite `obj_implementation_request_draft` table initialization for local implementation request draft persistence.
- Added backend commands for implementation request draft creation, listing, retrieval, and deletion.
- Added frontend `Draft Implementation Request` action in project workspace Chat.
- Added read-only Implementation Request Drafts panel with saved draft list and generated Markdown content display.
- Added generated Markdown draft structure with project, conversation source, goal, relevant context, implementation instructions, validation checklist, deferred items, and notes.
- Added attached context inclusion for project chat sends, including linked GitHub repository metadata when available.
- Added project-level local Markdown context configuration for selected projects.
- Added SQLite `project_markdown_context` table initialization for per-project local Markdown context roots.
- Added backend commands for getting, saving, clearing, and loading project Markdown context.
- Added safe local Markdown loading from configured project roots, including `README.md`, `CHANGELOG.md`, `docs/*.md`, `docs/*.md`, and explicit Markdown references found in `README.md`.
- Added readable warnings for missing, unreadable, unsafe, skipped, and truncated Markdown files.
- Added Project Markdown context display in selected-project Chat.
- Added project Markdown context inclusion for Prompt Preview, project chat sends, and implementation request draft generation.
- Added planning conversation child rows under project rows in the left navigation hierarchy.
- Added compact chat markers for conversation rows.
- Added direct conversation-row navigation into the focused project chat surface.
- Added project row `...` menu routing for Overview, Chat, References, Edit, and Delete.
- Added a focused chat surface that removes redundant Projects, Active Workspace, tab, and Planning Chat headings.
- Added Project Edit as the consolidated surface for project details, GitHub repository linkage, and project Markdown context configuration.

### Changed

- Configured the app bundle identifier as `com.overlayforge.desktop`.
- Configured the Windows app icon for Tauri bundling.
- Updated the implementation request with current validation status and manual checks.
- Fixed custom window controls so titlebar drag handling no longer intercepts button clicks.
- Added explicit Tauri window permissions for minimize, hide, maximize, drag, and resize commands.
- Updated project documentation for Milestone 1 implementation status.
- Changed global hotkey registration so a taken hotkey logs a warning instead of preventing app startup.
- Changed Tasks to use list selection plus edit mode instead of main-list checkboxes and delete buttons.
- Added task body and deadline support with non-destructive SQLite column migration.
- Changed Notes empty state so editor fields and save/delete controls are hidden until a note exists.
- Changed active Delete buttons to use the same enabled visual treatment as Save.
- Changed Calendar date/time inputs to open native controls when clicking anywhere in the field.
- Changed Calendar start date/time updates to automatically adjust end date/time.
- Changed Calendar Delete visibility so it appears only for selected existing events.
- Changed Tasks and Calendar to match Notes empty-state behavior by hiding editor controls until New or item selection.
- Added UI consistency rules for organizer component empty states, edit modes, destructive actions, and enabled button styling.
- Changed startup behavior so the overlay starts hidden in the background and is shown with the global hotkey.
- Added a shutdown titlebar control that exits the app process.
- Added an explicit Edit button for selected existing tasks.
- Added explicit Edit buttons for selected existing notes and calendar events.
- Documented the Windows WebView2 shutdown class-unregister log as deferred cleanup.
- Clarified milestone numbering in project docs so Milestone 2 is not confused with the second item in the roadmap.
- Updated project documentation for Milestone 2 validation success.
- Updated project documentation for Milestone 3 validation success.
- Updated project documentation for Milestone 4 validation success.
- Updated project documentation for Milestone 5 validation success.
- Updated project documentation for Milestone 6 validation success.
- Changed Planning Chat access so project-scoped chat is reached through Projects instead of standalone navigation during the workspace migration.
- Updated project documentation for Milestone 7 validation success.
- Confirmed selected project context remains stable across Overview, GitHub, Chat, and References.
- Preserved existing GitHub repository linkage behavior inside the selected project workspace.
- Preserved existing project-scoped chat behavior inside the selected project workspace.
- Implemented the Projects navigation tree pattern with module-level `+` and item-level `...` actions.
- Confirmed selected project workspace behavior is preserved.
- Confirmed existing project-scoped chat behavior is preserved.
- Confirmed existing GitHub behavior is preserved.
- Confirmed attachment removal deletes only the attachment link and does not delete source records.
- Confirmed existing project-scoped chat behavior is preserved after adding manual context attachments.
- Confirmed linked GitHub repository metadata only needs to be defined once per project before it appears in project chat Attached Context.
- Confirmed Prompt Preview does not send to OpenAI.
- Clarified attached context is included in Prompt Preview only; actual OpenAI sends remain unchanged in Milestone 10.
- Confirmed implementation request drafts persist locally in SQLite.
- Confirmed implementation request draft deletion removes only the selected draft and does not delete source conversations, messages, or context records.
- Confirmed linked GitHub repository metadata is resolved from the selected project for implementation request drafts, prompt previews, and project chat sends.
- Confirmed export, full editor workflows, and direct Codex automation remain deferred beyond Milestone 11.
- Confirmed project Markdown context is project-scoped, local-first, and not stored as per-conversation manual attachments.
- Confirmed conversation manual attachments remain an additional context layer after project Markdown context.
- Confirmed GitHub file APIs, broad repository indexing, draft export, and direct Codex automation remain deferred beyond Milestone 12.
- Confirmed that Milestone 12 is complete, passed, and successful after the Milestone 13 UI consolidation pass.
- Clarified that Milestone 13 should preserve conversation-scoped manual attachment data semantics while moving attachment controls out of the primary chat surface.
- Added the Milestone 13 right-hand pane for conversation attached context and local Markdown implementation request drafts.
- Added a `New Chat` project action that starts on an empty new-conversation area.
- Preserved left-navigation conversation child-row selection as the only path for opening existing chats directly.
- Confirmed Milestone 13 did not require schema changes.
- Confirmed conversation manual attachments remain conversation-scoped after UI consolidation.
- Synced `docs/DATA_MODEL.md` to mark the Milestone 12 data model as complete and revalidated after Milestone 13.

### Validation

- Passed Milestone 0 overlay shell validation.
- Passed Milestone 0 scratchpad component validation.
- Verified `npm install` completes successfully.
- Verified frontend build with `npm run build`.
- Verified Rust development compile with `cargo build`.
- Verified production Tauri build and Windows bundles with `npm run tauri:build`.
- Verified production Tauri build after the window-control click fix.
- Verified the compiled app launches briefly.
- Verified SQLite database creation at `%APPDATA%\com.overlayforge.desktop\overlay-forge.sqlite3`.
- User manually verified scratchpad persistence between app sessions.
- Verified frontend build after Milestone 1 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 1 implementation with `cargo build`.
- Verified production Tauri build after Milestone 1 implementation with `npm run tauri:build`.
- Verified rebuilt release app starts against the existing app-data SQLite database.
- User completed remaining Milestone 1 validation and reported it finished.
- Verified frontend build after Milestone 2 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 2 implementation with `cargo build`.
- Verified production Tauri build after Milestone 2 implementation with `npm run tauri:build`.
- Verified rebuilt release app starts hidden in the background after Milestone 2 implementation.
- Fixed Projects status dropdown option readability.
- User manually validated Milestone 2 successfully.
- Verified `npm install` completes successfully after Milestone 3 implementation.
- Verified frontend build after Milestone 3 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 3 implementation with `cargo build`.
- User manually validated Milestone 3 successfully.
- Verified `npm install` completes successfully after Milestone 4 implementation.
- Verified frontend build after Milestone 4 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 4 implementation with `cargo build`.
- Verified development launch after Milestone 4 implementation with `npm run tauri:dev` outside the sandbox so the app could write the app-data SQLite database.
- User manually validated Milestone 4 successfully.
- Verified `npm install` completes successfully after Milestone 5 implementation.
- Verified frontend build after Milestone 5 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 5 implementation with `cargo build`.
- Verified development launch after Milestone 5 implementation with `npm run tauri:dev` outside the sandbox; the app process started and was stopped after the validation timeout.
- User manually validated Milestone 5 successfully.
- Verified frontend build after Milestone 6 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 6 implementation with `cargo build`.
- User manually validated Milestone 6 successfully.
- Verified frontend build after Milestone 7 implementation with `npm run build`.
- Verified `npm install` completes successfully after Milestone 7 implementation.
- Verified Rust backend compile after Milestone 7 implementation with `cargo build`.
- Verified development launch after Milestone 7 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- User manually validated Milestone 7 successfully.
- Verified `npm install` completes successfully after Milestone 8 implementation.
- Verified frontend build after Milestone 8 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 8 implementation with `cargo build`.
- Verified development launch after Milestone 8 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- User manually validated Milestone 8 successfully.
- Verified `npm install` completes successfully after Milestone 9 implementation.
- Verified frontend build after Milestone 9 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 9 implementation with `cargo build`.
- Verified development launch after Milestone 9 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- User manually validated Milestone 9 successfully.
- Verified `npm install` completes successfully after Milestone 10 implementation.
- Verified frontend build after Milestone 10 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 10 implementation with `cargo build`.
- Verified development launch after Milestone 10 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- Manual validation for Milestone 10 is complete, passed, and successful.
- Verified `npm install` completes successfully after Milestone 11 implementation.
- Verified frontend build after Milestone 11 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 11 implementation with `cargo build`.
- Verified development launch after Milestone 11 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- Manual validation for Milestone 11 is complete, passed, and successful.
- Verified `npm install` completes successfully after Milestone 12 implementation.
- Verified frontend build after Milestone 12 implementation with `npm run build`.
- Verified Rust backend compile after Milestone 12 implementation with `cargo build`.
- Verified development launch after Milestone 12 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- Manual validation for Milestone 12 is complete, passed, and successful.
- Verified frontend build after Milestone 13 implementation with `npm run build`.
- Verified `npm install` completes successfully after Milestone 13 implementation.
- Verified Rust backend compile after Milestone 13 implementation with `cargo build`.
- Verified development launch after Milestone 13 implementation with `npm run tauri:dev`; the app process started and was stopped after the validation timeout.
- Manual validation for Milestone 13 is complete, passed, and successful.
