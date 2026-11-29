# Validation

## Current build policy — 2026-09-08 (#27)

Owner instruction: ordinary PR/local validation and CI must not build application executables or installers. Use frontend checks, Rust formatting/checks/tests and Clippy, plus audit/whitespace checks. Earlier native-build results below are historical evidence, not instructions to repeat builds. Only an explicitly requested release build may produce the Windows application executable or installer. Release workflow is manual-only; no tag-push build trigger. Test harness compilation remains necessary and allowed for Rust tests.

## Owner acceptance and merge authorization — 2026-09-08

The owner reports that every item on the current manual-validation list succeeded, including catalog sync, the current compact per-pack odds view, details open/close behavior, account login, saved credentials across restarts and Delete PII. This is owner-reported native acceptance, distinct from synthetic tests and agent-observed public HTTP. No repeat acceptance is requested. Earlier pending statements below are historical checkpoints superseded by this report for the currently implemented workflows. Superseded UI layouts/native-only initial-login prompts are not claimed as separately validated.

The owner explicitly authorized merging ready work on 2026-09-08. PRs #15, #17, #19, #21, #23 and #26 form the implementation stack; each requires passing Windows Validate before merge. Solo-maintainer self-review is documented in each PR. Branch protection was rechecked and still returns HTTP 403 on the private repository plan, so these gates are enforced procedurally.

Owned-card collection ingestion and front/back image indexing are not implemented or accepted. Issue #14 remains open for that work; the owner will provide a new HAR with collection API traffic. The complete UI revamp remains deferred in #24. No release/tag is authorized by this merge request.

## e-Pack catalog implementation (#14)

Local automated validation: 33 Rust tests pass, with two opt-in live tests ignored by default; 13 frontend tests pass. Required format/version checks, TypeScript/Vite build, npm high-severity audit (zero findings), Clippy with warnings denied and locked native debug build pass. Coverage includes migration/restore, price history/idempotency, pagination, partial failures, cancellation, cookie scope/expiry, HTML escaping, uncertain odds, native authentication sequencing and credential-free IPC. Numeric URL paths are excluded from print-run parsing.

Agent-observed public HTTP behavior: the new Rust client enumerated and fetched all 80 currently listed hockey products, with zero request/schema errors and Odds metadata for all 80. It used an in-memory database, no account session, no browser automation and no owner inventory. The opt-in observation is not a CI dependency:

```powershell
Set-Location C:\Dev\Repos\hockey-card-companion\src-tauri
cargo test --locked epack::tests::live_public_catalog_observation -- --ignored --nocapture
```

New native window/prompt behavior and authenticated access have **not** been observed. The owner's existing release process was left running and untouched. No verification app/server was started; browser discovery found no connected browser. The matching HAR was located and inspected for structure, enabling experimental native login. Captured secrets were not reused. Live login/User/Load validation awaits fresh interactive credentials. Collection traffic is absent and no Box EV subsystem exists, so owned-card/front-back sync and EV integration remain incomplete.

Manual acceptance of the new UI (not yet owner-validated): close the existing release app first because this project enforces a single instance, then run:

```powershell
Set-Location C:\Dev\Repos\hockey-card-companion
npm run desktop
```

1. Open Upper Deck products and sync. Expect progress, saved hockey products, prices explicitly labeled by currency and visible odds review status.
2. Open Details & odds. Expect provider text, escaped raw HTML, unresolved entries and price history. Store products must not appear as owned cards.
3. Repeat default sync. Expect cached detail counts within 24 hours. Force full or individual refresh should fetch details; identical data must not duplicate price history.
4. Cancel a full sync. Expect cancellation after the current bounded request, with completed products retained. Relaunch and verify catalog/history persistence.
5. Use Data & backup and follow the documented restore workflow if testing recovery. Migration creates a pre-v2 backup; never overwrite the only backup.
6. Sign in to e-Pack through the Windows dialog using fresh credentials; complete two-factor authentication if requested. Expect authenticated status only after User/Load verification. Verify session should refresh the timestamp; Clear app session should show signed out. Login success does not yet import owned cards.

Close the development window and press Ctrl+C in the launch terminal to stop the app/server on port 1447.

## Odds review counts correction (#16)

The owner reported `Odds parsed 2934 · Odds requiring review 4014` from the previous native sync. These were statement counts: version 1 included provider prose in review and did not inherit explicit list scope. This report validates the original symptom, not acceptance of the fix.

