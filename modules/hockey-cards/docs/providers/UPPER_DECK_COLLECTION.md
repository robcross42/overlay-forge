# Authenticated e-Pack collection ingestion (#29)

The owner-supplied collection brief and updated local HAR establish `GET https://www.upperdeckepack.com/api/Collection/ViewCards?page=1&filters=o_u%2Ctran&mode=&search=&sort=`. This is an observed site endpoint, not a published developer API. The implementation reproduces the supplied `o_u,tran` filter scope; it does not claim coverage of other site filters or infer sale/transfer semantics.

## Access and pagination

The native command reuses the current authenticated Rust Session and verifies User/Load before syncing. It never replays HAR cookies/tokens or creates a second production authentication flow. Collection responses must be JSON, within 2 MB, and have an Owner.UserName matching the verified session (compared using a normalized, hashed account key). The owner profile itself is not stored or returned to React.

Pages are 1-based. Observed metadata is Page, Pages, TotalItems and ResultCount, with records in DisplayCards. Explicit pagination governs termination and must remain consistent; unique template totals must match. Without metadata, an empty/short page ends traversal (observed page size 30). Missing DisplayCards, repeated pages, conflicting duplicate identities, changed totals/owners, or premature termination fail closed. Identical duplicate template records are deduplicated. Bounds: 2,000 pages, 60,000 reported templates, 500 rows per response and 64 MB aggregate staged card data. Requests are sequential with 350 ms spacing, 10-second connect/30-second request timeouts, no automatic retries and no redirect following. 401/403 invalidate session status; 429 and 5xx return explicit retry-later errors.

All pages are normalized before an atomic database transaction. A failure/cancellation preserves the previous collection. Successful scans upsert rows, retain first-seen time, update last-seen time/quantities, append changed record history, and mark absent records as missing. They never delete missing cards or infer a sale. Runs record bounded status/counters and safe error codes/messages; startup marks interrupted runs. Cancel is checked between requests and before commit.

## Card identity and evidence

Identity is `(account_key, template_id)`. CardTemplate.Owned is the aggregate quantity; no individual serial/copy IDs are invented. CardTemplateID, ProductID, display/player names, description, insert, card number, team/city, quantity and images are normalized. Observed card-level evidence is allowlisted into record JSON and retained in history; root Owner/account profiles, buttons, cookies, headers, arbitrary unknown fields and tokens are excluded. Original quantities and transfer/physical flags remain evidence.

Canonical image selection prefers FrontImage/BackImage, then Image.Front/Back, then the observed CardTemplate.Image.Front/Back. Missing images do not prevent metadata persistence. Disallowed URLs become unavailable with an image-warning count. No thumbnail width is appended; a supplied numeric width query is removed to obtain the base URL. Query parameters other than width, credentials, fragments and non-allowlisted image paths are rejected.

These source records live in **e-Pack collection**, separate from manual Collection/import positions and valuation. No guessed mapping/double-counting into manual inventory, marketplace valuations or speculation occurs. Offline browsing uses the last successfully synced account; signed-in browsing selects the current account. Account changes cannot mark another account's cards missing.

## Images

Metadata sync defaults to URL-only storage. Card tiles request images through a separate credential-free native client; React receives a bounded image data URL. Flipping a card fetches its already-stored back image reference and never calls ViewCards. Image loading has no session cookies, Authorization header, referer or redirect following. Only HTTPS img.comc.com paths under /upperdeck/ or /upperdeck-back/ are accepted. Content must be JPEG/PNG/WebP with matching signature, at most 5 MB. No frontend HTTP/filesystem permissions or CSP expansion were added.

**Download images for offline use** separately caches front/back images in SQLite BLOBs with original source URL, MIME, ETag, Last-Modified, check time and max age. This is the brief's optional local-cache mode adapted to the existing database backup system; no separate filesystem paths are needed. Cache entries are scoped by account/template/side and used only if their source URL still matches. Explicit cache refresh uses conditional requests after freshness expiry (up to 24 hours), honoring no-store/no-cache/max-age. Saved images remain available for offline display; ordinary display may use existing cached images without revalidation. Metadata sync never depends on successful image downloads. Image cancellation keeps completed downloads; failures are counted and can be retried independently.

Regular database backups include cached images and can grow accordingly. Delete PII retains collection records/images as its existing account-login-only scope states. No app-data files or private fixtures are committed.

## Evidence and limits

On 2026-09-08 the captured pages parsed successfully in memory: 10 pages, 290 templates, 580 image URLs. A separate live read-only test using currently saved credentials authenticated, fetched the same reported totals and downloaded one card's front and back images. The active application DB was opened read-only for credential loading; collection/image test data was in-memory only. No HAR credential replay or full-account image download occurred.

Automated fixtures cover normalization/fallbacks, quantity/history/idempotency, duplicate/pagination failures, empty/missing data, account isolation, HTTP error categories, cancellation, migration/backup/restore, safe image hosts/types and cache reuse/conditional validation. UI tests cover sync, metadata retained on failure, separate cache action, signed-out browsing and flip-without-collection-request. Native UI owner acceptance remains pending. All testing uses frontend checks and Rust test harnesses/checks; no app executable or installer was built. Full UI revamp remains deferred in #24.
