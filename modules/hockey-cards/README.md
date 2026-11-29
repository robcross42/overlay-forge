# Hockey Card Companion

Hockey Card Companion supplies the Inventory, Market and Sales History views in Overlay Forge's Hockey Cards workspace. It also retains a standalone Windows development entry point for collection and valuation tools. Product data and credentials use separate app-data paths. [Overlay Forge repository boundaries](../../docs/REPOSITORY_BOUNDARIES.md#hockey-cards-source-and-data)

Alpha release: **0.1.0-alpha.1**. The application supports manual entry/editing, paginated search, e-Pack/CSV imports with preview and duplicate protection, location and ownership history, manually recorded marketplace evidence, estimates and overrides, CAD/USD totals, realized proceeds, and consistent backups.

**Resume here: [current status and next steps](docs/NEXT_STEPS.md).** eBay developer verification is pending; no live price scan has run. The development branch contains an eBay Buy It Now asking-price adapter that requires production credentials, plus a manual saved-listing import. Automatic COMC pricing and sold-based e-Pack market valuation remain unavailable. The manual inventory estimator uses saved sold evidence only.

Development opens combined COMC/Authority holdings under Collection and transactions under Sales & cash. Research catalogue connects subjects, parallels and saved comparisons, including cards you do not own. Historical e-Pack, manual inventory and product tools remain separate. **COMC Collection Sync** adds explicit read-only inventory baselines and USD price comparisons; see [operation and limitations](docs/providers/COMC.md). **Settings → Diagnostic logs** opens local rotating request/response logs. See [current data model and workflows](docs/DATA_MODEL.md).

## Run on Windows

Unreleased development adds **Upper Deck products** for direct HTTPS hockey catalog, sealed prices and odds, without login. This is separate from owned-card imports. See [provider limitations](docs/providers/UPPER_DECK_EPACK.md).

Prerequisites: Node.js 24+, Rust stable with MSVC build tools, and WebView2 runtime.

```powershell
Set-Location C:\Dev\Repos\overlay-forge\modules\hockey-cards
npm ci
npm run desktop
```

The dedicated development port is `127.0.0.1:1447`. Close the window and press Ctrl+C in the launch terminal to stop development. Only when explicitly requested by the owner for a release build, `npm run desktop:build` produces `src-tauri/target/release/hockey-card-companion.exe`. Release binaries are unsigned; installer packaging is deferred.

## Manual inventory workflow

1. Add card: enter player, season, set and card number. Use variant, grade and serial fields to distinguish copies.
2. Import: prepare the [CSV template](examples/epack-template.csv), preview it, and import. Reusing stable source IDs skips existing records without overwriting edits.
3. Open a card: update location or sold status; record price evidence with currency and reference, or set a manual estimate.
4. Manual inventory / Manual pricing: use Recalculate saved sale evidence for recent exact sold observations. Review evidence and history on the card.
5. Data & backup: create a consistent SQLite backup, then copy it to a separate drive.

## Documentation

- [Next steps / API handoff](docs/NEXT_STEPS.md)
- [Deferred cross-market arbitrage design](docs/CROSS_MARKET_ARBITRAGE.md) and [backlog issue #99](https://github.com/robcross42/hockey-card-companion/issues/99)
- [Project overview](docs/PROJECT_OVERVIEW.md), [architecture](docs/ARCHITECTURE.md), [data model and restore](docs/DATA_MODEL.md)
- [e-Pack import](docs/EPACK_IMPORT.md), [pricing](docs/PRICING.md), [eBay](docs/providers/EBAY.md), [COMC](docs/providers/COMC.md)
- [Validation and acceptance steps](docs/VALIDATION.md), [delivery governance](docs/governance/DELIVERY.md), [versioning](docs/VERSIONING.md)
- [Contributing](CONTRIBUTING.md), [security](SECURITY.md), [changelog](CHANGELOG.md)

No credentials, account exports, collection databases or private runtime data belong in this repository. Repository visibility is private; no open-source license is granted.

Overlay Forge governs module changes. The standalone app retains its development commands and historical delivery documentation.
