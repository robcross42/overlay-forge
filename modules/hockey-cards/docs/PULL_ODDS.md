# Provider odds parsing

`src-tauri/src/epack/odds.rs` is replaceable parser version 3. It retains original HTML, normalized text, segmented source statements and structured patterns. Uncertainty never blocks raw evidence persistence.

HTML parsing decodes entities and preserves block boundaries; script/style content is removed from normalized text. React displays content as escaped text. Top-level comma/semicolon and sentence segmentation preserves parenthesized clauses and thousands separators such as `1:1,009`.

Recognized patterns: positive count ratios (including multi-card `4:1` ratios), local `per pack/box/case` scope, `#’d to N`/serial-numbered `/N`, explicit numbered 1-of-1, and statements starting `Guaranteed N per box/pack/case`. Average language is not a guarantee. Multiple ratios remain unresolved. Unknown scope stays `scope_unknown`; no probabilities are inferred. The comparison derives specified pull counts/costs only when scope and physical transferability are supported.

Category is the source label. A leading, explicit list introduction such as `Odds per box:` or `Randomly inserted into these specially marked packs are the following base set and insert cards:` supplies scope to otherwise unscoped ratios in that paragraph. Each inherited scope retains its introduction as `scope_source`. Local scope takes precedence; conflicting units remain unknown. Scope does not cross paragraph/line boundaries or propagate from an individual card clause. Parent subsets, parallels, prose guarantees and unusual limited-run descriptions are not inferred.

Recognized copyright, licensing and production/redemption notes become `non_odds` source context, provided they contain no recognized odds pattern or ambiguity cue. Unfamiliar statements remain reviewable. Source context is preserved in storage and excluded from the compact odds view and review count. Metadata containing only context reports `no_odds` (Source text only), distinct from missing metadata.

Sync progress shows product discovery/fetch/cache counts and errors. Parser statement/review counters remain in stored run results but are not displayed. The catalog no longer shows an odds-review status column.

The product detail summary displays key odds and expandable full statements with published scope, parent subset, source notes, print runs and guarantees. It replaces the old presentation convention that labeled every ratio per pack (#25): unknown scope is visibly unknown, and box/case ratios retain their scope. The value layer groups comma-separated variants under the first category of each semicolon-delimited source group. Rookie, veteran and other subset parallels remain distinct; groups are never summed. Entries link to raw odds, snapshot, product and endpoint. Normal sync refreshes older parser versions; summaries also reparse raw evidence in memory without changing history or schema. Existing run counts keep their original meaning.

Future speculation belongs in its own section, completely separate from market prices. This is a recorded owner design constraint; no speculative analysis is implemented by the compact odds view (#20).