Local Windows checks: 37 Rust tests pass (two opt-in live tests ignored), 14 frontend tests pass, formatting/type/build/version checks, Clippy with warnings denied, native debug build and diff whitespace checks pass; npm audit reports zero vulnerabilities. Regression coverage includes recognized source notes versus uncertain odds, paragraph-scope provenance/conflicts/boundaries, and stale-parser refresh with retained snapshots and unchanged price history.

Agent-observed public HTTP on 2026-09-07 using parser v2: 80 products discovered/fetched, zero errors, 4,641 parsed odds statements, 692 statements needing review, 599 other source-text entries, and zero products missing odds metadata. The opt-in public catalog test passed using an in-memory database and no account session. Counts can change with provider content. Segmentation also changed, so the old and new totals are not a one-for-one reclassification.

Native UI and owner acceptance of this correction remain unvalidated. No app/server was started for this verification. To validate the changed Rust code, close the running development app and stop its launch terminal with Ctrl+C, then relaunch:

```powershell
Set-Location C:\Dev\Repos\hockey-card-companion
npm run desktop
```

1. Open Upper Deck products and run the default sync. Existing version-1 snapshots should be fetched even within 24 hours. Expect distinct parsed/review/source-text counts and an explanation that these count statements in fetched products.
2. Open Details & odds. Expect Parser 2, source notes under **Other source text (excluded from odds review)**, and uncertain odds still in the table. For a ratio with inherited scope, expand **From paragraph introduction** to inspect the exact source. Full provider text and raw HTML remain available.
3. Repeat default sync. Expect cached products and no new fetched-statement counts. Unchanged sealed prices should not gain duplicate history entries. Previous run results retain their original counts.

Close the development window and press Ctrl+C in its launch terminal when finished to stop the app and server on port 1447. Authentication and collection testing are outside this correction.

## Product details visibility correction (#18, 2026-09-08)

Owner report: Details & odds appears to do nothing. Code inspection found the detail section renders after the 25-row catalog page without scrolling/focus or pending feedback. This is an identified visibility defect; the owner's exact native failure has not been reproduced by the agent.

The button now shows loading feedback in its row, focuses and scrolls to loaded details, and displays request failures beside the button. Closing returns focus to the opener. A request sequence prevents late responses from replacing a newer product selection. No provider, parser, schema or persistence changes.

Local checks pass: 17 frontend tests, type/build/version/format checks, zero audit vulnerabilities, Rust formatting, 37 Rust tests (two opt-in live tests ignored), Clippy with warnings denied, native debug build and diff whitespace check. New UI regressions cover focus/scroll/close, pending state, nearby failure/retry availability and out-of-order responses. DOM tests verify scroll/focus calls; native viewport behavior and owner acceptance remain pending.

Manual validation: if the development app is already running it can pick up this frontend change. Otherwise run `npm run desktop` from `C:\Dev\Repos\hockey-card-companion`. Open Upper Deck products with a populated catalog, click **Details & odds** near the top of a full product page, and expect the detail heading/section to come into view. Click **Close product** and expect focus to return to its button. Try a different product and confirm its title and odds appear. No resync is needed. No verification app/server was started; close the development window and press Ctrl+C in its launch terminal to stop the app/server on port 1447 when finished.

## Compact official odds view (#20, 2026-09-08)

Supersedes the earlier detail-view acceptance steps for parser/source-text and price-history displays. Owner requested only listed insert pull odds; speculation belongs in a separate section, completely separate from market prices.

The detail section now displays Insert / Odds / Per, keeping positive provider ratios and original pack/box/case units. Unknown scope reads Not specified; no unit conversion or odds derived from guarantees/print runs. Provider evidence and price history remain stored, but descriptions, diagnostics, raw dumps and prices are not displayed here.

Local checks pass: 18 frontend tests, type/build/version/format checks, zero audit vulnerabilities, Rust formatting, 37 Rust tests (two opt-in ignored), Clippy with warnings denied, native debug build and whitespace checks. Tests cover all three units, unknown scope, non-ratio exclusion, empty state, safe text rendering and the existing focus/loading behavior. Native owner acceptance remains pending. No live provider re-fetch is needed for this frontend change.

Manual test: run `npm run desktop` from `C:\Dev\Repos\hockey-card-companion` if the development app is not already running. Click **Details & odds** for a saved product. Expect only its title, a short source label and Insert / Odds / Per table, with no price history, source dumps or parser diagnostics. Existing development sessions can receive the frontend update without resync. No app/server was started for verification; close the window and press Ctrl+C in the launch terminal to stop development processes on port 1447 when finished.

## Inline login, encrypted saving and Delete PII (#22, 2026-09-08)

