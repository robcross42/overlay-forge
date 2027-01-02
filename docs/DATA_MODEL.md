# Overlay Forge Host Data Model

## Browser Endeavours

Four additive tables in the private server database `browser-access.sqlite3` store the board. `endeavour_access` grants an approved member access under the configured browser owner. `endeavour` scopes names, sharing and archive state by owner. `endeavour_item` holds tasks, milestones, calendar entries and contacts with independent sharing, status, a revision for stale edits, Toronto wall dates, owner notes and Unix completion and snooze times. `endeavour_message` stores shared discussion history by endeavour. No entries are seeded.

The browser API checks the Google-bound session, Origin and CSRF, then rechecks the session, preview state and board grant inside the SQLite transaction. The server filters workspaces and rows before returning family data and excludes notes, snoozes and access lists. All calendar and progress counts derive from those returned rows. These records are ordinary SQLite data. Protect this directory and backups accordingly.

## Projects

`obj_host_project` stores an opaque ID, the canonical serialized `ProjectDraft` body (title,
description, typed stage, next step, Waiting on Rob, labelled references), and an independent
boolean `archived`. The body is plain local catalog data and contains no financial figures or
credentials. Only the administrator's authorized native commands access these records.

`obj_host_project_seed` records the applied `initial-catalog-v1` seed. Both the ledger marker and
initial rows are committed atomically. Stable seed IDs and `INSERT OR IGNORE` preserve existing
rows; the ledger persists after deletion, preventing resurrection. No product/legacy data is
migrated. `project_delete_requires_archive` rejects deletion of active records even through SQL.

The initial catalog was curated on 27 November 2026 from the named local workspaces' README and
status documentation, plus Rob's supplied stage/review instructions. Retirement workspaces are
one entry; HouseReady/Real Estate and Contractor Simulator/Unity construction sim are aliases.
The fictional lake map has no confirmed implementation/workspace and remains Planned. Ruckus's
local main has no commits and contains staged/untracked prototype work; no new owner playtest
is assigned. Media is pinned at 0.3.1, with Google host sign-in and UI/browser refinement ongoing.
Stages are initial evidence-based notes and are editable; they do not automatically follow Git.

The host uses `overlay-forge-host.sqlite3`. The legacy `overlay-forge.sqlite3` remains untouched.

## Google identity registry

`overlay-forge-identities.sqlite3` is a separate host-owned SQLite registry in the same app-data directory. Idempotent creation adds `identity_config` (one configured bootstrap email and its pinned Google admin issuer/subject) and `google_profile` (opaque UUID, canonical issuer/subject, current verified email/name labels, with unique issuer/subject). No Google tokens, passwords or client secrets are stored. Bootstrap configuration is read from local `google-auth.json` only before configuration exists; administrator binding and profile upsert commit atomically. The authenticated session and its command-generation ID are memory-only and reset at process start. Role is derived from the pinned issuer/subject, never a renderer-supplied flag. Existing ChatGPT tables and protected payloads are unchanged and remain accessible only through administrator-authorized native commands.

## COMC card index

The private COMC sales database also holds `comc_index_scopes` (search filter, next URL, page counts and completion), `comc_index_cards` (exact catalogue ID, canonical card URL, set, number, subject and Recent Sales read status), and `comc_index_scope_cards` (scope membership). These tables are added idempotently and do not replace owned inventory or existing sale rows. `comc_sales_observations` remains the source of dated USD sale prices. Its nullable `grade_notes` field stores the observed COMC transaction Grade & Notes cell; NULL identifies legacy observations whose condition is unverified. Blank values from a standard base-card capture qualify as unmarked raw sales. Explicit graded and marked-condition values are kept, and grade-aware capture fingerprints and deduplication preserve separate verified rows. Only administrator-authorized desktop commands advance the index; COMC cookies stay in the app-owned WebKit profile.

## COMC sync

