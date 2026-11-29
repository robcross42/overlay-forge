# Changelog

All notable changes follow Semantic Versioning. Published tags are immutable.

## [Unreleased]

- Refresh Recently Added hockey cards from Brave and reapply the active market filters (#94).

- Add an embedded Hockey Cards workspace with top buttons for Inventory, Market, and Sales History. Market actions and new Brave observations open the corresponding history (#94).

- Accept a complete paginated Recent Sales observation and preserve repeated same-price rows across its pages (#94).

- Read paginated COMC Recent Sales tables and save catalog history even when reached through a graded listing. Keep listing provenance and distinct same-price rows without duplicating repeated captures (#94).

- Share Recent Sales parsing with the Brave card-page capture and refresh the selected card history when a new observation arrives (#94).

- Share Inventory Manager page parsing between saved HAR capture and the read-only Brave snapshot workflow (#94).

- Import read-only COMC Inventory Manager and Recent Sales captures from the browser. Extract card data locally, show partial inventory separately from complete snapshots, and reload sales by catalog ID. Keep one catalog identity per card while preserving distinct sales and item UIDs (#94).

- Add captured COMC market filtering and saved Recent Sales by catalog ID. Preserve source provenance and deduplicate repeated market observations (#94).

- Export a read-only COMC inventory query and React view for embedding in Overlay Forge. Combine title terms, year, sale status and USD asking-price filters against the latest complete snapshot (#94).

### Diagnostics (0.4.0-alpha.1)

- Add explicit read-only COMC collection scans, persistent owned-item USD baselines, separate asking/list prices, item-level changes/history, cancellation and interruption handling. Partial scans cannot replace complete baselines or imply sales/removals (#85).
- Automatically use native COMC USD pricing without a currency selector, preserve historical currencies, flag ambiguous legacy observations and suppress incompatible currency alerts (#56). Background public monitoring no longer opens or focuses a browser automatically.
- Add schema v10 with a consistent, non-overwriting pre-migration backup; preserve manual COMC/Authority holdings and histories. Update legacy migration fixtures for the added schema and refresh compatible frontend lockfile dependencies to clear required audit findings.
- Add bounded, rotating plain-text native HTTP diagnostics with `>>` outbound / `<<` inbound markers, correlated request IDs, UTC timestamps, status/timing metadata and allowlisted payload samples (#85).
- Record COMC browser navigation, page-load events and validated public listing samples separately from native HTTP traffic. Add Settings access to the log folder. Authentication bodies, cookies, tokens and full HTML remain excluded.

### Fixed

- Align the Tauri JavaScript API with the upgraded Rust runtime to remove the development-launch version mismatch (0.3.1-alpha.1, #74).

### Connected research catalogue (0.3.0-alpha.1)

- Connect shared subjects/aliases, product-scoped parallel variants and optional cross-product families to owned and research-only card identities (#72).
- Add catalogue browsing, ordered related comparisons, source association corrections, manual comparison evidence and explicit saving of existing search results without duplicating ownership or sale proceeds.
- Flag known print runs at or below a configurable threshold (default /25), plus explicitly marked parallels/families; keep asking prices, auction bids, reported sales and confirmed/owner sales labeled separately. No suggested prices are calculated.
- Backfill schema v9 through a consistent, non-overwriting pre-v9 backup; preserve original inventory, research, financial records and CSV formats. Adjust existing migration fixtures for the added schema without adding tests.
- Repair retained e-Pack test fixtures and assertions for current research commands, image/detail flows, structured product summaries and scoped odds; retain all existing scenarios and unblock required frontend validation (#69).

### COMC and Authority resale management (0.2.0-alpha.1)

- Replace the active collection with combined marketplace holdings, mapped/previewed CSV imports, manual entry and explicit missing-item reconciliation (#68).
- Record listings, offers, partial sales, charges, optional acquisition costs/groups, withdrawals, observed balances and dated manual CAD equivalents without inferring profit or available cash.
- Connect existing research without e-Pack login; preserve historical e-Pack data, original evidence and research identity revisions through schema v8 with a pre-migration backup.
- Update existing navigation and migration fixtures for the changed behavior; refresh the transitive source-map-js patch to resolve the high-severity dependency audit finding. Existing retained e-Pack frontend test drift is tracked separately in #69.

### Fixed

- Add completed-sale search links and explicit sale-price confirmation to the 90-day collection evidence view; archive the unavailable sold-API probe while retaining manual research (#3).

- Keep empty eBay auction responses intact during bid-price normalization so collection refresh does not stop with a response-changed error (#24).

- Open imported e-Pack cards under Collection by default; scope manual counters and saved-sale recalculation to Manual inventory/Manual pricing, with a clear route to Buy It Now research (#35).

- Upgrade both development versions of the e-Pack image-cache schema without losing imported cards; repair image downloads failing before HTTP because `max_age` was missing (#29).
- Include unnamed e-Pack records when the collection search is empty (#29).

### Changed

- Document API-verification handoff, actual live-validation gaps, pending UI/login work, and the feature PR merge order (#38).

- Replace application builds in ordinary CI/PR validation with Rust checks; make release builds manual-only and require explicit owner authorization (#27).

### Added

- Pack/box/case stock and prices, official product summaries with scoped odds, and full-catalog transferable-card value comparisons with separate currencies, chase costs and incomplete-evidence handling (#63).

- Compact collection list/image views, scoped eBay fixed-price and auction research with candidate reviews and manual sold evidence, browser-backed COMC monitoring/imports, and persistent price-limit watches with Windows alerts; backed-up schema-v7 migration (#24).

- Settings for saving, replacing, and removing eBay production keys in current-user Windows Credential Manager, with saved keys used by the existing Browse adapter (#54).

- Click collection card images to open a large modal viewer with 100–300% zoom, front/back switching, and Close/Escape/backdrop dismissal; card names retain price research (#40).

- Full-collection Refresh Buy It Now prices action, explicit saved-listing CSV fallback before API approval, and card-click access to captured prices/currencies/shipping. Imports retain original capture dates and are atomic/idempotent (#33).

- Download filtered owned-card marketplace search phrases as plain text across all pages; configurable free eBay Browse asking-price research with cancellation and saved per-card history. Sold-based estimates remain unavailable without verified evidence (#31).

- Authenticated e-Pack collection sync with defensive pagination, account-scoped template quantities/history, missing-record retention and front/back URL ingestion (#29).
- Compact e-Pack collection cards with flip controls and separate optional offline image caching; additive schema-v4 migration with pre-upgrade backup (#29).

- Inline e-Pack email/password sign-in, opt-in Windows-encrypted credentials in SQLite, saved sign-in and Delete PII for account login data/session; schema-v3 migration with pre-upgrade backup (#22).

- Native e-Pack hockey catalog with full/stale/individual refresh, bounded HTTPS, cancellation and persistent errors (#14).
- Product metadata, explicit-currency sealed-price history, raw snapshots and conservative official-odds review, with additive schema-v2 migration and pre-migration backup (#14).
- Experimental native Windows sign-in, two-factor handling, memory-only sessions, verification and logout; no credentials in React or persistent storage. Current account workflows were manually validated by the owner on 2026-09-08 (#14, #22).
- Provider fixtures and documentation. Owned-card collection/images and Box EV remain unavailable pending collection evidence/subsystems (#14).

### Fixed

- Remove odds-review labels/counters and display listed insert ratios as Chance per pack, following the owner-selected convention while preserving original evidence (#25).

- Simplify product details to official insert ratios and pack/box/case units; remove diagnostics, source dumps and price history from that screen (#20).

- Bring e-Pack Details & odds into view with keyboard focus, show loading/errors beside the clicked button, and prevent older requests from replacing a newer selection (#18).
- Separate recognized e-Pack source notes from ambiguous odds, retain explicit paragraph-scope provenance, clarify statement counts and refresh older parser snapshots without duplicating unchanged prices (#16).
- Restore the runner-local canonical annotated tag before release validation and support manual rebuilding of an unchanged existing tag from reviewed automation (#12).

## [0.1.0-alpha.1] - 2026-09-07

### Added

- Standalone Tauri/React/Rust Windows inventory with local SQLite migration.
- Card identity normalization, distinct owned copies, manual edits and ownership history.
- User-prepared e-Pack/CSV preview and transactional imports with stable-ID duplicate protection.
- Paginated collection search and location filtering; per-currency/location valuation and separate sold proceeds.
- Manual marketplace evidence, exclusions, overrides, append-only price history and cancellable local Price Update.
- Explicit eBay/COMC unavailability, integration research and extension boundaries.
- Consistent database backup and documented restore; synthetic integrity tests.
- Private repository governance, canonical labels, issues/PR templates, Windows CI, version/tag checks and draft release automation.
