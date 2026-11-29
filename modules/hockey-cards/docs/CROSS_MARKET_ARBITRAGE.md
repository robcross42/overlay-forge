# Hockey Card Companion — Future Design: Cross-Market Arbitrage

## Objective

Extend Hockey Card Companion to identify undervalued hockey cards across multiple marketplaces, with the goal of purchasing cards below market value and reselling them profitably through COMC.

**Status: Phase 1 in progress.** The first slice adds read-only eBay auction discovery to the browser workspace. Matching and COMC profitability are tracked in [issue #99](https://github.com/robcross42/hockey-card-companion/issues/99).

Place acquisition discovery in Overlay Forge's **Hockey Cards** workspace, alongside the embedded Inventory, Market and Sales History views. Hockey Card Companion continues to own the card domain and its data. [Overlay Forge integration](https://github.com/robcross42/overlay-forge/pull/38)

Reuse saved COMC market observations and Recent Sales, the card catalogue and pricing evidence. Connect acquisition recommendations to market monitoring and AI pricing assistance as those capabilities become available. [COMC evidence](providers/COMC.md#market-research-in-overlay-forge) · [Card catalogue](PROJECT_OVERVIEW.md) · [Pricing evidence](PRICING.md)

## 1. Marketplace Ecosystem

| Platform         | Purpose                                                           |
| ---------------- | ----------------------------------------------------------------- |
| COMC             | Primary inventory management, resale, sales history and valuation |
| eBay             | Auction sniping and undervalued card acquisition                  |
| The Authority    | Inventory management, grading and acquisition                     |
| Upper Deck ePack | Direct card acquisition and transfers into supported warehouses   |

COMC's Mailbox service potentially allows cards purchased on eBay or held at The Authority to be shipped directly into COMC inventory without the owner taking physical possession.

If those routes are supported, they could allow remote acquisition, grading and resale with less physical handling and lower international shipping costs.

## 2. eBay Auction Monitoring

Let users configure eBay auction searches by card attributes and listing details.

- Player
- Season
- Manufacturer and product
- Card number
- Parallel and variation
- Serial numbering
- Rookie status
- Autograph and memorabilia
- Grading company and grade
- Current bid
- Shipping cost
- Auction end time

Prioritize auctions approaching expiration where the current bid is significantly below the estimated resale value on COMC.

Fixed-price listings should eventually be supported as well.

## 3. Cross-Market Card Identification

Extend the card catalogue's identity model to match listings across marketplaces.

The matching process must distinguish these cases.

- Base cards and parallels
- Numbered and unnumbered variants
- Autographed and non-autographed variants
- Rookie-year cards and recognized rookie cards
- Raw and graded cards
- Different grading companies
- Incorrectly described or potentially misidentified cards

AI can assist with interpreting inconsistent listing titles and descriptions, but uncertain matches must be flagged rather than treated as exact matches.

## 4. Profitability Calculator

Calculate the maximum profitable auction bid using the expected resale value and all applicable expenses.

Total acquisition cost includes the following.

- Winning bid
- Seller shipping
- Applicable sales tax
- Currency conversion costs, if applicable
- COMC Mailbox processing
- Optional grading
- Other applicable processing fees

Expected net profit equals estimated resale price minus selling fees and total acquisition cost. Expected ROI is net profit divided by total acquisition cost. Use one reporting currency and retain the source amounts and conversion assumptions.

The maximum recommended bid is the highest bid that meets both the minimum expected profit and minimum ROI after bid-dependent taxes, conversion costs and fees. Flag missing costs or insufficient comparable sales before presenting an actionable ceiling.

Show the valuation, bid limit and supporting evidence for each opportunity.

- Estimated market value
- Current bid
- Total landed cost
- Maximum recommended bid
- Expected net profit
- Expected return on investment
- Valuation confidence
- Recent comparable sales
- Estimated resale liquidity

Allow configurable minimum dollar profit and percentage return requirements.

## 5. Market Valuation and Trends

Reuse saved COMC Recent Sales and pricing evidence. Use completed sales for valuation and current asking prices to assess competition. Preserve source, sale date, currency and match confidence.

Estimate resale value and liquidity using the available evidence.

- Recent completed sales
- Historical price trends
- Sales frequency
- Current competing inventory
- Lowest available asking price
- Player popularity and performance trends
- Card scarcity
- Graded versus raw premiums

The system should distinguish between a genuinely undervalued card and a card that is inexpensive because there is insufficient demand.

Owning the only available copy of a card does not necessarily establish its market value.

## 6. Auction Sniping Dashboard

Add an acquisition dashboard within Overlay Forge's Hockey Cards workspace to display potential opportunities.

| Field          | Description                                |
| -------------- | ------------------------------------------ |
| Card           | Matched card identity                      |
| Marketplace    | Source of opportunity                      |
| Current bid    | Current auction price                      |
| Time remaining | Time until auction closes                  |
| Market value   | Estimated resale value                     |
| Maximum bid    | Calculated profitable purchase ceiling     |
| Net profit     | Estimated profit after expenses            |
| ROI            | Expected percentage return                 |
| Confidence     | Reliability of valuation and card matching |
| Liquidity      | Likelihood of resale                       |

Support sorting by profitability, auction expiration, confidence and expected return.

Initially, purchasing and bidding should remain manual. The application identifies opportunities, calculates bid limits and notifies the user.

Any future automated bidding must be evaluated against marketplace API capabilities and terms of service.

## 7. Grading Decision Engine

Evaluate whether acquired cards should be graded before resale.

Use the owner's grading preferences and cost assumptions.

- Minimum realistic raw card value of $20 USD before considering grading.
- A $4.50 grading quote from The Authority is a planning assumption for moderately valuable cards. Confirm availability, currency and total cost before using it.
- Consider PSA when its expected resale premium covers its higher assumed cost.
- PSA submissions through COMC may simplify logistics.
- Cards transferred directly from Upper Deck ePack may have less handling damage, although manufacturing defects remain possible.

Compare the expected net returns across the available options.

- Selling raw
- Grading through The Authority
- Grading through PSA
- Holding for long-term appreciation

Grading costs and marketplace fees must be configurable rather than hardcoded.

## 8. Acquisition Lifecycle Tracking

Track each opportunity from discovery through resale and record the outcome of unsuccessful bids.

1. Opportunity identified
2. Auction watched
3. Bid submitted
4. Auction won or lost
5. Payment completed
6. Shipped to warehouse
7. Warehouse processing
8. Inventory received
9. Optional grading
10. Listed for resale
11. Sold
12. Actual profit recorded

Use completed transactions to compare predicted profitability against actual results and improve future acquisition recommendations.

## 9. Risk Management

Let the owner configure these limits and exclusions.

- Total acquisition bankroll
- Maximum expenditure per card
- Maximum exposure per player
- Minimum expected profit
- Minimum expected ROI
- Minimum valuation confidence
- Maximum acceptable inventory holding period
- Exclusion of low-liquidity cards
- Duplicate inventory exposure

## 10. Proposed Implementation Phases

**Phase 1 — Opportunity discovery**

- eBay auction discovery
- Cross-market card matching
- COMC valuation integration
- Profitability calculator
- Manual bidding

**Phase 2 — Monitoring**

- Background auction monitoring
- Opportunity notifications
- Configurable acquisition rules
- Auction watchlist

**Phase 3 — Acquisition tracking**

- Purchase history
- Shipment and warehouse tracking
- Acquisition cost accounting
- Realized profitability reporting

**Phase 4 — Advanced intelligence**

- Player and card price trend detection
- Grading profitability analysis
- AI-assisted acquisition recommendations
- Bankroll optimization
- Potential automated bidding, where permitted

## 11. Outstanding Verification

Verify the following before implementation.

- Current eBay API capabilities for auction discovery and bidding.
- COMC Mailbox addresses, processing fees and turnaround times.
- Whether The Authority permits direct shipments to COMC and which e-Pack cards are eligible for warehouse transfer.
- Current grading service availability and pricing.
- Applicable marketplace fees, taxes and shipping restrictions.

## Long-Term Vision

Hockey Card Companion should eventually function as a cross-market trading terminal for hockey cards, combining inventory management, market intelligence, pricing assistance, acquisition discovery and profitability tracking.

The goal is to systematically identify market inefficiencies rather than manually browse individual listings and research each card independently.
