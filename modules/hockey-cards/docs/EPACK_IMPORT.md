# Upper Deck e-Pack import

Authenticated API ingestion is available in **e-Pack collection** (#29), including owned quantities, details and front/back images. It uses separate source records so it does not duplicate or overwrite manual CSV positions. See [collection integration](providers/UPPER_DECK_COLLECTION.md). The CSV workflow below remains available for manual inventory.

The unreleased **Upper Deck products** view syncs public store products, prices and odds. It does not import your owned collection. See [catalog integration](providers/UPPER_DECK_EPACK.md) and [authentication boundary](providers/UPPER_DECK_AUTH.md).

Research date: 2026-09-07. No supported official collection export or public collection API was verified from the public [e-Pack FAQ](https://www.upperdeckepack.com/FAQ) and [collection/account entry](https://www.upperdeckepack.com/Login). That does not prove an authenticated account lacks an export. This alpha intentionally accepts a **user-prepared CSV**, not an official export format, browser script or private endpoint.

1. Sign in to e-Pack yourself in your browser and review My Collection. If your account offers an export, save it privately and map its fields to the template; otherwise transcribe the cards into the template. This fallback still requires manual preparation and does not automatically capture all 275 cards.
2. Copy `examples/epack-template.csv` to a private directory outside the repo. Replace the synthetic example; do not import it as an owned card.
3. Required columns: `source_id,player,season,set_name,card_number,quantity`. Optional: `team,parallel`. Use UTF-8 CSV; quoted commas and BOM are supported.
4. Use a stable provider record ID when available. Otherwise assign permanent IDs such as `epack-owned-0001` and retain your mapping. Never use changing row numbers on each export. Include variant differences as separate rows/IDs. Do not combine serialized/graded copies; enrich those records with Edit after import.
5. In Import choose Upper Deck e-Pack, load/paste CSV, then Validate & preview. Review names, variants, quantities, total rows and skipped rows. Commit the import only after review.
6. Re-importing the same source/ID skips it, even if quantity or text changed. Existing corrections and transfer states survive. Edit the record explicitly to reconcile changes. Missing rows do not delete inventory. Different IDs are treated as new owned positions.

Validation errors abort the whole batch with row context. Maximum 5000 rows and 5 MB per file. Source metadata is stored with each position and the original snapshot in its history. Preview and import both validate in Rust. This format carries basic identity data; all richer fields are supported in the editor but not the initial CSV adapter.

e-Pack digital-only cards must not be assumed physically transferable. Official [Upper Deck collecting guidance](https://upperdeck.com/collecting-on-upper-deck-e-pack/) distinguishes physical counterparts. The [shipping tutorial](https://www.upperdeckepack.com/News/14786/Upper_Deck_e_Pack__Tutorial___Shipping) identifies COMC and The Authority as fulfillment partners. Verify each card's eligibility/partner in e-Pack. This app records location; it never executes transfers or represents them as confirmed by the provider.
