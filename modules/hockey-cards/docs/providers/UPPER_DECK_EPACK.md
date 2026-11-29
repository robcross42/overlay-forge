# Upper Deck e-Pack native catalog integration

Implementation issue: #14, related provider research: #3. Public contracts were independently observed using read-only HTTPS calls. The HAR matching the integration brief was located in Downloads and inspected locally for authentication structure. These are **site endpoints, not a documented public developer API**.

## Observed contracts

Verified 2026-09-07 without authentication:

- `POST /Store/api/Store/Browse`: JSON `{SelectedFilters:{genre:"Hockey"},Sort:"rdd",SearchTerms:[],PageSize:50,Page:1,Wishlist:false}`. Returns `Page`, `Pages`, `TotalItems`, `ProductIds`. Currently 80 hockey products; counts are never hard-coded.
- `POST /Store/api/Store/Products`: JSON array of product IDs, returning an array of products. Request shape verified against public store JavaScript and a direct request.
- `GET /Store/api/Store/GetFullProductDetailsById?productId=...`: envelope `{success:product,failure:null}`. Product includes `ProductId`, `Title`, `ReleaseDate`, `Metadata`, `StoreItems`, `IsCurrentlyAvailable`, `Label` and retained unknown fields.
- `Metadata[].Type == "Odds"` identifies provider odds HTML. Description and image references also occur in metadata.
- `StoreItems[]` identifies packs, boxes, cases and bundles by provider ID/title, with `Price`, availability, discounts and structural metadata. Numeric item-type enums are not guessed.

The [store](https://www.upperdeckepack.com/Store) states “All prices listed in USD.” Observed responses omitted currency. The adapter records USD with this dated source reference when currency is absent; explicit response currency takes precedence. Invalid currency or precision fails that product. Prices use integer cents; no FX conversion occurs.

## Operation

Open **Upper Deck products → Sync Upper Deck Products**. Discovery enumerates all pages; default refresh skips details observed within 24 hours only when their odds parser version is current. Older parser snapshots refresh automatically. **Force full refresh** bypasses freshness. **Refresh product** fetches only the selected existing product and its summary. No background polling.

Networking and persistence are Rust-only. The public client has a memory-only cookie jar discarded after sync; no credentials are accepted. One sync and one request run at a time, with 350 ms minimum pacing, 10-second connect and 30-second request timeouts. Read-only catalog calls retry connection/timeouts, 429 and 5xx up to three total attempts. Retry-After seconds/HTTP dates are honored; delays above 60 seconds stop sync. Cancellation is checked during pacing and between requests; an in-flight request may take its full timeout.

HTTPS and exact provider origin are enforced, including at most five same-origin redirects. MIME type, JSON, IDs, pagination and contracts are validated. Limits: 2 MB per response, 200 pages/10,000 products, 20-product summary batches. `HCC_EPACK_USER_AGENT` optionally overrides the application/version user agent; it is not a credential.

## Data and provenance

Discovery/summary evidence retains request, endpoint, UTC retrieval and provider Date header. Product snapshots retain bounded raw JSON and normalized metadata. Changed snapshots append; identical refreshes update last-observed without duplicates. Price history appends on price, currency, availability, title, discount or currency-source changes. Current snapshots determine current items; removed items remain in historical evidence.

Each product commits atomically. Failures retain previous evidence. 401/403/rate-limit failures stop the run; ordinary product errors allow later products to complete. Runs/errors are persisted and visible. Interrupted runs are marked on restart. Products absent from later discovery retain their old timestamp and explicitly historical availability.

## Product summaries and value comparison (#63)

The catalog shows separate Pack, Box and Case price/stock columns. Missing sizes show Unavailable; other provider purchase types, including Pack Wars bundles, retain their own labels and prices. Selecting a product shows pack configuration, direct transferable yield, key published odds, pros/cons, purchase economics, conditional rewards, and expandable official evidence. Source buttons open only validated HTTPS Upper Deck news/product URLs in the system browser.

**Generate value comparison** reads the entire saved catalog independently of search and pagination. Membership comes from the latest complete run with Browse discovery pages, excluding historical-only products and options without confirmed stock. Individual snapshot observation dates and discovery freshness are shown. Existing sync controls refresh prices/stock; generation performs no provider requests, purchases, credential access or paid AI calls.

Rust derives economics from integer-cent prices and scoped odds. Reviewed launch configurations reside in `src-tauri/src/epack/product_facts.json`, with exact product title, official announcement URL and review date. Initial enrichment covers 53 launch configurations, including 12 reviewed physical-only pack configurations; available coverage depends on discovery membership. New or unresolved products remain unranked until evidence is reviewed. API purchase subtitles supply box/case quantities first; reviewed announcements supplement missing structure. Cases can be expressed directly in packs without an intermediate box.

For documented immediate transferable yield Y and N packs, expected yield is Y*N; cards per dollar is that yield divided by the same-currency price. Savings compare the listed purchase with N individually priced packs in that currency, including negative savings. Currencies and purchase sizes remain separate without FX conversion. Missing structure or direct yield leaves an option unranked. Fractional/digital pack counts remain unknown when only set size is published. Unknown does not mean zero.

Each specified confirmed physical pull with published n:d ratio and known scope has expected count n/d, converted using documented pack/box/case quantities. Expected spending per specified pull is option price divided by expected count. Rookie, autograph and other comparisons retain individual subset labels. These production averages are not guarantees, combined hit probabilities, resale values or profits. No overlapping categories are summed, serial-numbering probabilities invented, or independent pulls assumed. Fractional/digital cards, Pack Wars prizes, combining, achievements, redemptions and known pending fulfillment are excluded from immediate metrics. Generic source redemption notices remain visible in detailed evidence.

Parser v3 accepts multi-card ratios such as 4:1 as counts, not probabilities. Source semicolon-delimited groups preserve parent subsets for otherwise identically named parallels. Raw statements, scope and print runs remain visible. Older snapshots are reparsed in memory for summaries; normal sync refreshes old parser snapshots without rewriting previous evidence or duplicating unchanged prices. No schema migration or owned-card valuation changes are introduced. The catalog retains the latest 100 errors across ten runs. See [odds parsing](../PULL_ODDS.md).

## Boundaries

The owner reported successful manual validation of the current account workflows on 2026-09-08. The updated capture enables authenticated collection ingestion and optional front/back caching in the separate e-Pack collection view; see [collection integration](UPPER_DECK_COLLECTION.md). Product image references are preserved in metadata, not downloaded. No purchases, trades, shipping, transfers or sales are automated. See [native authentication](UPPER_DECK_AUTH.md).

No resale-value or profit analysis is implemented. Sealed-product economics measure supported direct transferable card quantity and specified pull costs. Sealed asking prices never enter owned-card valuations.

Fixtures contain only synthetic values. Public tests reconstruct observed public structure; authentication tests model sanitized HAR/public-JavaScript contracts. They do not prove authenticated live access. Opt-in public and interactive-login observations are ignored by CI.
