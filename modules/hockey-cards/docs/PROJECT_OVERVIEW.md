# Project overview

Hockey Card Companion is an independent personal Windows application for managing owned COMC and The Authority hockey cards, recording resale activity and retaining defensible market research. Collection is the combined marketplace inventory; Sales & cash records transactions and manually observed balances. Historical e-Pack collection, manual inventory and official product tools remain under Inventory & tools.

Inventory is entered manually or imported through a mapped generic CSV, with explicit preview and confirmation. Marketplace-specific export formats and automatic account synchronization are not assumed. Listing and offer history, partial sales, charges, optional acquisition costs, withdrawals, observed balances and dated manual currency conversions are supported. Existing eBay and COMC research can be opened from a holding without e-Pack login. Research comparable sales are separate from the owner's transactions. See [data model and workflows](DATA_MODEL.md).

Research catalogue connects subjects (people, characters or other), product-scoped parallel variants, optional parallel families and exact card identities across owned and research-only cards. It supports explicit identity/source corrections and related comparisons without generating suggested prices. Known print runs of /25 or fewer and marked variants/families flag cards for investigation; unknown rarity stays unknown. Pokémon-specific acquisition/import workflows are not included.

Zomboid Companion supplied the structural/governance reference: private Tauri/Rust/React repository, issue → branch → PR → checks → squash merge, and a dedicated release PR before an immutable annotated tag. Only build/governance scaffolding was adapted; no application data or credentials were copied.

Future accepted work belongs in tracked issues. Camera/OCR hardware, automatic selling, automatic account synchronization, new research providers, automatic FX services, mobile/public hosting and signing/installers remain outside this update. No marketplace action is performed by recording a local transaction.