Supersedes native-only username/password prompt acceptance. The owner authorized inline input, encrypted database storage and Delete PII in the account section. The narrow credential boundary exception is recorded in AGENTS.md and docs/SECURITY.md; saved plaintext never returns to React.

Automated Windows validation: 20 frontend tests cover masked input/default-off saving, password clearing, explicit opt-in, saved-login IPC without plaintext, unchecked deletion, Delete PII form clearing, and safe failure messages. Rust tests cover actual current-user DPAPI encryption/decryption, ciphertext-only database contents, tamper rejection, same-profile backup restore, forgetting without changing backups, Delete PII session/credential removal with inventory retention and busy protection, and v2-to-v3 backup preservation/idempotency. No real account credentials, account requests or private databases were used. Live login/OTP and owner acceptance remain unvalidated.

Restart the development app for the changed Rust backend: close its window and press Ctrl+C in its launch terminal, then run:

```powershell
Set-Location C:\Dev\Repos\hockey-card-companion
npm run desktop
```

1. Account session shows Email / username, masked Password and an unchecked storage checkbox (unless previously saved). Use the account email address. Sign in without saving; expect password clearing and a verified session only on success. Complete the native OTP prompt if requested.
2. Sign in with saving checked. After success, expect Sign in with saved credentials. Restart: session is signed out, saved login is available, and no saved password appears in the form. Click saved login and complete OTP if requested.
3. Uncheck storage: saved-login option disappears; current session remains. Saving again requires a successful sign-in with the checkbox enabled.
4. Click Delete PII: entered fields clear, saved-login option disappears, and app session becomes signed out. Restart and confirm saved login stays absent. Existing collection/catalog entries remain. Old backups are outside this button's deletion scope.
5. A failed login must not claim authentication or save new credentials. A failed deletion must show an error rather than a success notice. The app must not display submitted password text in errors.

Schema v3 makes a pre-v3 backup before migration. Do not launch the previous binary on the upgraded database; see DATA_MODEL.md for rollback/restore. Saved credentials in backups may require the original Windows profile. No verification app/server was started; stop your development app/server with window close and Ctrl+C when finished (port 1447).

## Per-pack presentation (#25, 2026-09-08)

Owner requested removal of Needs review and specified per-pack presentation for all listed odds. The UI now uses Insert / Chance per pack and retains existing ratio values. Original provider scope/uncertainty remains stored; no ratios are mathematically converted. Catalog review status and sync parser counters/prose are removed. This supersedes the prior pack/box/case detail labels and review-count UI acceptance.

Local checks: 20 frontend tests, format/type/version/build, zero audit vulnerabilities, Rust formatting, 40 Rust tests (two ignored), Clippy with warnings denied, native debug build and whitespace checks pass. UI coverage verifies no review labels/counters and unchanged ratios under the per-pack heading, including previously unknown scopes. Native owner acceptance remains pending.

Manual test: from `C:\Dev\Repos\hockey-card-companion`, run `npm run desktop` if needed. Open Upper Deck products and Details & odds: expect Insert / Chance per pack, no Needs review badges and no scope column. No resync is needed. A later sync shows product progress and errors only. No verification app/server was started; close the app and Ctrl+C its launch terminal to stop development processes on port 1447 when finished.

## Collection ingestion (#29, 2026-09-08)

New behavior beyond the owner's previously accepted workflows: automatic ViewCards pagination, account-scoped template/quantity persistence/history, front/back references and optional image cache. Prior collection-unavailable statements are historical.

Local validation: 24 UI tests and 47 Rust tests pass (four opt-in observations ignored), frontend type/build/version/format, Rust format/check/Clippy, audit and whitespace checks. The local HAR parsed in memory with 10 pages, 290 templates and 580 image URLs. A separate live read-only authenticated Rust test fetched 10 pages/290 templates/580 URLs and downloaded one card's front/back (two images). It used current saved credentials, never HAR tokens; the app DB was read-only and new test data stayed in memory. This proves the observed live endpoint/session contract, not native UI owner acceptance or that every image download succeeds.

No application executable/installer or native app/server was built/launched. Native UI acceptance waits for an explicitly requested build containing #29. Once that build is provided, launch from `C:\Dev\Repos\hockey-card-companion` using `.\src-tauri\target\release\hockey-card-companion.exe` (only if that is the newly requested build, not an old release). Sign in, open **e-Pack collection**, and Sync collection. Expect owned quantities and card details, front images and a back toggle without another collection request. Repeat sync: no duplicates; changed quantities update. Download images for offline use separately, then verify cached front/back views offline. Cancel metadata sync: previous collection remains; image failures leave metadata intact. Existing manual Collection totals stay separate. Close the app after testing. Do not run a native build as ordinary validation.