The COMC sales database keeps one pending broad-scan timeout revisit per catalogue ID in `comc_sync_timeout_revisit`, committed with its skip and cleared with the next completed check or skip. It also stores the current manual sync phase, listing checkpoint and observed market records, owned Item ID mappings, and the per-run sales queue and newest-page comparisons. A copy receives one stable local `id_card` (starting at 0) keyed by its unique COMC Item ID. Catalogue ID is an indexed, nullable, non-unique association used to share Recent Sales evidence across matching copies. The sync uses a card-variant URL observed alongside the Item ID or resolved from its item page. Multiple owned copies can share a catalogue ID. An absent link on a later capture preserves the existing association. Search criteria and names live in `comc_search_profiles`. Named scan collections live in `comc_search_collections`, with profile membership in `comc_search_collection_profiles`. Saving membership uses an atomic transaction; deleting a profile removes only its collection references. The selected collection members and individual profiles resolve from one read snapshot before the new run snapshots its unique canonical branches. Collection edits do not rewrite existing run plans or stored results. A newly started regular or market-only run snapshots each canonical branch in `comc_sync_search_plan`, with independent durable checkpoints, per-run listing membership, the saved 1–100 market page cap (25 by default), and the saved sales-activity settings. Completed targeted branches update their fixed-price observations in `comc_sync_search_results` without dropping previously known matches. Auction observations in `comc_sync_search_auction_results` retain their format and exact catalogue association when resolved. Targeted result queries also join known matches from the saved card catalogue, market observations, sales history and owned links. Cached skip decisions affect provider requests, while the result view uses the saved data. Legacy in-progress runs retain their original listing filter and checkpoints. Market-only runs leave owned-copy rows untouched. Buy Now is the default market scope. Explicit targeted auction observations have separate listing storage, and an upgraded implicit mixed broad run retains its fixed-price membership without replaying its pages. Broad discovery queues catalogue IDs first observed during the run; targeted branches queue their matched IDs even if already known, using the same deduplicated sales queue. The inventory snapshot and historical sales remain in their existing stores. Sync adds tables without replacing indexed cards, owned snapshots, or sale rows. The singleton `comc_sync_job` records the active intent, transient retry step, attempt, next retry time and last reason. A new run resets these fields, while a stop preserves an outstanding provider retry deadline and clears active intent. Cancelling a paused sync marks that run ended early and archives unchecked catalogue IDs and exact URLs in `comc_sync_deferred_sales`; the original queue stays unchecked until a new run begins. Later completed sales or price-deferral checks resolve the archived reference. The separate `comc_sync_rate_limit` retains HTTP 429 cooldowns. `comc_sync_sales_skips` stores the catalogue ID, sync generation, timestamp and reason when an unavailable sales check exhausts its retries. The worker advances the queue and retains existing sales and checkpoints. Skips are reported separately from successful checks and empty sales histories. The `comc_sync_price_deferral` table records the exact card URL, verified newest sale-date price outside the $1–$250 range, checked timestamp and seven-day recheck time. The `comc_sync_sales_activity` table retains exact-card observed activity, latest sale date, window counts with coverage, checked timestamp, and the optional activity reason and recheck deadline. The price and activity evidence tables mark newly observed raw-only evidence with `raw_only`, so older pooled observations do not suppress the first raw refresh. The per-run discovery deferral table records active price or activity exclusions before the provider sales queue is committed. Owned and full-catalogue checks bypass market deferrals. Sale observations, price-deferral evidence, the added-row count, the verified head and the completed queue entry commit together in one SQLite transaction so a retry cannot double-count or lose progress.

### Local supervision and player scans

The same private database and single sync generation cover manual and scheduled work. Additive tables `comc_sync_summary` and `comc_sync_events` retain the last successful completion, current stop category, retry, rate-limit and model counters, plus at most 128 local events without page bodies or credentials. Restart restores only active intent. A user pause or access failure requires manual resume. The global provider deadline survives cancellation.

`comc_player_settings` holds validated owner configuration in cents and basis points. `comc_player_runs` snapshots settings and rejection counts by generation. The latest prepared report for each mode remains until its replacement is ready. `comc_player_market` records the latest observed card and previous ask separately from saved-search checkpoints. `comc_player_results` is the run's sales queue keyed by generation and exact condition URL. A shared card carries all matching players. Different conditions of a catalogue ID remain independent. The provider can group multiple physical copies behind one URL. Their reported count does not imply identical asks.

`comc_player_listings` belongs to a result by generation and exact URL. It stores the original check time and either distinct first-page Buy Now item IDs with USD cents, sold-out status or an unverified marker. The desktop reuses verified prices only within the configured lifetime, with matching ask and supply. Reuse preserves the original timestamp. Deleting a superseded run cascades through its results and listings. Older results without listing evidence remain readable.

A successful check commits its observations, queue state and exact URL, ask and check time in `comc_player_reads` together. Empty reads can be reused, skipped lookups cannot. The existing capture fingerprint rejects duplicate imports. Overlapping captures retain the highest observed multiplicity of matching date, price, currency, item UID and grade rows per source. Scoring excludes unverified legacy conditions and individual serials lacking comparable evidence. The read-only result calculation uses the saved policy and current local history, withholds estimates for stale data and leaves unrelated inventory and historical observations intact.

## `obj_host_ui_preferences`

