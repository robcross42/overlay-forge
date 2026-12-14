# Odds Lab: solo, odds-only research spike

**Status:** Proposed. This document records a test plan, not implementation approval. No live wagers, deposits, paid feeds, or external rollout are part of the spike.

## Question

Can opposing, ordinary cash prices from Ontario sportsbooks produce a positive **paper** return after realistic manual verification delays, missing hedge legs, settlement differences and data costs? Test this solo before involving anyone else. The first experiment isolates the odds themselves: exclude all welcome and reload offers, deposit matches, credits, boosts, refunds, rebates and other promotions. Keep any future promo experiment separate, including its ledger and results.

## Scope

- NHL pregame full-game two-way moneyline only. Both sides must use equivalent overtime/shootout and settlement rules. Regulation three-way lines, puck lines, totals, props, parlays and live markets are out.
- Start with one authorized data feed and three to five Ontario books. Verify the exact Ontario edition rather than assuming a US quote for the same brand applies. Cross-check the [regulated sites directory](https://igamingontario.ca/en/player/regulated-igaming-market); check OLG/PROLINE separately as applicable.
- Use a fixed hypothetical C$100 total per pair as a starting assumption. This is a paper amount, not a funding request or proposed real wager.
- Use a repeatable evening window, with an optional two-week feed-quality check followed by a 30-day paper evaluation. Record every scheduled session, including zero-opportunity evenings and missed sessions. Decide the window and simulation rules before collecting results.
- Keep everything read-only. No betting-account credentials, session cookies, private endpoint scraping, geolocation automation, wager placement or public publication of personal data.

## Suggested data source

[The Odds API's bookmaker directory](https://the-odds-api.com/sports-odds-data/bookmaker-apis.html#ca-bookmakers) identifies Ontario feeds, including Betano, BetMGM, BetRivers, PROLINE and Sports Interaction. Verify current NHL coverage in sample responses and compare them to official Ontario book screens. Brand names alone do not establish jurisdiction. The [current plan page](https://the-odds-api.com/) lists 500 free credits per month; [the API documentation](https://the-odds-api.com/liveapi/guides/v4/) describes usage by market and region/book group. Fifteen one-credit polls a day fit within 500 in a 31-day month. Start there for a limited sample, not continuous coverage. Main pregame markets have a published refresh interval of about a minute; more frequent polling cannot force the source to refresh. See [update intervals](https://the-odds-api.com/sports-odds-data/update-intervals.html) and [retention and redistribution terms](https://the-odds-api.com/terms-and-conditions.html).

If the initial feed repeatedly misses Ontario books or displays stale prices, document the coverage gap. Other authorized feeds are candidates to evaluate separately. Do not fill gaps with US prices or scraping. Historical snapshots can validate replay logic but cannot prove that a price was available between observations.

## Manual paper run

1. **Prepare first.** Open the two apps yourself and finish any normal login or location checks before the timed run. Record setup time separately. The timed period should measure switching apps and finding the correct market, not an avoidable login delay.
2. **Find a candidate.** Normalize both quotes to decimal odds. For two exhaustive, mutually exclusive outcomes, `1 / priceA + 1 / priceB < 1` flags a theoretical opportunity. Allocate the hypothetical stake in cents; recompute net cash for each outcome after rounding and any modeled costs. Match event, venue/jurisdiction, period, rules and market identifiers. Reject ambiguous or non-equivalent matches.
3. **Verify the first side.** Find the exact market in the official app without submitting a wager. Capture displayed odds and time. Freeze the hypothetical first-leg stake at this point. If the first quote is already unusable, record it as a pre-entry rejection.
4. **Verify the second side.** Switch apps, find the equivalent market and record displayed odds and elapsed time. Record price changes, missing markets, delays and any visible stake limit. Recalculate using the fixed first leg; do not silently resize it. A screen price is an observation, not proof a book would accept the bet. Unknown limits remain unknown.
5. **Score the result.** Use a predeclared rule for allowable simulated second-leg prices and when to time out. If the second leg fails after the simulated first leg, include the open position. Record the maximum loss and settle its paper result after the event. Keep a separate, conservative scenario that assumes the full first stake is lost on every failed hedge. Record asymmetric voids and postponements separately; do not treat them as paired wins.
6. **Keep the denominator.** Log pre-entry rejections, duplicate scans of the same opportunity, failed hedges, and zero-opportunity sessions. Count distinct opportunities using the event, matching market and participating books; repeated observations measure quote persistence, not extra independent wins.

## Report and decision

Record provider quote and fetch timestamps, observed book prices and timestamps, book/jurisdiction, event and market identity, settlement rules, hypothetical stakes, recheck delay, rejection reason, realized paper settlement and all-in time spent. Compare displayed prices without probing actual wager acceptance.

Report sessions and hours, coverage and quote age by book, candidates and paired completions, opportunities still visible after switching, unhedged count and worst loss, and net paper C$ after modeled costs and the cost of any proposed paid tier. Include total turnover, peak hypothetical cash tied up across books, and net per scheduled session and per hour. Show gross theoretical ROI separately from simulated ROI. Explain sampling gaps and report both the observed-sequence result and the full-loss stress case.

**Go/no-go:** Take the next step only if results are positive after costs, not dependent on isolated outliers or unconfirmed fills, and strong enough to justify the time. If apparent edges disappear during manual switching, stop at the paper calculator. If there are too few verified pairs, report the sample as inconclusive rather than projecting monthly income. No results from this experiment authorize real wagering or sharing the tool.

## Proposed Overlay Forge boundary

If implementation is approved later, start with an owner-only local Odds Lab, a single feed adapter, deterministic matching and payout math, a manual scan, and a separate SQLite paper ledger. Keep secrets in the backend; no family/client exposure, no changes to COMC or Retirement data, and no always-on AI requirement. Test with synthetic cases for stale quotes, mixed regulation/overtime rules, rounding, missing second legs and one-sided voids before any live feed sampling.
