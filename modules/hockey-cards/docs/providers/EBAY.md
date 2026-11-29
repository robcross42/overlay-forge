# eBay provider research

Verified against official developer material on 2026-09-07:

- [Browse API](https://developer.ebay.com/develop/api/buy/browse_api) supports listing search and item details. This is the appropriate supported path for asking-price evidence after API access and credential setup are separately established.
- [Marketplace Insights resources](https://edp.ebay.com/api-docs/buy/marketplace-insights/resources/methods) describe sold-item history but label access Limited Release for approved developers. We cannot assume this account is approved or that Browse yields sold prices.

Decision: live provider unavailable in initial alpha. No credentials were supplied or requested and no supported sold-access entitlement was verified. Manual observation entry provides a practical evidence path. This is not a claim that eBay has no APIs. A future issue must establish access, backend credential handling, request limits/caching, exact matching and active-versus-sold UI before enabling an adapter. No brittle HTML scraper or private endpoint fallback is included.