Singleton host presentation preferences, currently the boolean `navigation_collapsed` (default expanded). Idempotent creation and `INSERT OR IGNORE` preserve the saved choice on restart without modifying other tables. Signed-in native commands read and save it through `HostDatabase`; the renderer uses no browser storage. This is a device-local preference shared by administrator and family navigation, not window geometry or a product setting.

## `obj_host_launcher_state`

Singleton row containing only `last_product_key` and `updated_at`. The product key must map to the compiled `ProductKind` enum.

## `obj_host_window_state`

Host-only geometry and visibility keyed by `window_key`.

## `obj_host_google_client`

Desktop sign-in can optionally remember one Google account. The `obj_host_google_session` singleton holds a platform-protected BLOB with the verified subject and OAuth refresh token. The desktop checks the renewed token against Google’s account endpoint and restores only the previously verified Google profile, with administrator access determined by the current subject binding. Explicit sign-out clears the remembered session. The Linux encryption key stays in Secret Service.

The companion `obj_host_google_client` singleton holds a platform-protected Google Desktop application configuration BLOB, including its client secret and exact configured client ID. Native import uses the existing SecretStore and stable host protection identity. It stores no Google user access, refresh or ID tokens. Existing ChatGPT credentials and transcripts are unchanged.

## `obj_host_ai_connection`

Singleton row with a stable UUID `host_id`, a nullable `protected_credentials` BLOB, and `updated_at`. The native SecretStore protects the main app's ChatGPT registration before SQLite using current-user DPAPI on Windows or AES-256-GCM with a host-scoped key held in Linux Secret Service. Recovery requires the matching platform profile and protection key. Plain access, refresh and ID tokens must never enter database fields, logs or renderer DTOs.

The protected record retains issued client ID, validated subject/email, granted scopes and expiry together with its tokens. Rotation replaces the encrypted record atomically in one SQLite update. Local disconnect clears tokens inside the protected record while retaining the issued registration and host ID for supported reauthorization. The first slice supports one selected ChatGPT registration; multiple-account storage/selection is not implemented.

Migration uses only `CREATE TABLE IF NOT EXISTS` and lazy `INSERT OR IGNORE`, preserves launcher/window state, and never touches the legacy/product databases. The migration test verifies repeat initialization, stable host identity, preserved last product and credential removal. DPAPI tests use synthetic bytes only.

## `obj_host_chatgpt_conversation`

Each row contains an opaque local conversation ID and a protected transcript BLOB. The native host uses the existing platform protection to encrypt the registration ID, ordered completed prompts and replies, and their local completion and stream-evidence timestamps. It atomically replaces the transcript after each completed reply. The prior saved version survives a failed write, and the request card reports the save failure. On startup the host decrypts transcripts locally and offers conversations for the connected registration. Drafts and unfinished replies remain in memory. The app sends conversation history only when the user submits a follow-up.

No product tables/credentials, plain credentials, arbitrary commands, executable paths, or product release versions belong in this database.

## Browser server access database

The headless server owns `browser-access.sqlite3` in its configured private data directory, separate from desktop host/profile databases. Idempotent creation adds `browser_access` (canonical approved email, approval flag, first-login pinned Google subject and navigation visibility) and `browser_session` (SHA-256 session-token hash, approved email/subject, display name, CSRF token, absolute expiry and last authenticated request). No plain session identifiers, Google tokens or client secrets are stored here. Approval/revocation uses parameterized SQLite operations; revocation atomically disables the email and removes its sessions. Reapproval retains the pinned subject. Session lookups join the current approval/subject on every request and prune expired rows. The Google Web application's downloaded client configuration stays in a private file outside Git and the static frontend directory.

The headless Media database path is explicitly configured or defaults to a separate `overlay-forge-media.sqlite3` in that server data directory. It uses the product's existing idempotent initialization. The server never copies databases or credentials from another machine. All approved browser accounts share this family library; per-profile library isolation is not implemented. [Browser setup](BROWSER_SERVER.md) documents data-path selection and access management.


## Hockey Cards Physical Inventory

The private Hockey Cards sales database adds `hockey_physical_copies` for individual physical copies and normalized JPEG screenshots. Each copy links by COMC catalogue ID to a confirmed variant already in the saved hockey catalogue and keeps its selected title and variant URL. Duplicate copies have separate row IDs. The browser and desktop share these records when configured to use the same private sales database. Include that database in private backups to retain the screenshots.

`hockey_physical_prices` stores the last explicitly requested Recent Sales observation per physical variant. The physical pricing job reads only saved physical copies, deduplicates their catalogue IDs, and stores results in this table. Regular COMC scan selection, owned rows, and sales history are independent of these tables.