Schema-v4 backup/restore and image-blob restoration are covered with synthetic databases; owner recovery remains separate. UI redesign remains deferred in #24.

## Required automated gates

From `C:\Dev\Repos\hockey-card-companion`:

```powershell
npm ci
npm run check
npm audit --audit-level=high
git diff --check
```

From `C:\Dev\Repos\hockey-card-companion\src-tauri`:

```powershell
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets
```

Ordinary Windows CI runs the validation checks above, with no application executable/installer build. Rust tests compile their test harnesses as necessary. Only after an explicit owner request for a release build, run `npm run desktop:build` at root or manually dispatch release.yml from reviewed main for an existing immutable tag. Tag pushes do not build anything; the manually requested release workflow checks annotation, main ancestry, version and committed notes.

Rust fixtures cover migrations/newer-schema rejection, identity normalization, position constraints, idempotent imports and correction preservation, all-or-nothing validation, quoted/BOM CSV, currency-separated medians, asking-price exclusion, manual priority, evidence invalidation, cancellation/partial data, sold proceeds, backup/restore integrity and bounded pagination/search. Frontend tests cover decimal-cent parsing, unsafe amount rejection, explicit currency display and independent draft state. No live marketplace tests or credentials are used.

## Manual acceptance

Launch from `C:\Dev\Repos\hockey-card-companion` using `npm run desktop`, or run `src-tauri\target\release\hockey-card-companion.exe` after building. WebView2 is required.

1. Confirm the native window displays Collection, version and empty state. Add a synthetic card with required identity, then open it and edit location to COMC. Restart: the record and history should persist.
2. Import a private copy of the synthetic template. Preview counts should match; import again and expect one skipped record, no duplicate. Invalid quantities should block the entire batch.
3. Record two exact sold observations today for CAD 1.00 and CAD 3.00. Price Update should produce CAD 2.00 per copy. An asking observation must not change the median. A manual USD estimate should take priority without adding CAD and USD.
4. Exclude evidence, correct the variant, inspect history and verify outdated matches are invalidated. Record a sold whole-position amount and verify inventory value excludes it while realized proceeds show it.
5. Create a backup and follow docs/DATA_MODEL.md to restore a test collection. Verify cards and history. Stop the app after testing; keep real collection acceptance separate from synthetic tests.

## Evidence and limits

Local automated results and native inspection are recorded below. Owner validation of their real e-Pack collection is not yet performed. In-app browser tooling reported no connected browser; this is not a native runtime failure. Live marketplace synchronization, full account ingestion, signing/installers, advanced filtering/FTS and physical scanning are outside initial acceptance.

## Local evidence — 2026-09-07

- Node 24.18.0 / Rust 1.96.0 on Windows: frontend type/build/format/version checks pass, 8 frontend tests pass; npm audit reports zero vulnerabilities.
- Rust: 14 tests pass, Clippy with warnings denied passes; release executable builds successfully.
- Agent-observed native behavior using Windows accessibility automation: window and empty state render; manual synthetic card saves; two exact CAD sold observations (1.00 and 3.00) produce CAD 2.00 with low confidence; CSV preview/import works; repeating import reports one skipped record; backup creates a real SQLite file; close/relaunch retains both synthetic records and CAD 2.00 estimate.
- Native window screenshot inspected for layout. Browser tooling had no connected browser. Synthetic native data was removed from the application database path after testing and retained only as local ignored evidence. Temporary app processes were closed.
- Backup restore, invalidation, sold-total separation and transactional failure cases are automated backend checks, not owner validation. The owner's real e-Pack inventory and marketplace account workflows remain untested.

Follow-up work: #3 provider access, #4 large-collection ingestion/search, #5 distribution. These do not imply implemented live integrations.

The final native build also restored the synthetic backup into an empty app-data database path and successfully recalculated one priced and one missing-evidence position. The restored test database was removed from the active path afterward. Initial CI exposed Windows checkout line-ending drift; repository-wide LF attributes now keep fresh checkouts consistent with Prettier.

## Initial release CI

Implementation PR #6 passed the complete Windows validate workflow on commit 9214a32cedc3bc895e427048a260f64545273def before squash merge 3c8f71f. See https://github.com/robcross42/hockey-card-companion/actions/runs/34172054580. The release PR reruns the same gates, and annotated-tag CI rebuilds the release executable. Version 0.1.0-alpha.1 was provisional during implementation and is finalized unchanged for its first publication; no previous tag or published version exists.

