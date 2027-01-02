//! Durable checkpoints and job intent for COMC synchronization.
mod supervision;
pub use supervision::{JobCategory, JobSummary};

use crate::{
    watch_store::WatchStore,
    activity::{ActivityCount, ActivityReason, ActivitySettings, SalesActivity},
    catalog_index::CatalogIndex, import::OwnedCardReference,
    market::{valid_auction_url, AuctionListing, ListingFormat, MarketCard, MarketView},
    sales::{CardReference, LatestSale, PriceDeferralEvidence, PriceDeferralReason, SalesHistory, SalesObservation},
    search::{validate_product_match, SearchBranch, SearchCriteria},
    InventoryError,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// Existing runs saved phase 2 before inventory captures included catalogue links.
// Phase 5 records that the inventory has been read with the new matcher.
const LEGACY_MATCH_PHASE: u8 = 2;
const MATCH_PHASE: u8 = 5;
const MAX_PAGE_LIMIT: u16 = 100;
const DEFAULT_PAGE_LIMIT: u16 = 25;
const CHECKPOINT_OVERLAP_PERCENT: usize = 95;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Inventory,
    Market,
    MatchOwned,
    Sales,
    Finished,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SalesScope {
    #[default]
    Regular,
    MarketOnly,
    FullCatalogue,
    Watchlist,
    Discovery,
}

impl SalesScope {
    pub fn is_watch(self) -> bool {
        matches!(self, Self::Watchlist | Self::Discovery)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ScanOptions {
    pub page_limit: u16,
    pub activity: ActivitySettings,
}

impl Default for ScanOptions {
    fn default() -> Self { Self { page_limit: DEFAULT_PAGE_LIMIT, activity: ActivitySettings::default() } }
}

impl ScanOptions {
    fn validate(self) -> Result<(), InventoryError> {
        if !(1..=MAX_PAGE_LIMIT).contains(&self.page_limit) {
            return Err(InventoryError::Invalid("Choose a COMC page limit from 1 to 100."));
        }
        self.activity.validate()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketFilter {
    AllListings,
    BuyNow,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[repr(u8)]
pub enum MarketStopReason {
    BaselineCreated = 1,
    CheckpointReached = 2,
    EndOfResults = 3,
    RepeatedPage = 4,
    PageLimit = 5,
}

impl MarketStopReason {
    fn from_saved(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::BaselineCreated),
            2 => Some(Self::CheckpointReached),
            3 => Some(Self::EndOfResults),
            4 => Some(Self::RepeatedPage),
            5 => Some(Self::PageLimit),
            _ => None,
        }
    }
}

/// A provider cooldown applies across manual stops, app restarts and scan scopes.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimitBackoff {
    pub attempt: u32,
    pub retry_at_ms: u64,
}

impl RateLimitBackoff {
    pub fn next(previous: Option<Self>, now_ms: u64, retry_after_ms: u64) -> Self {
        const INITIAL_MS: u64 = 1_250;
        const MAX_BACKOFF_MS: u64 = 75_000;
        const MAX_TIMESTAMP_MS: u64 = 253_402_300_799_999;
        let attempt = previous.map_or(1, |value| value.attempt.saturating_add(1));
        let delay = (INITIAL_MS << (attempt - 1).min(6))
            .min(MAX_BACKOFF_MS)
            .max(retry_after_ms);
        Self {
            attempt,
            retry_at_ms: now_ms.saturating_add(delay).min(MAX_TIMESTAMP_MS),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgress {
    pub phase: Phase,
    pub ended_early: bool,
    pub sales_scope: SalesScope,
    pub owned: usize,
    pub unmatched: usize,
    pub unmatched_items: Vec<String>,
    pub unmatched_auctions: usize,
    pub market_pages: u16,
    pub page_limit: u16,
    pub activity: Option<ActivitySettings>,
    pub market_gap: bool,
    pub market_baseline: bool,
    pub market_stop_reason: Option<MarketStopReason>,
    pub market_matched_listings: Option<usize>,
    pub market_checkpoint_listings: Option<usize>,
    pub searches: Vec<SearchProgress>,
    pub rate_limit: Option<RateLimitBackoff>,
    pub sales_pending: usize,
    pub sales_remaining_at_end: usize,
    pub sales_checked: usize,
    pub sales_skips: usize,
    pub recent_sales_skips: Vec<SalesSkip>,
    pub sales_unchanged: usize,
    pub sales_empty: usize,
    pub sales_added: usize,
    pub sales_below_minimum: usize,
    pub sales_above_maximum: usize,
    pub sales_deferred_price: usize,
    pub sales_inactive: usize,
    pub sales_no_recorded: usize,
    pub sales_low_volume: usize,
    pub sales_deferred_activity: usize,
    pub started_at: String,
    pub updated_at: String,
    #[serde(skip)]
    refresh_owned_links: bool,
    #[serde(skip)]
    market_filter: MarketFilter,
}

#[derive(Clone, Debug)]
pub struct PlannedSearch {
    pub branch: SearchBranch,
    pub label: String,
    pub targeted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProgress {
    pub label: String,
    pub path: String,
    pub pages: u16,
    pub done: bool,
    pub targeted: bool,
    pub broad: bool,
    pub stop_reason: Option<MarketStopReason>,
    pub matched_listings: usize,
    pub checkpoint_listings: usize,
    pub gap: bool,
    pub baseline_created: bool,
    pub listings: usize,
    pub sales_checked: usize,
    pub sales_pending: usize,
    pub sales_below_minimum: usize,
    pub sales_above_maximum: usize,
    pub sales_deferred_price: usize,
    pub sales_inactive: usize,
    pub sales_no_recorded: usize,
    pub sales_low_volume: usize,
    pub sales_deferred_activity: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncJobState {
    #[serde(skip)]
    pub rate_strikes: u32,
    pub active: bool,
    pub retry_attempt: u8,
    pub retry_at_ms: Option<u64>,
    #[serde(skip)]
    pub retry_step: Option<String>,
    pub message: Option<String>,
}

pub enum SyncStep {
    Inventory,
    Market { page: u16, filter: MarketFilter },
    Search { branch_id: i64, page: u16, path: String, broad: bool },
    MatchOwned(String),
    MatchAuction { id: String, url: String },
    Sales {
        id: String,
        url: String,
        head: Option<String>,
        watch_listings: bool,
        price_deferral_eligible: bool,
        activity: Option<ActivitySettings>,
    },
    DeferredSales { id: String },
    Finished,
}

impl SyncStep {
    pub fn retry_key(&self) -> String {
        match self {
            Self::Inventory => "inventory".into(),
            Self::Market { page, .. } => format!("market:{page}"),
            Self::Search { branch_id, page, .. } => format!("search:{branch_id}:{page}"),
            Self::MatchOwned(item) => format!("owned:{item}"),
            Self::MatchAuction { id, .. } => format!("auction:{id}"),
            Self::Sales { id, .. } | Self::DeferredSales { id } => format!("sales:{id}"),
            Self::Finished => "finished".into(),
        }
    }
}

pub struct ComcSync<'a>(pub &'a CatalogIndex);

#[derive(Clone, Copy)]
pub enum SalesSkipReason {
    FetchTimedOut,
    NotFound,
    Gone,
}

impl SalesSkipReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FetchTimedOut => "fetchTimedOut",
            Self::NotFound => "notFound",
            Self::Gone => "gone",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesSkip {
    pub(crate) catalog_id: String,
    pub(crate) reason: String,
}

pub struct SalesCheck {
    pub observation: Option<SalesObservation>,
    pub head: Option<String>,
    pub unchanged: bool,
    pub incremental: bool,
    pub no_sales: bool,
    pub limited: bool,
    pub latest_sale: Option<LatestSale>,
    pub price_deferral_reason: Option<PriceDeferralReason>,
    pub sales_activity: Option<SalesActivity>,
    pub activity_deferral_reason: Option<ActivityReason>,
}

enum DiscoveryReason {
    Price(PriceDeferralReason),
    Activity(ActivityReason),
}

impl DiscoveryReason {
    fn kind(&self) -> &'static str {
        match self { Self::Price(_) => "price", Self::Activity(_) => "activity" }
    }

    fn as_str(&self) -> &'static str {
        match self { Self::Price(reason) => reason.as_str(), Self::Activity(reason) => reason.as_str() }
    }
}

struct DiscoveryDeferral {
    reason: DiscoveryReason,
    recheck_at: String,
}

impl ComcSync<'_> {
    pub fn initialize(&self) -> Result<(), InventoryError> {
        self.0.initialize()?;
        WatchStore(self.0).initialize()?;
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS comc_sync_run (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                generation INTEGER NOT NULL DEFAULT 0,
                phase INTEGER NOT NULL DEFAULT 4,
                ended_early INTEGER NOT NULL DEFAULT 0 CHECK(ended_early IN (0, 1)),
                full_catalogue INTEGER NOT NULL DEFAULT 1 CHECK (full_catalogue IN (0, 1)),
                market_only INTEGER NOT NULL DEFAULT 0 CHECK (market_only IN (0, 1)),
                owned INTEGER NOT NULL DEFAULT 0,
                market_pages INTEGER NOT NULL DEFAULT 0,
                page_limit INTEGER NOT NULL DEFAULT 25 CHECK(page_limit BETWEEN 1 AND 100),
                activity_settings TEXT,
                latest_owned_generation INTEGER,
                market_gap INTEGER NOT NULL DEFAULT 0,
                market_baseline INTEGER NOT NULL DEFAULT 0,
                market_buy_now INTEGER NOT NULL DEFAULT 0 CHECK (market_buy_now IN (0, 1)),
                started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             INSERT OR IGNORE INTO comc_sync_run(id) VALUES (1);
             CREATE TABLE IF NOT EXISTS comc_sync_job (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                active INTEGER NOT NULL DEFAULT 0 CHECK(active IN (0, 1)),
                retry_attempt INTEGER NOT NULL DEFAULT 0 CHECK(retry_attempt BETWEEN 0 AND 255),
                retry_at_ms INTEGER CHECK(retry_at_ms >= 0),
                retry_step TEXT,
                message TEXT
             );
             INSERT OR IGNORE INTO comc_sync_job(id) VALUES (1);
             CREATE TABLE IF NOT EXISTS comc_sync_market_progress (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                stop_reason INTEGER,
                matched_listings INTEGER NOT NULL,
                checkpoint_listings INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_sync_rate_limit (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                attempt INTEGER NOT NULL CHECK(attempt > 0),
                retry_at_ms INTEGER NOT NULL CHECK(retry_at_ms >= 0)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_owned (
                id_card INTEGER PRIMARY KEY AUTOINCREMENT,
                item_id TEXT NOT NULL UNIQUE,
                catalog_id TEXT,
                source_url TEXT,
                seen_generation INTEGER NOT NULL,
                attempted_generation INTEGER
             );
             CREATE INDEX IF NOT EXISTS comc_sync_owned_catalog ON comc_sync_owned(catalog_id);
             CREATE TABLE IF NOT EXISTS comc_sync_market (
                source_url TEXT PRIMARY KEY,
                catalog_id TEXT NOT NULL,
                card TEXT NOT NULL,
                observed_at TEXT NOT NULL,
                first_seen_generation INTEGER
             );
             CREATE INDEX IF NOT EXISTS comc_sync_market_catalog ON comc_sync_market(catalog_id);
             CREATE TABLE IF NOT EXISTS comc_sync_market_checkpoint (
                source_url TEXT PRIMARY KEY
             );
             CREATE TABLE IF NOT EXISTS comc_sync_market_filter_checkpoint (
                buy_now INTEGER NOT NULL CHECK (buy_now IN (0, 1)),
                source_url TEXT NOT NULL,
                PRIMARY KEY (buy_now, source_url)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_market_seen (
                source_url TEXT PRIMARY KEY,
                page INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_sync_search_plan (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                generation INTEGER NOT NULL,
                search_key TEXT NOT NULL,
                path TEXT NOT NULL,
                label TEXT NOT NULL,
                targeted INTEGER NOT NULL CHECK(targeted IN (0, 1)),
                broad INTEGER NOT NULL CHECK(broad IN (0, 1)),
                pages INTEGER NOT NULL DEFAULT 0 CHECK(pages BETWEEN 0 AND 100),
                stop_reason INTEGER,
                matched_listings INTEGER NOT NULL DEFAULT 0,
                checkpoint_listings INTEGER NOT NULL DEFAULT 0,
                gap INTEGER NOT NULL DEFAULT 0,
                baseline_created INTEGER NOT NULL DEFAULT 0,
                listings INTEGER NOT NULL DEFAULT 0 CHECK(listings >= 0),
                sales_checked INTEGER NOT NULL DEFAULT 0 CHECK(sales_checked >= 0),
                sales_pending INTEGER NOT NULL DEFAULT 0 CHECK(sales_pending >= 0),
                sales_below_minimum INTEGER NOT NULL DEFAULT 0 CHECK(sales_below_minimum >= 0),
                sales_above_maximum INTEGER NOT NULL DEFAULT 0 CHECK(sales_above_maximum >= 0),
                sales_deferred_price INTEGER NOT NULL DEFAULT 0 CHECK(sales_deferred_price >= 0),
                sales_inactive INTEGER NOT NULL DEFAULT 0 CHECK(sales_inactive >= 0),
                sales_no_recorded INTEGER NOT NULL DEFAULT 0 CHECK(sales_no_recorded >= 0),
                sales_low_volume INTEGER NOT NULL DEFAULT 0 CHECK(sales_low_volume >= 0),
                sales_deferred_activity INTEGER NOT NULL DEFAULT 0 CHECK(sales_deferred_activity >= 0),
                UNIQUE(generation, search_key)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_search_seen (
                branch_id INTEGER NOT NULL REFERENCES comc_sync_search_plan(id) ON DELETE CASCADE,
                source_url TEXT NOT NULL,
                catalog_id TEXT NOT NULL,
                card TEXT NOT NULL,
                observed_at TEXT NOT NULL,
                page INTEGER NOT NULL,
                PRIMARY KEY(branch_id, source_url)
             );
             CREATE INDEX IF NOT EXISTS comc_sync_search_seen_catalog
                ON comc_sync_search_seen(catalog_id, branch_id);
             CREATE TABLE IF NOT EXISTS comc_sync_search_checkpoint (
                search_key TEXT NOT NULL,
                source_url TEXT NOT NULL,
                PRIMARY KEY(search_key, source_url)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_search_results (
                search_key TEXT NOT NULL,
                source_url TEXT NOT NULL,
                catalog_id TEXT NOT NULL,
                card TEXT NOT NULL,
                observed_at TEXT NOT NULL,
                PRIMARY KEY(search_key, source_url)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_auction_catalog (
                catalog_id TEXT PRIMARY KEY,
                source_url TEXT,
                first_seen_generation INTEGER,
                sales_checked_at TEXT
             );
             CREATE TABLE IF NOT EXISTS comc_sync_search_auction_seen (
                branch_id INTEGER NOT NULL REFERENCES comc_sync_search_plan(id) ON DELETE CASCADE,
                listing_url TEXT NOT NULL,
                catalog_id TEXT NOT NULL,
                title TEXT NOT NULL,
                bid_cents INTEGER,
                observed_at TEXT NOT NULL,
                page INTEGER NOT NULL,
                PRIMARY KEY(branch_id, listing_url)
             );
             CREATE INDEX IF NOT EXISTS comc_sync_search_auction_seen_catalog
                ON comc_sync_search_auction_seen(catalog_id, branch_id);
             CREATE TABLE IF NOT EXISTS comc_sync_search_auction_match (
                catalog_id TEXT PRIMARY KEY,
                listing_url TEXT NOT NULL,
                source_url TEXT,
                attempted INTEGER NOT NULL DEFAULT 0 CHECK(attempted IN (0, 1))
             );
             CREATE TABLE IF NOT EXISTS comc_sync_search_auction_results (
                search_key TEXT NOT NULL,
                listing_url TEXT NOT NULL,
                catalog_id TEXT NOT NULL,
                source_url TEXT,
                title TEXT NOT NULL,
                bid_cents INTEGER,
                observed_at TEXT NOT NULL,
                PRIMARY KEY(search_key, listing_url)
             );
             CREATE INDEX IF NOT EXISTS comc_sync_search_auction_results_catalog
                ON comc_sync_search_auction_results(catalog_id, search_key);
             CREATE TABLE IF NOT EXISTS comc_sync_sales_head (
                catalog_id TEXT PRIMARY KEY,
                head TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_sync_sales_queue (
                catalog_id TEXT PRIMARY KEY,
                source_url TEXT NOT NULL,
                checked_at TEXT,
                unchanged INTEGER NOT NULL DEFAULT 0,
                no_sales INTEGER NOT NULL DEFAULT 0,
                sales_added INTEGER NOT NULL DEFAULT 0,
                below_minimum INTEGER NOT NULL DEFAULT 0 CHECK(below_minimum IN (0, 1)),
                above_maximum INTEGER NOT NULL DEFAULT 0 CHECK(above_maximum IN (0, 1)),
                deferred_price INTEGER NOT NULL DEFAULT 0 CHECK(deferred_price IN (0, 1)),
                activity_reason TEXT CHECK(activity_reason IN ('inactive','noRecordedSales','lowVolume'))
             );
             CREATE TABLE IF NOT EXISTS comc_sync_timeout_revisit (
                catalog_id TEXT PRIMARY KEY,
                source_url TEXT NOT NULL,
                generation INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_sync_sales_skips (
                generation INTEGER NOT NULL,
                catalog_id TEXT NOT NULL,
                reason TEXT NOT NULL CHECK(reason IN ('fetchTimedOut','notFound','gone')),
                skipped_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(generation, catalog_id)
             );
             CREATE TABLE IF NOT EXISTS comc_sync_deferred_sales (
                catalog_id TEXT PRIMARY KEY,
                source_url TEXT NOT NULL,
                deferred_generation INTEGER NOT NULL,
                deferred_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             CREATE TABLE IF NOT EXISTS comc_sync_price_deferral (
                source_url TEXT PRIMARY KEY,
                catalog_id TEXT NOT NULL,
                sold_on TEXT NOT NULL,
                price_cents INTEGER NOT NULL CHECK(price_cents >= 0),
                checked_at TEXT NOT NULL,
                recheck_at TEXT NOT NULL,
                reason TEXT NOT NULL CHECK(
                    (reason = 'belowMinimum' AND price_cents < 100)
                    OR (reason = 'aboveMaximum' AND price_cents > 25000)
                )
             );
             CREATE INDEX IF NOT EXISTS comc_sync_price_deferral_catalog
                ON comc_sync_price_deferral(catalog_id);
             CREATE TABLE IF NOT EXISTS comc_sync_discovery_deferral (
                catalog_id TEXT PRIMARY KEY,
                source_url TEXT NOT NULL,
                kind TEXT NOT NULL CHECK(kind IN ('price','activity')),
                reason TEXT NOT NULL,
                recheck_at TEXT NOT NULL,
                CHECK((kind = 'price' AND reason IN ('belowMinimum','aboveMaximum'))
                   OR (kind = 'activity' AND reason IN ('inactive','noRecordedSales','lowVolume')))
             );
             CREATE INDEX IF NOT EXISTS comc_sync_sales_pending
                 ON comc_sync_sales_queue(checked_at, catalog_id);",
        )?;
        SalesHistory::initialize_activity_storage(&tx)?;
        SalesHistory::initialize_condition_storage(&tx)?;
        let has_scope: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('comc_sync_run') WHERE name = 'full_catalogue')",
            [],
            |row| row.get(0),
        )?;
        if !has_scope {
            // Runs saved before scope selection used the full catalogue.
            tx.execute_batch(
                "ALTER TABLE comc_sync_run ADD COLUMN full_catalogue INTEGER NOT NULL DEFAULT 1
                 CHECK (full_catalogue IN (0, 1));",
            )?;
        }
        let has_market_only: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('comc_sync_run') WHERE name = 'market_only')",
            [],
            |row| row.get(0),
        )?;
        if !has_market_only {
            tx.execute_batch(
                "ALTER TABLE comc_sync_run ADD COLUMN market_only INTEGER NOT NULL DEFAULT 0
                 CHECK (market_only IN (0, 1));",
            )?;
        }
        let has_first_seen: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('comc_sync_market') WHERE name = 'first_seen_generation')",
            [],
            |row| row.get(0),
        )?;
        if !has_first_seen {
            tx.execute_batch("ALTER TABLE comc_sync_market ADD COLUMN first_seen_generation INTEGER;")?;
        }
        let has_market_filter: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('comc_sync_run') WHERE name = 'market_buy_now')",
            [],
            |row| row.get(0),
        )?;
        if !has_market_filter {
            // An unfinished run and its saved checkpoint still belong to the unfiltered search.
            tx.execute_batch(
                "ALTER TABLE comc_sync_run ADD COLUMN market_buy_now INTEGER NOT NULL DEFAULT 0
                 CHECK (market_buy_now IN (0, 1));
                 INSERT OR IGNORE INTO comc_sync_market_filter_checkpoint(buy_now, source_url)
                     SELECT 0, source_url FROM comc_sync_market_checkpoint;",
            )?;
        }
        // A saved run retains the old 100-page limit. New scans explicitly
        // capture their selected options, and old checked rows are real visits.
        let mut migrate_activity = false;
        for (table, column, migration) in [
            ("comc_sync_run", "ended_early", "ALTER TABLE comc_sync_run ADD COLUMN ended_early INTEGER NOT NULL DEFAULT 0 CHECK(ended_early IN (0, 1));"),
            ("comc_sync_run", "page_limit", "ALTER TABLE comc_sync_run ADD COLUMN page_limit INTEGER NOT NULL DEFAULT 100 CHECK(page_limit BETWEEN 1 AND 100);"),
            ("comc_sync_run", "latest_owned_generation", "ALTER TABLE comc_sync_run ADD COLUMN latest_owned_generation INTEGER;"),
            ("comc_sync_run", "activity_settings", "ALTER TABLE comc_sync_run ADD COLUMN activity_settings TEXT;"),
            ("comc_sync_sales_queue", "below_minimum", "ALTER TABLE comc_sync_sales_queue ADD COLUMN below_minimum INTEGER NOT NULL DEFAULT 0 CHECK(below_minimum IN (0, 1));"),
            ("comc_sync_sales_queue", "above_maximum", "ALTER TABLE comc_sync_sales_queue ADD COLUMN above_maximum INTEGER NOT NULL DEFAULT 0 CHECK(above_maximum IN (0, 1));"),
            ("comc_sync_sales_queue", "deferred_price", "ALTER TABLE comc_sync_sales_queue ADD COLUMN deferred_price INTEGER NOT NULL DEFAULT 0 CHECK(deferred_price IN (0, 1));"),
            ("comc_sync_sales_queue", "activity_reason", "ALTER TABLE comc_sync_sales_queue ADD COLUMN activity_reason TEXT CHECK(activity_reason IN ('inactive','noRecordedSales','lowVolume'));"),
            ("comc_sync_search_plan", "sales_below_minimum", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_below_minimum INTEGER NOT NULL DEFAULT 0 CHECK(sales_below_minimum >= 0);"),
            ("comc_sync_search_plan", "sales_above_maximum", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_above_maximum INTEGER NOT NULL DEFAULT 0 CHECK(sales_above_maximum >= 0);"),
            ("comc_sync_search_plan", "sales_deferred_price", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_deferred_price INTEGER NOT NULL DEFAULT 0 CHECK(sales_deferred_price >= 0);"),
            ("comc_sync_search_plan", "sales_inactive", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_inactive INTEGER NOT NULL DEFAULT 0 CHECK(sales_inactive >= 0);"),
            ("comc_sync_search_plan", "sales_no_recorded", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_no_recorded INTEGER NOT NULL DEFAULT 0 CHECK(sales_no_recorded >= 0);"),
            ("comc_sync_search_plan", "sales_low_volume", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_low_volume INTEGER NOT NULL DEFAULT 0 CHECK(sales_low_volume >= 0);"),
            ("comc_sync_search_plan", "sales_deferred_activity", "ALTER TABLE comc_sync_search_plan ADD COLUMN sales_deferred_activity INTEGER NOT NULL DEFAULT 0 CHECK(sales_deferred_activity >= 0);"),
        ] {
            let exists: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
                params![table, column], |row| row.get(0),
            )?;
            if !exists {
                tx.execute_batch(migration)?;
                migrate_activity |= table == "comc_sync_run" && column == "activity_settings";
            }
        }
        tx.execute(
            "UPDATE comc_sync_run SET latest_owned_generation = (SELECT max(seen_generation) FROM comc_sync_owned)
             WHERE id = 1 AND latest_owned_generation IS NULL",
            [],
        )?;
        let has_captures: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'comc_sales_captures' AND type = 'table')",
            [], |row| row.get(0),
        )?;
        if has_captures {
            tx.execute_batch("CREATE INDEX IF NOT EXISTS comc_sales_captures_by_source ON comc_sales_captures(source_file, captured_at);")?;
        }
        if migrate_activity { Self::backfill_no_recorded_sales(&tx)?; }
        supervision::initialize(&tx)?;
        Self::retain_fixed_price_run(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// A successful old no-sales check is evidence at its original check time.
    /// Do not seed owned/full cards or cards with any recorded catalogue history.
    fn backfill_no_recorded_sales(tx: &Transaction<'_>) -> Result<(), InventoryError> {
        let candidates = {
            let mut statement = tx.prepare(
                "SELECT catalog_id, source_url, checked_at, date(checked_at,'localtime')
                 FROM comc_sync_sales_queue WHERE no_sales = 1 AND checked_at IS NOT NULL
                   AND deferred_price = 0 AND date(checked_at,'localtime') IS NOT NULL
                   AND julianday(checked_at) <= julianday('now')",
            )?;
            let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?,
                row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?)))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let settings = ActivitySettings::default();
        for (id, source, checked_at, as_of) in candidates {
            let Ok(source) = Self::price_source(&id, &source) else { continue; };
            if !Self::price_deferral_eligible(tx, &id)?
                || SalesHistory::has_recorded_sales(tx, &id)?
                || SalesHistory::stored_activity(tx, &source, &id)?.is_some()
            {
                continue;
            }
            let activity = SalesActivity {
                as_of, latest_sale_on: None, no_recorded_sales: true,
                counts: vec![
                    ActivityCount { days: 7, count: 0, complete: true },
                    ActivityCount { days: 30, count: 0, complete: true },
                ],
            };
            if !activity.valid() { continue; }
            let reason = ActivityReason::NoRecordedSales;
            SalesHistory::save_activity_at_in_transaction(
                tx, &source, &id, &activity, Some(reason), Some(settings.cooldown_days(reason)), &checked_at,
            )?;
        }
        Ok(())
    }

    /// Upgrade the original implicit mixed-format broad scan without replaying its
    /// captured pages. Explicit targeted auction searches keep their own work.
    fn retain_fixed_price_run(tx: &Transaction<'_>) -> Result<(), InventoryError> {
        let mixed = SearchCriteria { auction: true, buy_now: true, ..SearchCriteria::default() };
        let mixed = mixed.branches()?.into_iter().next().ok_or(InventoryError::Unavailable)?;
        let previous: Option<(i64, bool, u8)> = tx.query_row(
            "SELECT p.id, p.stop_reason IS NOT NULL, r.phase
             FROM comc_sync_search_plan p JOIN comc_sync_run r ON p.generation = r.generation
             WHERE p.search_key = ?1 AND p.broad = 1 AND p.targeted = 0",
            [&mixed.key], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).optional()?;
        let Some((branch_id, complete, phase)) = previous else { return Ok(()); };
        if complete {
            Self::copy_fixed_results(tx, &mixed.key)?;
        }
        if phase == 4 {
            return Ok(());
        }
        // If a previous run already reached sales, remove only unchecked IDs
        // queued exclusively by the implicit auction branch. Owned and other
        // explicitly selected search cards are still eligible.
        tx.execute(
            "DELETE FROM comc_sync_sales_queue AS q WHERE q.checked_at IS NULL
             AND q.catalog_id IN (
                 SELECT catalog_id FROM comc_sync_search_auction_seen WHERE branch_id = ?1
                 UNION SELECT catalog_id FROM comc_sync_search_seen
                 WHERE branch_id = ?1 AND json_extract(card, '$.format') = 'auction'
             )
             AND NOT EXISTS (SELECT 1 FROM comc_sync_owned o JOIN comc_sync_run r
                 ON o.seen_generation = r.generation
                 WHERE r.market_only = 0 AND o.catalog_id = q.catalog_id)
             AND NOT EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.catalog_id = q.catalog_id
                 AND (s.branch_id <> ?1 OR json_extract(s.card, '$.format') <> 'auction'))
             AND NOT EXISTS (SELECT 1 FROM comc_sync_search_auction_seen a
                 WHERE a.catalog_id = q.catalog_id AND a.branch_id <> ?1)",
            [branch_id],
        )?;
        tx.execute("DELETE FROM comc_sync_search_auction_seen WHERE branch_id = ?1", [branch_id])?;
        tx.execute(
            "DELETE FROM comc_sync_search_seen WHERE branch_id = ?1 AND json_extract(card, '$.format') = 'auction'",
            [branch_id],
        )?;
        tx.execute(
            "DELETE FROM comc_sync_search_auction_match WHERE NOT EXISTS (
                 SELECT 1 FROM comc_sync_search_auction_seen s
                 WHERE s.catalog_id = comc_sync_search_auction_match.catalog_id
             )",
            [],
        )?;
        tx.execute(
            "UPDATE comc_sync_search_plan SET
                 label = 'Recently Added Hockey (Buy Now results)',
                 listings = (SELECT count(*) FROM comc_sync_search_seen WHERE branch_id = ?1),
                 sales_checked = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.checked_at IS NOT NULL AND q.deferred_price = 0
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_below_minimum = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.below_minimum = 1
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_above_maximum = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.above_maximum = 1
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_deferred_price = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.deferred_price = 1
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id))
                     + (SELECT count(*) FROM comc_sync_discovery_deferral d WHERE d.kind = 'price'
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = d.catalog_id)),
                 sales_inactive = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.activity_reason = 'inactive'
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_no_recorded = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.activity_reason = 'noRecordedSales'
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_low_volume = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.activity_reason = 'lowVolume'
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id)),
                 sales_deferred_activity = (SELECT count(*) FROM comc_sync_discovery_deferral d WHERE d.kind = 'activity'
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = d.catalog_id)),
                 sales_pending = (SELECT count(*) FROM comc_sync_sales_queue q WHERE q.checked_at IS NULL
                     AND EXISTS (SELECT 1 FROM comc_sync_search_seen s WHERE s.branch_id = ?1 AND s.catalog_id = q.catalog_id))
             WHERE id = ?1",
            [branch_id],
        )?;
        Ok(())
    }

    fn copy_fixed_results(tx: &Transaction<'_>, mixed_key: &str) -> Result<(), InventoryError> {
        let fixed = SearchCriteria::default().branches()?.into_iter().next().ok_or(InventoryError::Unavailable)?;
        if fixed.key == mixed_key {
            return Ok(());
        }
        // The captured fixed-price listings remain browseable. The new native
        // Buy Now scope establishes its own checkpoint on the next new scan.
        let already_captured: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_sync_search_results WHERE search_key = ?1)",
            [&fixed.key], |row| row.get(0),
        )?;
        if !already_captured {
            tx.execute(
                "INSERT INTO comc_sync_search_results(search_key, source_url, catalog_id, card, observed_at)
                 SELECT ?1, source_url, catalog_id, card, observed_at FROM comc_sync_search_results
                 WHERE search_key = ?2 AND json_extract(card, '$.format') <> 'auction'",
                params![fixed.key, mixed_key],
            )?;
        }
        Ok(())
    }

    pub fn start_or_resume(&self, scope: SalesScope) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if Self::start_next_run(&tx, scope, None, ScanOptions::default())? {
            supervision::start(&tx, true)?;
            tx.execute(
                "UPDATE comc_sync_job SET active = 0, retry_attempt = 0,
                    retry_at_ms = NULL, retry_step = NULL, message = NULL WHERE id = 1",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn start_next_run(
        tx: &Transaction<'_>,
        scope: SalesScope,
        searches: Option<Vec<PlannedSearch>>,
        options: ScanOptions,
    ) -> Result<bool, InventoryError> {
        let finished: bool = tx.query_row(
            "SELECT phase = 4 FROM comc_sync_run WHERE id = 1", [], |row| row.get(0),
        )?;
        if !finished { return Ok(false); }
        options.validate()?;
        let activity = serde_json::to_string(&options.activity).map_err(|_| InventoryError::Unavailable)?;
        let started = tx.execute(
            "UPDATE comc_sync_run SET generation = generation + 1,
                 phase = CASE WHEN ?2 THEN 1 ELSE 0 END, ended_early = 0, owned = 0,
                 market_pages = 0, market_gap = 0, market_baseline = 0, full_catalogue = ?1,
                 market_only = ?2,
                 market_buy_now = 1, page_limit = ?3, activity_settings = ?4,
                 started_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP
             WHERE id = 1 AND phase = 4",
            params![
                scope == SalesScope::FullCatalogue,
                scope == SalesScope::MarketOnly || scope.is_watch(),
                if scope == SalesScope::Discovery { 1 } else { options.page_limit },
                activity,
            ],
        )? != 0;
        if started {
            tx.execute_batch(
                "DELETE FROM comc_sync_market_seen;
                 DELETE FROM comc_sync_sales_queue;
                 DELETE FROM comc_sync_discovery_deferral;
                 DELETE FROM comc_sync_market_progress;
                 DELETE FROM comc_sync_search_plan;
                 DELETE FROM comc_sync_search_auction_match;",
            )?;
            if scope.is_watch() {
                if searches.is_some() {
                    return Err(InventoryError::Invalid("Run saved searches separately from player scans."));
                }
                WatchStore::begin(tx, scope)?;
            } else {
                Self::save_search_plan(tx, scope, searches, options.page_limit)?;
            }
        }
        Ok(started)
    }

    fn save_search_plan(
        tx: &Transaction<'_>,
        scope: SalesScope,
        searches: Option<Vec<PlannedSearch>>,
        page_limit: u16,
    ) -> Result<(), InventoryError> {
        if scope == SalesScope::FullCatalogue {
            if searches.is_some_and(|searches| !searches.is_empty()) {
                return Err(InventoryError::Invalid("Full catalogue scan does not take search profiles."));
            }
            return Ok(());
        }
        let searches = match searches {
            Some(searches) => searches,
            None => SearchCriteria::default().branches()?.into_iter().map(|branch| PlannedSearch {
                branch,
                label: "Recently Added Hockey (Buy Now, 2020s)".into(),
                targeted: false,
            }).collect(),
        };
        if searches.is_empty() {
            return Err(InventoryError::Invalid("Select at least one COMC search before scanning."));
        }
        let mut positions = HashMap::<String, usize>::new();
        let mut unique = Vec::<(PlannedSearch, bool)>::new();
        for mut search in searches {
            search.branch.validate()?;
            search.label = search.label.trim().to_owned();
            if search.label.is_empty() || search.label.chars().count() > 200
                || search.label.chars().any(char::is_control)
            {
                return Err(InventoryError::Invalid("Invalid COMC search profile label."));
            }
            if let Some(&position) = positions.get(&search.branch.key) {
                let (existing, broad) = &mut unique[position];
                *broad |= !search.targeted;
                existing.targeted |= search.targeted;
            } else {
                positions.insert(search.branch.key.clone(), unique.len());
                let broad = !search.targeted;
                unique.push((search, broad));
            }
        }
        // The published aggregate page count is u16. A plan must remain
        // representable even if all its branches hit the individual page limit.
        if unique.len() > usize::from(u16::MAX / page_limit) {
            return Err(InventoryError::Invalid("Too many COMC search branches for one scan."));
        }
        let mut insert = tx.prepare(
            "INSERT INTO comc_sync_search_plan(generation, search_key, path, label, targeted, broad)
             SELECT generation, ?1, ?2, ?3, ?4, ?5 FROM comc_sync_run WHERE id = 1",
        )?;
        for (search, broad) in unique {
            insert.execute(params![
                search.branch.key, search.branch.path, search.label, search.targeted, broad,
            ])?;
        }
        Ok(())
    }

    pub fn job_state(&self) -> Result<SyncJobState, InventoryError> {
        Ok(self.0.connection()?.query_row(
            "SELECT active, retry_attempt, retry_at_ms, retry_step, message, rate_strikes
             FROM comc_sync_job JOIN comc_sync_summary USING(id) WHERE id = 1",
            [],
            |row| {
                Ok(SyncJobState {
                    rate_strikes: row.get(5)?,
                    active: row.get(0)?,
                    retry_attempt: row.get(1)?,
                    retry_at_ms: row.get(2)?,
                    retry_step: row.get(3)?,
                    message: row.get(4)?,
                })
            },
        )?)
    }

    pub fn start_job(&self, scope: SalesScope, options: ScanOptions, now_ms: u64) -> Result<(), InventoryError> {
        self.start_job_inner(scope, None, options, now_ms)
    }

    pub fn start_job_with_searches(
        &self,
        scope: SalesScope,
        searches: Vec<PlannedSearch>,
        options: ScanOptions,
        now_ms: u64,
    ) -> Result<(), InventoryError> {
        self.start_job_inner(scope, Some(searches), options, now_ms)
    }

    fn start_job_inner(
        &self,
        scope: SalesScope,
        searches: Option<Vec<PlannedSearch>>,
        options: ScanOptions,
        now_ms: u64,
    ) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let new_run = Self::start_next_run(&tx, scope, searches, options)?;
        supervision::start(&tx, new_run)?;
        tx.execute(
            "UPDATE comc_sync_job SET retry_attempt = 0, retry_at_ms = NULL,
                retry_step = NULL, message = NULL
             WHERE id = 1 AND (retry_at_ms IS NULL OR retry_at_ms <= ?1)",
            [now_ms],
        )?;
        // A manual resume or new run grants a fresh retry budget, while an
        // unexpired provider deadline still applies before the next request.
        tx.execute("UPDATE comc_sync_job SET active = 1, retry_attempt = 0, retry_step = NULL, message = NULL WHERE id = 1", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_job_retry(
        &self,
        attempt: u8,
        retry_at_ms: u64,
        step: &str,
        message: &str,
    ) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE comc_sync_summary SET retries = retries + 1 WHERE id = 1 AND EXISTS (
                SELECT 1 FROM comc_sync_job WHERE active = 1 AND retry_attempt < ?1)",
            [attempt],
        )? != 0 {
            supervision::event(&tx, "retry")?;
        }
        tx.execute(
            "UPDATE comc_sync_job SET retry_attempt = ?1, retry_at_ms = ?2,
                retry_step = ?3, message = CASE WHEN active THEN ?4 ELSE message END WHERE id = 1",
            params![attempt, retry_at_ms, step, message],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn clear_job_retry(&self) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "UPDATE comc_sync_job SET retry_attempt = 0, retry_at_ms = NULL,
                retry_step = NULL, message = NULL WHERE id = 1 AND active = 1",
            [],
        )?;
        Ok(())
    }

    pub fn finish_job(&self) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE comc_sync_job SET active = 0, retry_attempt = 0,
                retry_at_ms = NULL, retry_step = NULL, message = NULL WHERE id = 1 AND active = 1",
            [],
        )? != 0 {
            tx.execute(
                "UPDATE comc_sync_summary SET category = NULL, stopped_at = CURRENT_TIMESTAMP,
                    last_success_at = CURRENT_TIMESTAMP WHERE id = 1", [],
            )?;
            supervision::event(&tx, "completed")?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Cancel paused work in any phase. Keep unchecked sales for later targeted scans.
    pub fn end_sales_run(&self) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let can_end: bool = tx.query_row(
            "SELECT r.phase <> 4 AND j.active = 0 FROM comc_sync_run r
             JOIN comc_sync_job j USING(id) WHERE r.id = 1",
            [], |row| row.get(0),
        )?;
        if !can_end {
            return Err(InventoryError::Invalid("Pause COMC before cancelling an unfinished scan."));
        }
        tx.execute(
            "INSERT INTO comc_sync_deferred_sales(catalog_id, source_url, deferred_generation, deferred_at)
             SELECT q.catalog_id, q.source_url, r.generation, CURRENT_TIMESTAMP
             FROM comc_sync_sales_queue q CROSS JOIN comc_sync_run r
             WHERE r.id = 1 AND q.checked_at IS NULL
             ON CONFLICT(catalog_id) DO UPDATE SET source_url = excluded.source_url,
                 deferred_generation = excluded.deferred_generation, deferred_at = excluded.deferred_at",
            [],
        )?;
        tx.execute(
            "UPDATE comc_sync_run SET phase = 4, ended_early = 1, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [],
        )?;
        tx.execute(
            "UPDATE comc_sync_job SET active = 0, retry_attempt = 0, retry_step = NULL, message = NULL WHERE id = 1",
            [],
        )?;
        tx.execute("UPDATE comc_sync_summary SET category = NULL, stopped_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
        supervision::event(&tx, "cancelled")?;
        tx.commit()?;
        Ok(())
    }

    pub fn progress(&self) -> Result<SyncProgress, InventoryError> {
        let db = self.0.connection()?;
        let mut status = db.query_row(
            "SELECT phase, owned, market_pages, market_gap, market_baseline, started_at, updated_at, full_catalogue, market_buy_now, market_only,
                    stop_reason, matched_listings, checkpoint_listings, attempt, retry_at_ms, page_limit, ended_early
             FROM comc_sync_run LEFT JOIN comc_sync_market_progress USING(id)
             LEFT JOIN comc_sync_rate_limit USING(id) WHERE id = 1",
            [],
            |row| {
                let phase = row.get::<_, u8>(0)?;
                Ok(SyncProgress {
                    phase: match phase {
                        0 => Phase::Inventory,
                        1 => Phase::Market,
                        LEGACY_MATCH_PHASE | MATCH_PHASE => Phase::MatchOwned,
                        3 => Phase::Sales,
                        _ => Phase::Finished,
                    },
                    ended_early: row.get(16)?,
                    sales_scope: if row.get(9)? {
                        SalesScope::MarketOnly
                    } else if row.get(7)? {
                        SalesScope::FullCatalogue
                    } else {
                        SalesScope::Regular
                    },
                    owned: row.get(1)?,
                    market_pages: row.get(2)?,
                    page_limit: row.get(15)?,
                    activity: None,
                    market_gap: row.get(3)?,
                    market_baseline: row.get(4)?,
                    market_stop_reason: row.get::<_, Option<u8>>(10)?.and_then(MarketStopReason::from_saved),
                    market_matched_listings: row.get(11)?,
                    market_checkpoint_listings: row.get(12)?,
                    rate_limit: match row.get::<_, Option<u32>>(13)? {
                        Some(attempt) => Some(RateLimitBackoff { attempt, retry_at_ms: row.get(14)? }),
                        None => None,
                    },
                    started_at: row.get(5)?,
                    updated_at: row.get(6)?,
                    refresh_owned_links: phase == LEGACY_MATCH_PHASE,
                    market_filter: if row.get(8)? {
                        MarketFilter::BuyNow
                    } else {
                        MarketFilter::AllListings
                    },
                    unmatched: 0,
                    unmatched_items: Vec::new(),
                    unmatched_auctions: 0,
                    searches: Vec::new(),
                    sales_pending: 0,
                    sales_remaining_at_end: 0,
                    sales_checked: 0,
                    sales_skips: 0,
                    recent_sales_skips: Vec::new(),
                    sales_unchanged: 0,
                    sales_empty: 0,
                    sales_added: 0,
                    sales_below_minimum: 0,
                    sales_above_maximum: 0,
                    sales_deferred_price: 0,
                    sales_inactive: 0,
                    sales_no_recorded: 0,
                    sales_low_volume: 0,
                    sales_deferred_activity: 0,
                })
            },
        )?;
        if let Some(scope) = WatchStore::current_scope(&db)? {
            status.sales_scope = scope;
            WatchStore::progress(&db, &mut status)?;
            if status.ended_early {
                status.sales_remaining_at_end = status.sales_pending;
                status.sales_pending = 0;
            }
            return Ok(status);
        }
        status.activity = Self::activity_settings(&db)?;
        {
            let mut statement = db.prepare(
                "SELECT p.label, p.path, p.pages, p.targeted, p.broad, p.stop_reason,
                        p.matched_listings, p.checkpoint_listings, p.gap, p.baseline_created,
                        p.listings, p.sales_checked, p.sales_pending,
                        p.sales_below_minimum, p.sales_above_maximum, p.sales_deferred_price,
                        p.sales_inactive, p.sales_no_recorded, p.sales_low_volume, p.sales_deferred_activity
                 FROM comc_sync_search_plan p JOIN comc_sync_run r ON p.generation = r.generation
                 ORDER BY p.id",
            )?;
            status.searches = statement.query_map([], |row| {
                let stop_reason = row.get::<_, Option<u8>>(5)?.and_then(MarketStopReason::from_saved);
                Ok(SearchProgress {
                    label: row.get(0)?,
                    path: row.get(1)?,
                    pages: row.get(2)?,
                    targeted: row.get(3)?,
                    broad: row.get(4)?,
                    done: stop_reason.is_some(),
                    stop_reason,
                    matched_listings: row.get(6)?,
                    checkpoint_listings: row.get(7)?,
                    gap: row.get(8)?,
                    baseline_created: row.get(9)?,
                    listings: row.get(10)?,
                    sales_checked: row.get(11)?,
                    sales_pending: row.get(12)?,
                    sales_below_minimum: row.get(13)?,
                    sales_above_maximum: row.get(14)?,
                    sales_deferred_price: row.get(15)?,
                    sales_inactive: row.get(16)?,
                    sales_no_recorded: row.get(17)?,
                    sales_low_volume: row.get(18)?,
                    sales_deferred_activity: row.get(19)?,
                })
            })?.collect::<Result<Vec<_>, _>>()?;
        }
        if let [search] = status.searches.as_slice() {
            status.market_stop_reason = search.stop_reason;
            status.market_matched_listings = Some(search.matched_listings);
            status.market_checkpoint_listings = Some(search.checkpoint_listings);
        }
        status.unmatched_auctions = db.query_row(
            "SELECT count(*) FROM comc_sync_search_auction_match
             WHERE attempted = 1 AND source_url IS NULL",
            [], |row| row.get(0),
        )?;
        if status.sales_scope != SalesScope::MarketOnly {
            status.unmatched = db.query_row(
                "SELECT count(*) FROM comc_sync_owned
                 WHERE seen_generation = (SELECT generation FROM comc_sync_run) AND catalog_id IS NULL
                   AND attempted_generation = seen_generation",
                [],
                |row| row.get(0),
            )?;
            if status.unmatched > 0 {
                let mut statement = db.prepare(
                    "SELECT item_id FROM comc_sync_owned
                     WHERE seen_generation = (SELECT generation FROM comc_sync_run)
                       AND catalog_id IS NULL AND attempted_generation = seen_generation
                     ORDER BY id_card LIMIT 20",
                )?;
                status.unmatched_items = statement
                    .query_map([], |row| row.get(0))?
                    .collect::<Result<Vec<_>, _>>()?;
            }
        }
        (
            status.sales_pending,
            status.sales_checked,
            status.sales_unchanged,
            status.sales_empty,
            status.sales_added,
            status.sales_below_minimum,
            status.sales_above_maximum,
            status.sales_deferred_price,
            status.sales_inactive,
            status.sales_no_recorded,
            status.sales_low_volume,
            status.sales_deferred_activity,
        ) = db.query_row(
            "SELECT count(*) - count(checked_at), count(checked_at) - coalesce(sum(deferred_price), 0),
                    coalesce(sum(unchanged), 0), coalesce(sum(no_sales), 0),
                    coalesce(sum(sales_added), 0), coalesce(sum(below_minimum), 0),
                    coalesce(sum(above_maximum), 0), coalesce(sum(deferred_price), 0)
                        + (SELECT count(*) FROM comc_sync_discovery_deferral WHERE kind = 'price'),
                    coalesce(sum(activity_reason = 'inactive'), 0),
                    coalesce(sum(activity_reason = 'noRecordedSales'), 0),
                    coalesce(sum(activity_reason = 'lowVolume'), 0),
                    (SELECT count(*) FROM comc_sync_discovery_deferral WHERE kind = 'activity')
             FROM comc_sync_sales_queue",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                ))
            },
        )?;
        status.sales_skips = db.query_row(
            "SELECT count(*) FROM comc_sync_sales_skips WHERE generation =
             (SELECT generation FROM comc_sync_run WHERE id = 1)", [], |row| row.get(0),
        )?;
        status.sales_checked = status.sales_checked.saturating_sub(status.sales_skips);
        if status.sales_skips > 0 {
            let mut statement = db.prepare(
                "SELECT catalog_id, reason FROM comc_sync_sales_skips WHERE generation =
                 (SELECT generation FROM comc_sync_run WHERE id = 1)
                 ORDER BY skipped_at DESC, catalog_id LIMIT 20",
            )?;
            status.recent_sales_skips = statement.query_map([], |row| Ok(SalesSkip {
                catalog_id: row.get(0)?,
                reason: row.get(1)?,
            }))?.collect::<Result<Vec<_>, _>>()?;
        }
        if status.ended_early {
            status.sales_remaining_at_end = status.sales_pending;
            status.sales_pending = 0;
        }
        Ok(status)
    }

    fn activity_settings(db: &Connection) -> Result<Option<ActivitySettings>, InventoryError> {
        let saved: Option<String> = db.query_row(
            "SELECT activity_settings FROM comc_sync_run WHERE id = 1",
            [], |row| row.get(0),
        )?;
        saved.map(|json| {
            let settings: ActivitySettings = serde_json::from_str(&json)
                .map_err(|_| InventoryError::Invalid("Invalid saved COMC activity settings."))?;
            settings.validate()?;
            Ok(settings)
        }).transpose()
    }

    pub fn rate_limit(&self) -> Result<Option<RateLimitBackoff>, InventoryError> {
        Ok(self.0.connection()?.query_row(
            "SELECT attempt, retry_at_ms FROM comc_sync_rate_limit WHERE id = 1",
            [],
            |row| Ok(RateLimitBackoff { attempt: row.get(0)?, retry_at_ms: row.get(1)? }),
        ).optional()?)
    }

    pub fn save_rate_limit(&self, backoff: RateLimitBackoff) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO comc_sync_rate_limit(id, attempt, retry_at_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET attempt = excluded.attempt, retry_at_ms = excluded.retry_at_ms",
            params![backoff.attempt, backoff.retry_at_ms],
        )?;
        if tx.execute(
            "UPDATE comc_sync_summary SET blocked = blocked + 1, rate_strikes = rate_strikes + 1,
                retries = retries + (rate_strikes < 3)
             WHERE id = 1 AND EXISTS (SELECT 1 FROM comc_sync_job WHERE active = 1)", [],
        )? != 0 {
            supervision::event(&tx, JobCategory::RateLimit.name())?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_rate_limit(&self) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM comc_sync_rate_limit WHERE id = 1", [])?;
        tx.execute("UPDATE comc_sync_summary SET rate_strikes = 0 WHERE id = 1", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn next(&self) -> Result<SyncStep, InventoryError> {
        let progress = self.progress()?;
        let db = self.0.connection()?;
        match progress.phase {
            Phase::Inventory => Ok(SyncStep::Inventory),
            Phase::Market if progress.searches.is_empty() => {
                let page = progress.market_pages.saturating_add(1);
                if !(1..=progress.page_limit).contains(&page) {
                    return Err(InventoryError::Invalid("Invalid COMC market page checkpoint."));
                }
                Ok(SyncStep::Market { page, filter: progress.market_filter })
            }
            Phase::Market => {
                let (branch_id, branch, page, broad) = db.query_row(
                    "SELECT p.id, p.search_key, p.path, p.pages + 1, p.broad
                     FROM comc_sync_search_plan p JOIN comc_sync_run r ON p.generation = r.generation
                     WHERE p.stop_reason IS NULL ORDER BY p.id LIMIT 1",
                    [], |row| Ok((row.get::<_, i64>(0)?, SearchBranch {
                        key: row.get(1)?, path: row.get(2)?,
                    }, row.get::<_, u16>(3)?, row.get::<_, bool>(4)?)),
                ).optional()?.ok_or(InventoryError::Invalid("No unfinished COMC search branch."))?;
                branch.validate()?;
                if !(1..=progress.page_limit).contains(&page) {
                    return Err(InventoryError::Invalid("Invalid COMC search page checkpoint."));
                }
                Ok(SyncStep::Search { branch_id, page, path: branch.path, broad })
            }
            Phase::MatchOwned if progress.sales_scope.is_watch() => {
                WatchStore::prepare(&db, progress.sales_scope)?;
                self.next()
            }
            Phase::Sales if progress.sales_scope.is_watch() => WatchStore::next(&db),
            Phase::MatchOwned if progress.refresh_owned_links => Ok(SyncStep::Inventory),
            Phase::MatchOwned => {
                let tx = db.unchecked_transaction()?;
                if progress.sales_scope != SalesScope::MarketOnly {
                    let item = tx.query_row(
                        "SELECT o.item_id FROM comc_sync_owned o JOIN comc_sync_run r ON r.id = 1
                         WHERE o.seen_generation = r.generation AND o.catalog_id IS NULL
                           AND (o.attempted_generation IS NULL OR o.attempted_generation <> r.generation)
                         ORDER BY o.id_card LIMIT 1",
                        [], |row| row.get(0),
                    ).optional()?;
                    if let Some(item) = item {
                        return Ok(SyncStep::MatchOwned(item));
                    }
                }
                loop {
                    let pending = tx.query_row(
                        "SELECT catalog_id, listing_url FROM comc_sync_search_auction_match
                         WHERE attempted = 0 ORDER BY catalog_id LIMIT 1",
                        [], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                    ).optional()?;
                    let Some((id, url)) = pending else { break; };
                    if let Some(source) = Self::known_catalogue_url(&tx, &id)? {
                        Self::record_auction_match(&tx, &id, Some(&source))?;
                    } else {
                        if !valid_auction_url(&url) {
                            return Err(InventoryError::Invalid("Invalid saved COMC auction URL."));
                        }
                        tx.commit()?;
                        return Ok(SyncStep::MatchAuction { id, url });
                    }
                }
                if progress.sales_scope != SalesScope::MarketOnly {
                    tx.execute_batch(
                        "INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
                             SELECT o.catalog_id, o.source_url
                             FROM comc_sync_owned o JOIN comc_sync_run r ON r.id = 1
                             WHERE seen_generation = generation AND catalog_id IS NOT NULL
                             ORDER BY id_card;",
                    )?;
                }
                match progress.sales_scope {
                    SalesScope::FullCatalogue => tx.execute_batch(
                        "INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
                             SELECT catalog_id, source_url FROM comc_index_cards WHERE sport = 'Hockey';
                         INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
                             SELECT catalog_id, source_url FROM comc_sync_market
                             WHERE json_extract(card, '$.format') <> 'auction' ORDER BY observed_at DESC;",
                    )?,
                    SalesScope::Regular | SalesScope::MarketOnly if progress.searches.is_empty() => tx.execute_batch(
                        "INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
                             SELECT m.catalog_id, m.source_url FROM comc_sync_market m
                             JOIN comc_sync_run r ON r.id = 1
                             WHERE m.first_seen_generation = r.generation OR (
                                 EXISTS (SELECT 1 FROM comc_sync_market_seen s WHERE s.source_url = m.source_url)
                                 AND (
                                    EXISTS (SELECT 1 FROM comc_sync_price_deferral d
                                        WHERE d.source_url = m.source_url AND d.catalog_id = m.catalog_id)
                                    OR EXISTS (SELECT 1 FROM comc_sync_sales_activity a
                                        WHERE a.source_url = m.source_url AND a.catalog_id = m.catalog_id
                                          AND a.deferral_reason IS NOT NULL)
                                 )
                             );",
                    )?,
                    SalesScope::Regular | SalesScope::MarketOnly => Self::queue_search_sales(&tx)?,
                    SalesScope::Watchlist | SalesScope::Discovery => return Err(InventoryError::Unavailable),
                }
                if progress.sales_scope != SalesScope::FullCatalogue {
                    Self::prune_discovery_deferrals(&tx, progress.activity)?;
                }
                tx.execute("UPDATE comc_sync_run SET phase = 3, updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
                tx.commit()?;
                self.next()
            }
            Phase::Sales => {
                let tx = db.unchecked_transaction()?;
                let next = tx.query_row(
                        "SELECT q.catalog_id, q.source_url, h.head FROM comc_sync_sales_queue q
                     LEFT JOIN comc_sync_sales_head h ON q.catalog_id = h.catalog_id
                     WHERE q.checked_at IS NULL ORDER BY q.catalog_id LIMIT 1",
                        [],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get(2)?)),
                    ).optional()?;
                if let Some((id, url, head)) = next {
                    let price_deferral_eligible = Self::price_deferral_eligible(&tx, &id)?;
                    let activity = if price_deferral_eligible { progress.activity } else { None };
                    if price_deferral_eligible {
                        if let Some(deferral) = Self::discovery_deferral(&tx, &id, &url, activity)? {
                            Self::record_discovery_deferral(&tx, &id, &url, &deferral)?;
                            tx.execute("UPDATE comc_sync_run SET updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
                            tx.commit()?;
                            return Ok(SyncStep::DeferredSales { id });
                        }
                    }
                    tx.commit()?;
                    return Ok(SyncStep::Sales { id, url, head, watch_listings: false, price_deferral_eligible, activity });
                }
                tx.execute("UPDATE comc_sync_run SET phase = 4, updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
                tx.commit()?;
                Ok(SyncStep::Finished)
            }
            Phase::Finished => Ok(SyncStep::Finished),
        }
    }

    fn queue_search_sales(tx: &Transaction<'_>) -> Result<(), InventoryError> {
        // Auction URLs identify their product only after catalogue resolution.
        // Recheck saved discovery rows as well before creating the sales queue.
        {
            let mut statement = tx.prepare(
                "SELECT p.search_key, seen.source_url FROM comc_sync_search_seen seen
                 JOIN comc_sync_search_plan p ON p.id = seen.branch_id
                 JOIN comc_sync_run r ON p.generation = r.generation
                 UNION ALL
                 SELECT p.search_key, resolved.source_url FROM comc_sync_search_auction_seen seen
                 JOIN comc_sync_search_auction_match resolved ON resolved.catalog_id = seen.catalog_id
                 JOIN comc_sync_search_plan p ON p.id = seen.branch_id
                 JOIN comc_sync_run r ON p.generation = r.generation
                 WHERE resolved.source_url IS NOT NULL",
            )?;
            for row in statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
                let (key, source) = row?;
                validate_product_match(&key, &source)?;
            }
        }
        tx.execute_batch(
            "INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
             SELECT seen.catalog_id, seen.source_url FROM comc_sync_search_seen seen
             JOIN comc_sync_search_plan p ON p.id = seen.branch_id
             JOIN comc_sync_run r ON p.generation = r.generation
             WHERE p.targeted = 1 OR (p.broad = 1 AND (
                EXISTS (SELECT 1 FROM comc_sync_market m WHERE m.catalog_id = seen.catalog_id AND m.first_seen_generation = r.generation)
                OR EXISTS (SELECT 1 FROM comc_sync_auction_catalog a WHERE a.catalog_id = seen.catalog_id
                    AND (a.first_seen_generation = r.generation OR (a.first_seen_generation IS NOT NULL
                         AND a.source_url IS NOT NULL AND a.sales_checked_at IS NULL)))
                OR EXISTS (SELECT 1 FROM comc_sync_price_deferral d
                    WHERE d.source_url = seen.source_url AND d.catalog_id = seen.catalog_id)
                OR EXISTS (SELECT 1 FROM comc_sync_sales_activity a
                    WHERE a.source_url = seen.source_url AND a.catalog_id = seen.catalog_id
                      AND a.deferral_reason IS NOT NULL)
             ))
             ORDER BY length(seen.source_url), p.id, seen.source_url;
             INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
             SELECT seen.catalog_id, resolved.source_url FROM comc_sync_search_auction_seen seen
             JOIN comc_sync_search_auction_match resolved ON resolved.catalog_id = seen.catalog_id
             JOIN comc_sync_search_plan p ON p.id = seen.branch_id
             JOIN comc_sync_run r ON p.generation = r.generation
             WHERE resolved.source_url IS NOT NULL AND (p.targeted = 1 OR (p.broad = 1 AND (
                EXISTS (SELECT 1 FROM comc_sync_market m WHERE m.catalog_id = seen.catalog_id AND m.first_seen_generation = r.generation)
                OR EXISTS (SELECT 1 FROM comc_sync_auction_catalog a WHERE a.catalog_id = seen.catalog_id
                    AND (a.first_seen_generation = r.generation OR (a.first_seen_generation IS NOT NULL
                         AND a.source_url IS NOT NULL AND a.sales_checked_at IS NULL)))
                OR EXISTS (SELECT 1 FROM comc_sync_price_deferral d
                    WHERE d.source_url = resolved.source_url AND d.catalog_id = seen.catalog_id)
                OR EXISTS (SELECT 1 FROM comc_sync_sales_activity a
                    WHERE a.source_url = resolved.source_url AND a.catalog_id = seen.catalog_id
                      AND a.deferral_reason IS NOT NULL)
             )))
             ORDER BY length(resolved.source_url), p.id, seen.listing_url;
             INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
             SELECT t.catalog_id, t.source_url FROM comc_sync_timeout_revisit t
             WHERE EXISTS (SELECT 1 FROM comc_sync_search_plan WHERE broad = 1)
             ORDER BY t.generation, t.catalog_id LIMIT 20;
             UPDATE comc_sync_search_plan SET sales_checked = 0, sales_below_minimum = 0,
                sales_above_maximum = 0, sales_deferred_price = 0, sales_inactive = 0,
                sales_no_recorded = 0, sales_low_volume = 0, sales_deferred_activity = 0, sales_pending = (
                SELECT count(*) FROM comc_sync_sales_queue q
                WHERE EXISTS (SELECT 1 FROM comc_sync_search_seen seen
                              WHERE seen.branch_id = comc_sync_search_plan.id AND seen.catalog_id = q.catalog_id)
                   OR EXISTS (SELECT 1 FROM comc_sync_search_auction_seen seen
                              WHERE seen.branch_id = comc_sync_search_plan.id AND seen.catalog_id = q.catalog_id)
             ) WHERE generation = (SELECT generation FROM comc_sync_run WHERE id = 1);",
        )?;
        Ok(())
    }

    fn price_deferral_eligible(tx: &Transaction<'_>, id: &str) -> Result<bool, InventoryError> {
        Ok(tx.query_row(
            "SELECT r.full_catalogue = 0 AND NOT EXISTS (
                SELECT 1 FROM comc_sync_owned o WHERE o.catalog_id = ?1
                  AND o.seen_generation = CASE WHEN r.market_only = 1
                      THEN r.latest_owned_generation ELSE r.generation END
             ) FROM comc_sync_run r WHERE r.id = 1",
            [id], |row| row.get(0),
        )?)
    }

    fn price_source(id: &str, source: &str) -> Result<String, InventoryError> {
        let reference = CardReference::from_market_url(source)?;
        if reference.catalog_id != id {
            return Err(InventoryError::Invalid("The COMC card URL does not match the queued catalogue card."));
        }
        reference.source_url.ok_or(InventoryError::Unavailable)
    }

    fn record_price_deferral(
        tx: &Transaction<'_>, id: &str, source: &str, evidence: &PriceDeferralEvidence,
    ) -> Result<(), InventoryError> {
        if !evidence.valid() {
            return Err(InventoryError::Invalid("Invalid COMC price deferral evidence."));
        }
        tx.execute(
            "INSERT INTO comc_sync_price_deferral(source_url, catalog_id, sold_on, price_cents, checked_at, recheck_at, reason, raw_only)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)
             ON CONFLICT(source_url) DO UPDATE SET catalog_id = excluded.catalog_id, sold_on = excluded.sold_on,
                price_cents = excluded.price_cents, checked_at = excluded.checked_at,
                recheck_at = excluded.recheck_at, reason = excluded.reason, raw_only = excluded.raw_only",
            params![source, id, evidence.sold_on, evidence.price_cents, evidence.checked_at,
                evidence.recheck_at, evidence.reason.as_str()],
        )?;
        Ok(())
    }

    fn defer_from_saved_price(
        tx: &Transaction<'_>, id: &str, source: &str,
    ) -> Result<Option<DiscoveryDeferral>, InventoryError> {
        let stored = tx.query_row(
            "SELECT sold_on, price_cents, checked_at, recheck_at, reason,
                    coalesce(julianday(recheck_at) > julianday('now')
                        AND julianday(checked_at) <= julianday('now'), 0)
             FROM comc_sync_price_deferral WHERE source_url = ?1 AND catalog_id = ?2 AND raw_only = 1",
            params![source, id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?, row.get::<_, bool>(5)?)),
        ).optional()?;
        if let Some((sold_on, price_cents, checked_at, recheck_at, reason, still_valid)) = stored {
            // An expired saved marker always triggers a fresh read. Do not renew
            // its expiry by reinterpreting an older history capture.
            if !still_valid { return Ok(None); }
            let Some(reason) = PriceDeferralReason::from_saved(&reason) else { return Ok(None); };
            let evidence = PriceDeferralEvidence { sold_on, price_cents, checked_at, recheck_at, reason };
            if !evidence.valid() { return Ok(None); }
            if SalesHistory::price_deferral_superseded(tx, source, id, &evidence)? {
                // Keep the expired marker so retrying this queued step still requires
                // current evidence instead of falling back to the contradicted capture.
                tx.execute("UPDATE comc_sync_price_deferral SET recheck_at = CURRENT_TIMESTAMP WHERE source_url = ?1", [&source])?;
                return Ok(None);
            }
            return Ok(Some(DiscoveryDeferral {
                reason: DiscoveryReason::Price(reason),
                recheck_at: evidence.recheck_at,
            }));
        }
        if let Some(evidence) = SalesHistory::recent_price_deferral(tx, source, id)? {
            Self::record_price_deferral(tx, id, source, &evidence)?;
            return Ok(Some(DiscoveryDeferral {
                reason: DiscoveryReason::Price(evidence.reason),
                recheck_at: evidence.recheck_at,
            }));
        }
        Ok(None)
    }

    fn discovery_deferral(
        tx: &Transaction<'_>, id: &str, source: &str, settings: Option<ActivitySettings>,
    ) -> Result<Option<DiscoveryDeferral>, InventoryError> {
        let source = Self::price_source(id, source)?;
        if CardReference::from_market_url(&source)?.condition().is_some() { return Ok(None); }
        if let Some(price) = Self::defer_from_saved_price(tx, id, &source)? {
            return Ok(Some(price));
        }
        let Some(settings) = settings else { return Ok(None); };
        let Some(stored) = SalesHistory::stored_activity(tx, &source, id)? else { return Ok(None); };
        let Some(reason) = settings.assess(&stored.evidence) else { return Ok(None); };
        let days = settings.cooldown_days(reason);
        if days == 0 { return Ok(None); }
        // Use the current rule with the original verified check timestamp. A
        // repeat discovery cannot extend the deadline by skipping the card.
        let deadline: Option<String> = tx.query_row(
            "SELECT CASE WHEN julianday(?1,?2) > julianday('now')
                          AND julianday(?1) <= julianday('now')
                         THEN strftime('%Y-%m-%dT%H:%M:%fZ',?1,?2) END",
            params![stored.checked_at, format!("+{days} days")], |row| row.get(0),
        )?;
        let Some(recheck_at) = deadline else { return Ok(None); };
        if SalesHistory::activity_superseded(tx, &source, id, &stored.checked_at)? {
            return Ok(None);
        }
        // An otherwise unrestricted prior visit may establish this discovery
        // rule. Save its original evidence and timestamp with the applied
        // policy so later broad re-encounters and Browse see the same deadline.
        if stored.deferral_reason != Some(reason)
            || stored.recheck_at.as_deref() != Some(recheck_at.as_str())
        {
            SalesHistory::save_activity_at_in_transaction(
                tx, &source, id, &stored.evidence, Some(reason), Some(days), &stored.checked_at,
            )?;
        }
        Ok(Some(DiscoveryDeferral { reason: DiscoveryReason::Activity(reason), recheck_at }))
    }

    fn prune_discovery_deferrals(
        tx: &Transaction<'_>, settings: Option<ActivitySettings>,
    ) -> Result<(), InventoryError> {
        let candidates = {
            let mut statement = tx.prepare(
                "SELECT catalog_id, source_url FROM comc_sync_sales_queue WHERE checked_at IS NULL",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for (id, source) in candidates {
            if Self::price_deferral_eligible(tx, &id)? {
                if let Some(deferral) = Self::discovery_deferral(tx, &id, &source, settings)? {
                    Self::record_discovery_deferral(tx, &id, &source, &deferral)?;
                }
            }
        }
        Ok(())
    }

    fn record_discovery_deferral(
        tx: &Transaction<'_>, id: &str, source: &str, deferral: &DiscoveryDeferral,
    ) -> Result<(), InventoryError> {
        if tx.execute(
            "DELETE FROM comc_sync_sales_queue WHERE catalog_id = ?1 AND checked_at IS NULL",
            [id],
        )? == 0 {
            return Ok(());
        }
        let source = Self::price_source(id, source)?;
        tx.execute(
            "INSERT INTO comc_sync_discovery_deferral(catalog_id, source_url, kind, reason, recheck_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, source, deferral.reason.kind(), deferral.reason.as_str(), deferral.recheck_at],
        )?;
        tx.execute("DELETE FROM comc_sync_deferred_sales WHERE catalog_id = ?1", [id])?;
        tx.execute(
            "UPDATE comc_sync_search_plan SET sales_pending = sales_pending - 1,
                sales_deferred_price = sales_deferred_price + ?2,
                sales_deferred_activity = sales_deferred_activity + ?3
             WHERE generation = (SELECT generation FROM comc_sync_run WHERE id = 1)
               AND id IN (SELECT branch_id FROM comc_sync_search_seen WHERE catalog_id = ?1
                          UNION SELECT branch_id FROM comc_sync_search_auction_seen WHERE catalog_id = ?1)",
            params![id, deferral.reason.kind() == "price", deferral.reason.kind() == "activity"],
        )?;
        Ok(())
    }

    pub fn save_inventory(&self, items: &[OwnedCardReference]) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction()?;
        let mut save = tx.prepare(
            "INSERT INTO comc_sync_owned(id_card, item_id, catalog_id, source_url, seen_generation)
             SELECT CASE WHEN EXISTS(SELECT 1 FROM comc_sync_owned) THEN NULL ELSE 0 END,
                    ?1, ?2, ?3, generation FROM comc_sync_run WHERE id = 1
             ON CONFLICT(item_id) DO UPDATE SET
                 seen_generation = excluded.seen_generation,
                 catalog_id = coalesce(excluded.catalog_id, comc_sync_owned.catalog_id),
                 source_url = coalesce(excluded.source_url, comc_sync_owned.source_url)",
        )?;
        for item in items {
            save.execute(params![
                item.item_id,
                item.card.as_ref().map(|card| &card.catalog_id),
                item.card.as_ref().and_then(|card| card.source_url.as_deref()),
            ])?;
        }
        drop(save);
        // Retry misses recorded by the older matcher once, when the upgraded
        // run reads inventory again. Keep the existing market checkpoint.
        tx.execute(
            "UPDATE comc_sync_owned SET attempted_generation = NULL
             WHERE catalog_id IS NULL
               AND attempted_generation = (SELECT generation FROM comc_sync_run WHERE phase = ?1)",
            [LEGACY_MATCH_PHASE],
        )?;
        tx.execute(
            "UPDATE comc_sync_run SET phase = CASE WHEN phase = ?1 THEN ?2 ELSE 1 END,
                 owned = ?3, latest_owned_generation = generation,
                 updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            params![LEGACY_MATCH_PHASE, MATCH_PHASE, items.len()],
        )?;
        supervision::event(&tx, "inventorySaved")?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_market_page(
        &self,
        number: u16,
        market: Option<MarketView>,
        next: bool,
    ) -> Result<(), InventoryError> {
        let has_cards = market.is_some();
        let mut db = self.0.connection()?;
        let tx = db.transaction()?;
        let (buy_now, page_limit): (bool, u16) = tx.query_row(
            "SELECT market_buy_now, page_limit FROM comc_sync_run r WHERE id = 1 AND phase = 1
               AND market_pages + 1 = ?1 AND ?1 BETWEEN 1 AND page_limit AND NOT EXISTS (
                    SELECT 1 FROM comc_sync_search_plan p WHERE p.generation = r.generation
               )",
            [number],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?.ok_or(InventoryError::Invalid("Stale COMC market page."))?;
        let player_scan = WatchStore::current_scope(&tx)?.is_some();
        let baseline: usize = tx.query_row(
            "SELECT count(*) FROM comc_sync_market_filter_checkpoint WHERE buy_now = ?1",
            [buy_now],
            |row| row.get(0),
        )?;
        let mut new_on_page = false;
        if let Some(market) = market {
            market.validate()?;
            for card in market.cards {
                if player_scan {
                    WatchStore::observe(&tx, &card, &market.captured_at)?;
                } else {
                    Self::persist_market_card(&tx, &card, &market.captured_at)?;
                }
                new_on_page |= tx.execute(
                    "INSERT OR IGNORE INTO comc_sync_market_seen(source_url, page) VALUES (?1, ?2)",
                    params![card.source_url, number],
                )? == 1;
            }
        }
        let overlap: usize = tx.query_row(
            "SELECT count(*) FROM comc_sync_market_seen
                JOIN comc_sync_market_filter_checkpoint USING(source_url)
                WHERE buy_now = ?1",
            [buy_now], |row| row.get(0),
        )?;
        let required_overlap = (baseline * CHECKPOINT_OVERLAP_PERCENT).div_ceil(100);
        let checkpoint_reached = baseline != 0 && overlap >= required_overlap;
        let baseline_created = !player_scan && baseline == 0 && has_cards;
        let reason = if baseline_created {
            Some(MarketStopReason::BaselineCreated)
        } else if !player_scan && checkpoint_reached {
            Some(MarketStopReason::CheckpointReached)
        } else if !next {
            Some(MarketStopReason::EndOfResults)
        } else if has_cards && !new_on_page {
            Some(MarketStopReason::RepeatedPage)
        } else if number >= page_limit {
            Some(MarketStopReason::PageLimit)
        } else {
            None
        };
        let done = reason.is_some();
        let gap = !player_scan && done && !baseline_created && !checkpoint_reached;
        if !player_scan && done && (!gap || buy_now) {
            tx.execute(
                "DELETE FROM comc_sync_market_filter_checkpoint
                 WHERE buy_now = ?1 AND EXISTS (SELECT 1 FROM comc_sync_market_seen)",
                [buy_now],
            )?;
            tx.execute(
                "INSERT INTO comc_sync_market_filter_checkpoint(buy_now, source_url)
                 SELECT ?1, source_url FROM comc_sync_market_seen
                 WHERE page = (SELECT min(page) FROM comc_sync_market_seen)",
                [buy_now],
            )?;
        }
        tx.execute(
            "UPDATE comc_sync_run SET phase = ?1, market_pages = ?2, market_gap = ?3,
                 market_baseline = ?4, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            params![if done { MATCH_PHASE } else { 1 }, number, gap, baseline_created],
        )?;
        tx.execute(
            "INSERT INTO comc_sync_market_progress(id, stop_reason, matched_listings, checkpoint_listings)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET stop_reason = excluded.stop_reason,
                 matched_listings = excluded.matched_listings,
                 checkpoint_listings = excluded.checkpoint_listings",
            params![reason.map(|value| value as u8), overlap, baseline],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn persist_market_card(
        tx: &Transaction<'_>,
        card: &MarketCard,
        observed_at: &str,
    ) -> Result<(String, String), InventoryError> {
        let reference = CardReference::from_market_url(&card.source_url)?;
        let data = serde_json::to_string(card).map_err(|_| InventoryError::Unavailable)?;
        tx.execute(
            "INSERT INTO comc_sync_market(source_url, catalog_id, card, observed_at, first_seen_generation)
             SELECT ?1, ?2, ?3, ?4,
                 CASE WHEN NOT EXISTS (SELECT 1 FROM comc_sync_market WHERE catalog_id = ?2)
                       AND NOT EXISTS (SELECT 1 FROM comc_sync_auction_catalog WHERE catalog_id = ?2)
                      THEN generation END
             FROM comc_sync_run WHERE id = 1
             ON CONFLICT(source_url) DO UPDATE SET card = excluded.card, observed_at = excluded.observed_at",
            params![card.source_url, reference.catalog_id, data, observed_at],
        )?;
        if let Some(source) = reference.source_url.as_deref().filter(|source| source.starts_with("https://www.comc.com/Cards/Hockey/")) {
            tx.execute(
                "UPDATE comc_sync_auction_catalog SET source_url = coalesce(source_url, ?2)
                 WHERE catalog_id = ?1 AND source_url IS NULL",
                params![reference.catalog_id, source],
            )?;
            Self::record_auction_match(tx, &reference.catalog_id, Some(source))?;
        }
        Ok((reference.catalog_id, data))
    }

    pub fn save_search_page(
        &self,
        branch_id: i64,
        number: u16,
        market: Option<MarketView>,
        next: bool,
        auctions: Vec<AuctionListing>,
    ) -> Result<(), InventoryError> {
        if !(1..=MAX_PAGE_LIMIT).contains(&number) || auctions.len() > 500 {
            return Err(InventoryError::Invalid("Invalid COMC search result page."));
        }
        if let Some(market) = &market { market.validate()?; }
        for auction in &auctions { auction.validate()?; }
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (key, targeted, broad, previous_listings, page_limit): (String, bool, bool, usize, u16) = tx.query_row(
            "SELECT p.search_key, p.targeted, p.broad, p.listings, r.page_limit
             FROM comc_sync_search_plan p JOIN comc_sync_run r ON p.generation = r.generation
             WHERE r.phase = 1 AND p.id = ?1 AND p.stop_reason IS NULL AND p.pages + 1 = ?2 AND ?2 <= r.page_limit
               AND p.id = (SELECT min(id) FROM comc_sync_search_plan WHERE generation = r.generation AND stop_reason IS NULL)",
            params![branch_id, number],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).optional()?.ok_or(InventoryError::Invalid("Stale COMC search page."))?;
        if let Some(market) = &market {
            for card in &market.cards {
                validate_product_match(&key, &card.source_url)?;
            }
        }
        let include_auctions = targeted && !key.split(',').any(|option| option == "fb");
        let has_cards = market.as_ref().is_some_and(|market| market.cards.iter().any(
            |card| include_auctions || card.format != ListingFormat::Auction
        )) || include_auctions && !auctions.is_empty();
        let mut new_listings = 0_usize;
        if let Some(market) = market {
            for card in market.cards.into_iter().filter(|card| include_auctions || card.format != ListingFormat::Auction) {
                let (catalog_id, data) = Self::persist_market_card(&tx, &card, &market.captured_at)?;
                let inserted = tx.execute(
                    "INSERT OR IGNORE INTO comc_sync_search_seen
                     (branch_id, source_url, catalog_id, card, observed_at, page) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![branch_id, card.source_url, catalog_id, data, market.captured_at, number],
                )?;
                new_listings += inserted;
                if inserted == 0 {
                    tx.execute(
                        "UPDATE comc_sync_search_seen SET card = ?3, observed_at = ?4
                         WHERE branch_id = ?1 AND source_url = ?2",
                        params![branch_id, card.source_url, data, market.captured_at],
                    )?;
                }
            }
        }
        if include_auctions {
            for auction in auctions {
                new_listings += Self::persist_search_auction(&tx, branch_id, number, &auction)?;
            }
        }
        let listings = previous_listings + new_listings;
        let (baseline, overlap): (usize, usize) = tx.query_row(
            "WITH seen(source_url) AS (
                SELECT source_url FROM comc_sync_search_seen WHERE branch_id = ?1
                UNION SELECT listing_url FROM comc_sync_search_auction_seen WHERE branch_id = ?1
             )
             SELECT count(*), count(seen.source_url) FROM comc_sync_search_checkpoint checkpoint
             LEFT JOIN seen USING(source_url) WHERE checkpoint.search_key = ?2",
            params![branch_id, key], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let required_overlap = (baseline * CHECKPOINT_OVERLAP_PERCENT).div_ceil(100);
        let checkpoint_reached = baseline != 0 && overlap >= required_overlap;
        // A first broad run and every targeted run fill their bounded search.
        // On later broad scans only, prior-page overlap can end the branch early.
        let reason = if broad && !targeted && checkpoint_reached {
            Some(MarketStopReason::CheckpointReached)
        } else if !next {
            Some(MarketStopReason::EndOfResults)
        } else if has_cards && new_listings == 0 {
            Some(MarketStopReason::RepeatedPage)
        } else if number >= page_limit {
            Some(MarketStopReason::PageLimit)
        } else {
            None
        };
        let gap = reason.is_some() && broad && baseline != 0 && !checkpoint_reached;
        let baseline_created = reason.is_some() && baseline == 0 && listings > 0;
        if reason.is_some() {
            Self::finish_search_branch(&tx, branch_id, &key, targeted, !gap && (listings > 0 || !broad))?;
            if broad && !targeted {
                Self::copy_fixed_results(&tx, &key)?;
            }
        }
        tx.execute(
            "UPDATE comc_sync_search_plan SET pages = ?2, stop_reason = ?3, matched_listings = ?4,
                checkpoint_listings = ?5, gap = ?6, baseline_created = ?7, listings = ?8 WHERE id = ?1",
            params![branch_id, number, reason.map(|value| value as u8), overlap, baseline, gap, baseline_created, listings],
        )?;
        tx.execute(
            "UPDATE comc_sync_run SET phase = CASE WHEN EXISTS (
                SELECT 1 FROM comc_sync_search_plan WHERE generation = comc_sync_run.generation AND stop_reason IS NULL
             ) THEN 1 ELSE ?1 END,
             market_pages = (SELECT coalesce(sum(pages), 0) FROM comc_sync_search_plan WHERE generation = comc_sync_run.generation),
             market_gap = EXISTS (SELECT 1 FROM comc_sync_search_plan WHERE generation = comc_sync_run.generation AND broad = 1 AND gap = 1),
             market_baseline = EXISTS (SELECT 1 FROM comc_sync_search_plan WHERE generation = comc_sync_run.generation AND broad = 1 AND baseline_created = 1),
             updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [MATCH_PHASE],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn finish_search_branch(
        tx: &Transaction<'_>, branch_id: i64, key: &str, targeted: bool, replace_checkpoint: bool,
    ) -> Result<(), InventoryError> {
        // Targeted results retain fixed-price observations across completed
        // branches. The live run and checkpoint still use only its seen rows.
        if !targeted {
            tx.execute("DELETE FROM comc_sync_search_results WHERE search_key = ?1", [key])?;
        }
        tx.execute(
            "INSERT INTO comc_sync_search_results(search_key, source_url, catalog_id, card, observed_at)
             SELECT ?1, source_url, catalog_id, card, observed_at FROM comc_sync_search_seen WHERE branch_id = ?2
             ON CONFLICT(search_key, source_url) DO UPDATE SET
                catalog_id = excluded.catalog_id, card = excluded.card, observed_at = excluded.observed_at
             WHERE excluded.observed_at >= comc_sync_search_results.observed_at",
            params![key, branch_id],
        )?;
        tx.execute("DELETE FROM comc_sync_search_auction_results WHERE search_key = ?1", [key])?;
        tx.execute(
            "INSERT INTO comc_sync_search_auction_results
             (search_key, listing_url, catalog_id, source_url, title, bid_cents, observed_at)
             SELECT ?1, seen.listing_url, seen.catalog_id, resolved.source_url, seen.title, seen.bid_cents, seen.observed_at
             FROM comc_sync_search_auction_seen seen JOIN comc_sync_search_auction_match resolved USING(catalog_id)
             WHERE seen.branch_id = ?2",
            params![key, branch_id],
        )?;
        if replace_checkpoint {
            tx.execute("DELETE FROM comc_sync_search_checkpoint WHERE search_key = ?1", [key])?;
            tx.execute(
                "WITH seen(source_url, page) AS (
                    SELECT source_url, page FROM comc_sync_search_seen WHERE branch_id = ?2
                    UNION SELECT listing_url, page FROM comc_sync_search_auction_seen WHERE branch_id = ?2
                 )
                 INSERT INTO comc_sync_search_checkpoint(search_key, source_url)
                 SELECT ?1, source_url FROM seen WHERE page = (SELECT min(page) FROM seen)",
                params![key, branch_id],
            )?;
        }
        Ok(())
    }

    fn persist_search_auction(
        tx: &Transaction<'_>, branch_id: i64, page: u16, auction: &AuctionListing,
    ) -> Result<usize, InventoryError> {
        tx.execute(
            "INSERT OR IGNORE INTO comc_sync_auction_catalog(catalog_id, first_seen_generation)
             SELECT ?1, CASE WHEN NOT EXISTS (SELECT 1 FROM comc_sync_market WHERE catalog_id = ?1)
                          THEN generation END FROM comc_sync_run WHERE id = 1",
            [&auction.catalog_id],
        )?;
        let inserted_match = tx.execute(
            "INSERT OR IGNORE INTO comc_sync_search_auction_match(catalog_id, listing_url) VALUES (?1, ?2)",
            params![auction.catalog_id, auction.listing_url],
        )?;
        if inserted_match > 0 {
            if let Some(source) = Self::known_catalogue_url(tx, &auction.catalog_id)? {
                Self::record_auction_match(tx, &auction.catalog_id, Some(&source))?;
            }
        }
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO comc_sync_search_auction_seen
             (branch_id, listing_url, catalog_id, title, bid_cents, observed_at, page)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![branch_id, auction.listing_url, auction.catalog_id, auction.title,
                auction.bid_cents, auction.captured_at, page],
        )?;
        if inserted == 0 && tx.execute(
            "UPDATE comc_sync_search_auction_seen SET title = ?4, bid_cents = ?5, observed_at = ?6
             WHERE branch_id = ?1 AND listing_url = ?2 AND catalog_id = ?3",
            params![branch_id, auction.listing_url, auction.catalog_id, auction.title,
                auction.bid_cents, auction.captured_at],
        )? == 0 {
            return Err(InventoryError::Invalid("COMC changed the catalogue card for an observed auction."));
        }
        Ok(inserted)
    }

    fn known_catalogue_url(tx: &Transaction<'_>, id: &str) -> Result<Option<String>, InventoryError> {
        let canonical = |source: &str| {
            CardReference::from_market_url(source).ok()
                .filter(|reference| reference.catalog_id == id)
                .and_then(|reference| reference.source_url)
                .filter(|source| source.starts_with("https://www.comc.com/Cards/Hockey/"))
        };
        {
            let mut statement = tx.prepare(
                "SELECT source_url FROM comc_sync_auction_catalog WHERE catalog_id = ?1 AND source_url IS NOT NULL
                 UNION ALL SELECT source_url FROM comc_index_cards WHERE catalog_id = ?1 AND sport = 'Hockey'
                 UNION ALL SELECT source_url FROM comc_sync_market WHERE catalog_id = ?1
                 UNION ALL SELECT source_url FROM comc_sync_owned WHERE catalog_id = ?1 AND source_url IS NOT NULL",
            )?;
            for candidate in statement.query_map([id], |row| row.get::<_, String>(0))? {
                if let Some(source) = canonical(&candidate?) { return Ok(Some(source)); }
            }
        }
        let has_sales_cards: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'comc_sales_cards')",
            [], |row| row.get(0),
        )?;
        if has_sales_cards {
            let candidate = tx.query_row(
                "SELECT source_url FROM comc_sales_cards WHERE catalog_id = ?1",
                [id], |row| row.get::<_, String>(0),
            ).optional()?;
            if let Some(source) = candidate.as_deref().and_then(canonical) { return Ok(Some(source)); }
        }
        // Sales databases saved before the catalogue URL table was introduced
        // still retain the source card URL on their captures.
        let has_legacy_sales: bool = tx.query_row(
            "SELECT count(*) = 2 FROM sqlite_schema WHERE type = 'table'
             AND name IN ('comc_sales_captures', 'comc_sales_observations')",
            [], |row| row.get(0),
        )?;
        if has_legacy_sales {
            let mut statement = tx.prepare(
                "SELECT DISTINCT c.source_url FROM comc_sales_observations o
                 JOIN comc_sales_captures c USING(capture_sha256) WHERE o.catalog_id = ?1",
            )?;
            for candidate in statement.query_map([id], |row| row.get::<_, String>(0))? {
                if let Some(source) = canonical(&candidate?) { return Ok(Some(source)); }
            }
        }
        Ok(None)
    }

    fn record_auction_match(
        tx: &Transaction<'_>, id: &str, source: Option<&str>,
    ) -> Result<(), InventoryError> {
        let changed = tx.execute(
            "UPDATE comc_sync_search_auction_match SET source_url = ?2, attempted = 1
             WHERE catalog_id = ?1 AND attempted = 0",
            params![id, source],
        )?;
        if changed > 0 {
            if let Some(source) = source {
                tx.execute(
                    "UPDATE comc_sync_auction_catalog SET source_url = ?2 WHERE catalog_id = ?1",
                    params![id, source],
                )?;
                // Only enrich this run's already-completed branch results. An unfinished
                // branch continues to display its prior complete result until replacement.
                tx.execute(
                    "UPDATE comc_sync_search_auction_results SET source_url = ?2 WHERE catalog_id = ?1
                       AND search_key IN (SELECT p.search_key FROM comc_sync_search_plan p
                        JOIN comc_sync_run r ON p.generation = r.generation WHERE p.stop_reason IS NOT NULL)",
                    params![id, source],
                )?;
            }
        }
        Ok(())
    }

    pub fn save_auction_match(&self, id: &str, source: Option<&str>) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM comc_sync_search_auction_match m
             JOIN comc_sync_run r ON r.id = 1 WHERE m.catalog_id = ?1 AND m.attempted = 0 AND r.phase = ?2)",
            params![id, MATCH_PHASE], |row| row.get(0),
        )?;
        if !pending {
            return Err(InventoryError::Invalid("Stale COMC auction match."));
        }
        let source = source.map(CardReference::from_market_url).transpose()?;
        if source.as_ref().is_some_and(|reference| reference.catalog_id != id
            || !reference.source_url.as_deref().is_some_and(|url| url.starts_with("https://www.comc.com/Cards/Hockey/"))) {
            return Err(InventoryError::Invalid("The COMC auction links to a different catalogue card."));
        }
        Self::record_auction_match(&tx, id, source.as_ref().and_then(|reference| reference.source_url.as_deref()))?;
        tx.execute("UPDATE comc_sync_run SET updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_match(&self, item: &str, source: Option<&str>) -> Result<(), InventoryError> {
        let card = source.and_then(|url| CardReference::from_market_url(url).ok());
        self.0.connection()?.execute(
            "UPDATE comc_sync_owned SET attempted_generation = (SELECT generation FROM comc_sync_run),
                 catalog_id = ?2, source_url = ?3 WHERE item_id = ?1",
            params![item, card.as_ref().map(|value| &value.catalog_id), card.as_ref().and_then(|value| value.source_url.as_deref())],
        )?;
        Ok(())
    }

    pub fn save_sales(&self, id: &str, url: &str, check: SalesCheck) -> Result<(), InventoryError> {
        self.save_card_read(id, url, check, None)
    }

    pub fn save_card_read(
        &self, id: &str, url: &str, check: SalesCheck, listings: Option<crate::watchlist::Listings>,
    ) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        // Save observations and their checkpoint together so a retry cannot lose
        // the added-row count after importing sales but before recording progress.
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if WatchStore::current_scope(&tx)?.is_some() {
            WatchStore::complete(&tx, id, url, Ok((check, listings)))?;
            tx.commit()?;
            return Ok(());
        }
        let pending: Option<(bool, String)> = tx
            .query_row(
                "SELECT checked_at IS NULL, source_url FROM comc_sync_sales_queue WHERE catalog_id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let source = match pending {
            Some((true, source)) if source == url => Self::price_source(id, &source)?,
            Some((true, _)) => return Err(InventoryError::Invalid("Stale COMC sales URL.")),
            Some((false, _)) => return Ok(()),
            None => {
                return Err(InventoryError::Invalid("The COMC sales check is no longer queued."));
            }
        };
        if check.latest_sale.as_ref().is_some_and(|latest| !latest.valid())
            || check.no_sales && check.latest_sale.is_some()
        {
            return Err(InventoryError::Invalid("Invalid latest COMC sale evidence."));
        }
        let eligible = Self::price_deferral_eligible(&tx, id)?;
        let latest_reason = check.latest_sale.as_ref().and_then(LatestSale::deferral_reason);
        if check.price_deferral_reason.is_some()
            && (!eligible || check.price_deferral_reason != latest_reason)
        {
            return Err(InventoryError::Invalid("The COMC sales prefix does not establish a price deferral."));
        }
        let reason = if eligible { latest_reason } else { None };
        if check.sales_activity.as_ref().is_some_and(|activity| !activity.valid()) {
            return Err(InventoryError::Invalid("Invalid COMC sales activity evidence."));
        }
        let settings = if eligible { Self::activity_settings(&tx)? } else { None };
        let activity_reason = settings.zip(check.sales_activity.as_ref())
            .and_then(|(settings, activity)| settings.assess(activity));
        if check.activity_deferral_reason.is_some() && check.activity_deferral_reason != activity_reason {
            return Err(InventoryError::Invalid("The COMC sales prefix does not establish an activity deferral."));
        }
        // Persist independently established activity evidence even if the price
        // rule takes priority when reporting this visit.
        let activity_outcome = if reason.is_none() { activity_reason } else { None };
        let added = match check.observation {
            Some(observation) => {
                SalesHistory::save_in_transaction(&tx, observation, id)?.added
            }
            None => 0,
        };
        let unchanged = reason.is_none() && activity_outcome.is_none()
            && (check.unchanged || check.incremental && added == 0);
        // A bounded read saves observed rows but leaves the verified history
        // checkpoint in place when overlap could not be established.
        if !check.limited {
            if let Some(head) = check.head.filter(|value| value.len() <= 64 * 1024) {
                tx.execute(
                    "INSERT INTO comc_sync_sales_head(catalog_id, head) VALUES (?1, ?2)
                     ON CONFLICT(catalog_id) DO UPDATE SET head = excluded.head",
                    params![id, head],
                )?;
            } else {
                tx.execute(
                    "DELETE FROM comc_sync_sales_head WHERE catalog_id = ?1",
                    [id],
                )?;
            }
        }
        if let Some(reason) = reason {
            let latest = check.latest_sale.as_ref().ok_or(InventoryError::Unavailable)?;
            let price_cents = latest.deferral_price().ok_or(InventoryError::Unavailable)?;
            let (checked_at, recheck_at) = tx.query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now','+7 days')",
                [], |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            Self::record_price_deferral(&tx, id, &source, &PriceDeferralEvidence {
                sold_on: latest.sold_on.clone(), price_cents, checked_at, recheck_at, reason,
            })?;
        } else {
            // An unrestricted owned/full visit may invalidate an old marker,
            // but never establishes or extends a market-discovery deferral.
            SalesHistory::clear_conflicting_price_deferral(
                &tx, &source, id, check.latest_sale.as_ref(), check.no_sales,
            )?;
        }
        if let Some(activity) = check.sales_activity.as_ref() {
            SalesHistory::save_activity_in_transaction(
                &tx, &source, id, activity, activity_reason,
                settings.zip(activity_reason).map(|(settings, reason)| settings.cooldown_days(reason)),
            )?;
        }
        tx.execute(
            "UPDATE comc_sync_sales_queue SET checked_at = CURRENT_TIMESTAMP, unchanged = ?2, sales_added = ?3,
                no_sales = ?4, below_minimum = ?5, above_maximum = ?6, activity_reason = ?7
             WHERE catalog_id = ?1", params![id, unchanged, added, check.no_sales,
                reason == Some(PriceDeferralReason::BelowMinimum), reason == Some(PriceDeferralReason::AboveMaximum),
                activity_outcome.map(ActivityReason::as_str)],
        )?;
        tx.execute(
            "UPDATE comc_sync_auction_catalog SET sales_checked_at = CURRENT_TIMESTAMP WHERE catalog_id = ?1",
            [id],
        )?;
        tx.execute("DELETE FROM comc_sync_deferred_sales WHERE catalog_id = ?1", [id])?;
        tx.execute("DELETE FROM comc_sync_timeout_revisit WHERE catalog_id = ?1", [id])?;
        Self::advance_search_sales(&tx, id, true, reason, activity_outcome)?;
        tx.execute(
            "UPDATE comc_sync_run SET updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn skip_unavailable_sales(&self, id: &str, url: &str, reason: SalesSkipReason) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if WatchStore::current_scope(&tx)?.is_some() {
            if WatchStore::complete(&tx, id, url, Err(reason))? {
                supervision::event(&tx, reason.as_str())?;
            }
            tx.commit()?;
            return Ok(());
        }
        let changed = tx.execute(
            "UPDATE comc_sync_sales_queue SET checked_at = CURRENT_TIMESTAMP
             WHERE catalog_id = ?1 AND source_url = ?2 AND checked_at IS NULL
               AND EXISTS (SELECT 1 FROM comc_sync_run WHERE id = 1 AND phase = 3)",
            [id, url],
        )?;
        if changed != 0 {
            tx.execute(
                "INSERT INTO comc_sync_sales_skips(generation, catalog_id, reason)
                 SELECT generation, ?1, ?2 FROM comc_sync_run WHERE id = 1",
                params![id, reason.as_str()],
            )?;
            // Allow one later broad run to revisit a first discovery, even if
            // it has scrolled off Recently Added. A second exhaustion consumes it.
            let revisited = tx.execute("DELETE FROM comc_sync_timeout_revisit WHERE catalog_id = ?1", [id])?;
            if revisited == 0 && matches!(reason, SalesSkipReason::FetchTimedOut) {
                tx.execute(
                    "INSERT INTO comc_sync_timeout_revisit(catalog_id, source_url, generation)
                     SELECT q.catalog_id, q.source_url, r.generation
                     FROM comc_sync_sales_queue q JOIN comc_sync_run r ON r.id = 1
                     JOIN comc_sync_market m ON m.catalog_id = q.catalog_id AND m.first_seen_generation = r.generation
                     WHERE q.catalog_id = ?1 AND EXISTS (
                        SELECT 1 FROM comc_sync_search_seen s JOIN comc_sync_search_plan p ON p.id = s.branch_id
                        WHERE p.broad = 1 AND p.generation = r.generation AND s.catalog_id = q.catalog_id
                     ) LIMIT 1",
                    [id],
                )?;
            }
            supervision::event(&tx, reason.as_str())?;
            Self::advance_search_sales(&tx, id, false, None, None)?;
            tx.execute("UPDATE comc_sync_run SET updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn advance_search_sales(
        tx: &Transaction<'_>, id: &str, checked: bool, reason: Option<PriceDeferralReason>, activity: Option<ActivityReason>,
    ) -> Result<(), InventoryError> {
        tx.execute(
            "UPDATE comc_sync_search_plan SET sales_checked = sales_checked + ?7,
                sales_pending = sales_pending - 1,
                sales_below_minimum = sales_below_minimum + ?2,
                sales_above_maximum = sales_above_maximum + ?3,
                sales_inactive = sales_inactive + ?4,
                sales_no_recorded = sales_no_recorded + ?5,
                sales_low_volume = sales_low_volume + ?6
             WHERE generation = (SELECT generation FROM comc_sync_run WHERE id = 1)
               AND id IN (SELECT branch_id FROM comc_sync_search_seen WHERE catalog_id = ?1
                          UNION SELECT branch_id FROM comc_sync_search_auction_seen WHERE catalog_id = ?1)",
            params![id, reason == Some(PriceDeferralReason::BelowMinimum),
                reason == Some(PriceDeferralReason::AboveMaximum),
                activity == Some(ActivityReason::Inactive), activity == Some(ActivityReason::NoRecordedSales),
                activity == Some(ActivityReason::LowVolume), checked],
        )?;
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod recovery_tests;