## Annotated-tag recovery (#12)

Tag run 34173461320 failed before build because checkout fetched the correct annotated tag and then replaced only its local tag ref with the peeled event commit. Remote annotation 09076848c23d666271a50508985c7bc8e155e74c and target 422ecabed70ef43dfbe6ed64e6d5cb8f100fa1fa were verified through Git and GitHub API; the remote tag was never changed.

Local Git regression fixture reproduced that lightweight local ref, fetched the exact canonical tag back into the fixture, checked annotation/HEAD/main ancestry, and separately confirmed a lightweight tag is rejected. The recovery workflow adds manual dispatch for an existing immutable tag and explicitly enables tag-mode version checks. Application code, schema and release version are unchanged.

## Image-cache migration repair (#29, 2026-09-08)

Owner validation confirmed collection sync: 10 pages and 290 added templates. Image caching stopped at 69/580 with all 69 unavailable. Read-only schema inspection confirmed the development v4 database lacked `collection_images.max_age`, so image loads failed locally before HTTP. Schema v5 migrates both v4 variants with a pre-upgrade backup. A regression test preserves an existing card and cached image, verifies the backup and repeat initialization, then exercises a new cache write. No owner database was manually edited. Final repair checks passed: 48 Rust tests, 24 frontend tests, formatting, Rust check/Clippy, frontend checks, audit and whitespace. The migration fixture also verified that unnamed records appear with an empty search; its empty-query predicate was corrected.

Restart the development app from `C:\Dev\Repos\hockey-card-companion` with `npm run desktop` (stop the previous terminal process with Ctrl+C first). This compiles/runs development code; it is not a release build or installer. The startup migration should keep all 290 templates. Retry **Download images for offline use** and confirm available images accumulate; front/back display should work. No collection re-sync is needed. Owner image validation remains pending; full redesign remains deferred. No app/server was started by the agent for this repair.

## Free market research and search-list export (#31)

Search-list export and configured eBay Browse research have synthetic backend/UI coverage. Full native export/scan acceptance and live eBay API behavior are pending. No developer keys or paid access are available; no live eBay/COMC price validation is claimed. Exact setup/launch commands and expected results are in [market research](providers/MARKET_RESEARCH.md). No release build, installer, native app or server was started by the agent.

## Buy It Now refresh (#33)

Automated coverage includes full-account API request selection despite filters, no-key local import routing, card-click research reload, atomic validation, duplicate imports and preserved capture/shipping/source evidence. Exact native commands and CSV format are in [market research](providers/MARKET_RESEARCH.md#buy-it-now-refresh-and-saved-file-fallback-33). No live eBay access or new native owner acceptance is claimed. No schema change, release build or agent-started app/server.

## Collection navigation and pricing scope (#35)

Collection now opens imported e-Pack cards by default. Manual inventory and Manual pricing retain their separate local data and sold-evidence estimator. Their counters and recalculation control no longer appear on the e-Pack page; recalculation is disabled for an empty manual inventory. The blanket provider-unavailable panel was removed from manual pricing in favor of a direct link to collection Buy It Now research. No data migration or provider access change.

From `C:\Dev\Repos\hockey-card-companion`, restart with `npm run desktop`. Expect Collection to show the saved e-Pack card count and Refresh Buy It Now prices, not zero manual positions. Click a card for saved listing details. Manual inventory may still show zero if no manual cards exist, now explicitly labeled; Manual pricing links back to collection Buy It Now prices. Existing owner-validated collection data is retained; no re-sync is necessary. Automated UI tests cover these routes plus preserved manual card saving. No agent-started app/server or release build; native owner acceptance of this navigation correction is pending.

## Image zoom (#40)

From `C:\Dev\Repos\hockey-card-companion`, restart development with `npm run desktop`. In Collection, click a front or back image. Expect a large modal using that loaded side, Zoom in/out (100–300%), Fit image, and front/back switching. Scroll enlarged images to inspect detail. Close with Close image, Escape, or the backdrop; keyboard focus should return to the image button, with Tab contained while the native modal is open. Card names/Buy It Now prices still open price research. Cached images should work offline; unavailable/loading sides remain explicitly labeled. No collection re-sync is required.

The UI regression verifies dialog invocation, no extra image/metadata request when opening an already-loaded side, zoom/flip, dismissal and focus restoration with mocked browser dialog methods. Native WebView focus containment and visual layout remain owner acceptance, not an agent-observed native result. No app/server was started and no release executable/installer was built.
