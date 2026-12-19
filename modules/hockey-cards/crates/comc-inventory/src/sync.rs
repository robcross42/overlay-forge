//! Durable checkpoints and job intent for COMC synchronization.
use crate::{
    catalog_index::CatalogIndex, import::OwnedCardReference, market::MarketView,
    sales::{CardReference, SalesHistory, SalesObservation},
    InventoryError,
};
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

// Existing runs saved phase 2 before inventory captures included catalogue links.
// Phase 5 records that the inventory has been read with the new matcher.
const LEGACY_MATCH_PHASE: u8 = 2;
const MATCH_PHASE: u8 = 5;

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
        const INITIAL_MS: u64 = 5_000;
        const MAX_BACKOFF_MS: u64 = 300_000;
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
    pub sales_scope: SalesScope,
    pub owned: usize,
    pub unmatched: usize,
    pub unmatched_items: Vec<String>,
    pub market_pages: u16,
    pub market_gap: bool,
    pub market_baseline: bool,
    pub market_stop_reason: Option<MarketStopReason>,
    pub market_matched_listings: Option<usize>,
    pub market_checkpoint_listings: Option<usize>,
    pub rate_limit: Option<RateLimitBackoff>,
    pub sales_pending: usize,
    pub sales_checked: usize,
    pub sales_unchanged: usize,
    pub sales_empty: usize,
    pub sales_added: usize,
    pub started_at: String,
    pub updated_at: String,
    #[serde(skip)]
    refresh_owned_links: bool,
    #[serde(skip)]
    market_filter: MarketFilter,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncJobState {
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
    MatchOwned(String),
    Sales {
        id: String,
        url: String,
        head: Option<String>,
    },
    Finished,
}

impl SyncStep {
    pub fn retry_key(&self) -> String {
        match self {
            Self::Inventory => "inventory".into(),
            Self::Market { page, .. } => format!("market:{page}"),
            Self::MatchOwned(item) => format!("owned:{item}"),
            Self::Sales { id, .. } => format!("sales:{id}"),
            Self::Finished => "finished".into(),
        }
    }
}

pub struct ComcSync<'a>(pub &'a CatalogIndex);

pub struct SalesCheck {
    pub observation: Option<SalesObservation>,
    pub head: Option<String>,
    pub unchanged: bool,
    pub incremental: bool,
    pub no_sales: bool,
    pub limited: bool,
}

impl ComcSync<'_> {
    pub fn initialize(&self) -> Result<(), InventoryError> {
        self.0.initialize()?;
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS comc_sync_run (
                id INTEGER PRIMARY KEY CHECK(id = 1),
                generation INTEGER NOT NULL DEFAULT 0,
                phase INTEGER NOT NULL DEFAULT 4,
                full_catalogue INTEGER NOT NULL DEFAULT 1 CHECK (full_catalogue IN (0, 1)),
                market_only INTEGER NOT NULL DEFAULT 0 CHECK (market_only IN (0, 1)),
                owned INTEGER NOT NULL DEFAULT 0,
                market_pages INTEGER NOT NULL DEFAULT 0,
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
                sales_added INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS comc_sync_sales_pending
                 ON comc_sync_sales_queue(checked_at, catalog_id);",
        )?;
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
        tx.commit()?;
        Ok(())
    }

    pub fn start_or_resume(&self, scope: SalesScope) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if Self::start_next_run(&tx, scope)? {
            tx.execute(
                "UPDATE comc_sync_job SET active = 0, retry_attempt = 0,
                    retry_at_ms = NULL, retry_step = NULL, message = NULL WHERE id = 1",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn start_next_run(tx: &Transaction<'_>, scope: SalesScope) -> Result<bool, InventoryError> {
        let started = tx.execute(
            "UPDATE comc_sync_run SET generation = generation + 1,
                 phase = CASE WHEN ?2 THEN 1 ELSE 0 END, owned = 0,
                 market_pages = 0, market_gap = 0, market_baseline = 0, full_catalogue = ?1,
                 market_only = ?2,
                 market_buy_now = ?3,
                 started_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP
             WHERE id = 1 AND phase = 4",
            [
                scope == SalesScope::FullCatalogue,
                scope == SalesScope::MarketOnly,
                scope != SalesScope::FullCatalogue,
            ],
        )? != 0;
        if started {
            tx.execute_batch(
                "DELETE FROM comc_sync_market_seen;
                 DELETE FROM comc_sync_sales_queue;
                 DELETE FROM comc_sync_market_progress;",
            )?;
        }
        Ok(started)
    }

    pub fn job_state(&self) -> Result<SyncJobState, InventoryError> {
        Ok(self.0.connection()?.query_row(
            "SELECT active, retry_attempt, retry_at_ms, retry_step, message
             FROM comc_sync_job WHERE id = 1",
            [],
            |row| {
                Ok(SyncJobState {
                    active: row.get(0)?,
                    retry_attempt: row.get(1)?,
                    retry_at_ms: row.get(2)?,
                    retry_step: row.get(3)?,
                    message: row.get(4)?,
                })
            },
        )?)
    }

    pub fn start_job(&self, scope: SalesScope, now_ms: u64) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let started = Self::start_next_run(&tx, scope)?;
        tx.execute(
            "UPDATE comc_sync_job SET retry_attempt = 0, retry_at_ms = NULL,
                retry_step = NULL, message = NULL
             WHERE id = 1 AND (?1 OR retry_at_ms IS NULL OR retry_at_ms <= ?2)",
            params![started, now_ms],
        )?;
        // A manual resume grants a fresh retry budget, but an unexpired
        // provider deadline still applies before the next request.
        tx.execute("UPDATE comc_sync_job SET active = 1, retry_attempt = 0, retry_step = NULL WHERE id = 1", [])?;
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
        self.0.connection()?.execute(
            "UPDATE comc_sync_job SET retry_attempt = ?1, retry_at_ms = ?2,
                retry_step = ?3, message = ?4 WHERE id = 1",
            params![attempt, retry_at_ms, step, message],
        )?;
        Ok(())
    }

    pub fn clear_job_retry(&self) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "UPDATE comc_sync_job SET retry_attempt = 0, retry_at_ms = NULL,
                retry_step = NULL, message = NULL WHERE id = 1",
            [],
        )?;
        Ok(())
    }

    pub fn stop_job(&self, message: Option<&str>) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "UPDATE comc_sync_job SET active = 0, message = coalesce(?1, message) WHERE id = 1",
            [message],
        )?;
        Ok(())
    }

    pub fn finish_job(&self) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "UPDATE comc_sync_job SET active = 0, retry_attempt = 0,
                retry_at_ms = NULL, retry_step = NULL, message = NULL WHERE id = 1",
            [],
        )?;
        Ok(())
    }

    pub fn progress(&self) -> Result<SyncProgress, InventoryError> {
        let db = self.0.connection()?;
        let mut status = db.query_row(
            "SELECT phase, owned, market_pages, market_gap, market_baseline, started_at, updated_at, full_catalogue, market_buy_now, market_only,
                    stop_reason, matched_listings, checkpoint_listings, attempt, retry_at_ms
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
                    sales_scope: if row.get(9)? {
                        SalesScope::MarketOnly
                    } else if row.get(7)? {
                        SalesScope::FullCatalogue
                    } else {
                        SalesScope::Regular
                    },
                    owned: row.get(1)?,
                    market_pages: row.get(2)?,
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
                    sales_pending: 0,
                    sales_checked: 0,
                    sales_unchanged: 0,
                    sales_empty: 0,
                    sales_added: 0,
                })
            },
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
        ) = db.query_row(
            "SELECT count(*) - count(checked_at), count(checked_at),
                    coalesce(sum(unchanged), 0), coalesce(sum(no_sales), 0),
                    coalesce(sum(sales_added), 0)
             FROM comc_sync_sales_queue",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )?;
        Ok(status)
    }

    pub fn rate_limit(&self) -> Result<Option<RateLimitBackoff>, InventoryError> {
        Ok(self.0.connection()?.query_row(
            "SELECT attempt, retry_at_ms FROM comc_sync_rate_limit WHERE id = 1",
            [],
            |row| Ok(RateLimitBackoff { attempt: row.get(0)?, retry_at_ms: row.get(1)? }),
        ).optional()?)
    }

    pub fn save_rate_limit(&self, backoff: RateLimitBackoff) -> Result<(), InventoryError> {
        self.0.connection()?.execute(
            "INSERT INTO comc_sync_rate_limit(id, attempt, retry_at_ms) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET attempt = excluded.attempt, retry_at_ms = excluded.retry_at_ms",
            params![backoff.attempt, backoff.retry_at_ms],
        )?;
        Ok(())
    }

    pub fn clear_rate_limit(&self) -> Result<(), InventoryError> {
        self.0.connection()?.execute("DELETE FROM comc_sync_rate_limit WHERE id = 1", [])?;
        Ok(())
    }

    pub fn next(&self) -> Result<SyncStep, InventoryError> {
        let progress = self.progress()?;
        let db = self.0.connection()?;
        match progress.phase {
            Phase::Inventory => Ok(SyncStep::Inventory),
            Phase::Market => Ok(SyncStep::Market {
                page: progress.market_pages + 1,
                filter: progress.market_filter,
            }),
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
                             SELECT catalog_id, source_url FROM comc_sync_market ORDER BY observed_at DESC;",
                    )?,
                    SalesScope::Regular | SalesScope::MarketOnly => tx.execute_batch(
                        "INSERT OR IGNORE INTO comc_sync_sales_queue(catalog_id, source_url)
                             SELECT m.catalog_id, m.source_url FROM comc_sync_market m
                             JOIN comc_sync_run r ON r.id = 1 AND m.first_seen_generation = r.generation;",
                    )?,
                }
                tx.execute("UPDATE comc_sync_run SET phase = 3, updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
                tx.commit()?;
                self.next()
            }
            Phase::Sales => {
                let next = db
                    .query_row(
                        "SELECT q.catalog_id, q.source_url, h.head FROM comc_sync_sales_queue q
                     LEFT JOIN comc_sync_sales_head h ON q.catalog_id = h.catalog_id
                     WHERE q.checked_at IS NULL ORDER BY q.catalog_id LIMIT 1",
                        [],
                        |row| {
                            Ok(SyncStep::Sales {
                                id: row.get(0)?,
                                url: row.get(1)?,
                                head: row.get(2)?,
                            })
                        },
                    )
                    .optional()?;
                if let Some(next) = next {
                    return Ok(next);
                }
                db.execute("UPDATE comc_sync_run SET phase = 4, updated_at = CURRENT_TIMESTAMP WHERE id = 1", [])?;
                Ok(SyncStep::Finished)
            }
            Phase::Finished => Ok(SyncStep::Finished),
        }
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
                 owned = ?3, updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            params![LEGACY_MATCH_PHASE, MATCH_PHASE, items.len()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_market_page(
        &self,
        number: u16,
        market: Option<MarketView>,
        next: bool,
    ) -> Result<(), InventoryError> {
        const PAGE_LIMIT: u16 = 100;
        const CHECKPOINT_OVERLAP_PERCENT: usize = 95;
        let has_cards = market.is_some();
        let mut db = self.0.connection()?;
        let tx = db.transaction()?;
        let buy_now: bool = tx.query_row(
            "SELECT market_buy_now FROM comc_sync_run WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let baseline: usize = tx.query_row(
            "SELECT count(*) FROM comc_sync_market_filter_checkpoint WHERE buy_now = ?1",
            [buy_now],
            |row| row.get(0),
        )?;
        let mut new_on_page = false;
        if let Some(market) = market {
            market.validate()?;
            for card in market.cards {
                let reference = CardReference::from_market_url(&card.source_url)?;
                let data = serde_json::to_string(&card).map_err(|_| InventoryError::Unavailable)?;
                tx.execute(
                    "INSERT INTO comc_sync_market(source_url, catalog_id, card, observed_at, first_seen_generation)
                     SELECT ?1, ?2, ?3, ?4,
                         CASE WHEN NOT EXISTS (SELECT 1 FROM comc_sync_market WHERE catalog_id = ?2)
                              THEN generation END
                     FROM comc_sync_run WHERE id = 1
                     ON CONFLICT(source_url) DO UPDATE SET card = excluded.card, observed_at = excluded.observed_at",
                    params![card.source_url, reference.catalog_id, data, market.captured_at],
                )?;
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
        let baseline_created = baseline == 0 && has_cards;
        let reason = if baseline_created {
            Some(MarketStopReason::BaselineCreated)
        } else if checkpoint_reached {
            Some(MarketStopReason::CheckpointReached)
        } else if !next {
            Some(MarketStopReason::EndOfResults)
        } else if has_cards && !new_on_page {
            Some(MarketStopReason::RepeatedPage)
        } else if number >= PAGE_LIMIT {
            Some(MarketStopReason::PageLimit)
        } else {
            None
        };
        let done = reason.is_some();
        let gap = done && !baseline_created && !checkpoint_reached;
        if done && (!gap || buy_now) {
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

    pub fn save_match(&self, item: &str, source: Option<&str>) -> Result<(), InventoryError> {
        let card = source.and_then(|url| CardReference::from_market_url(url).ok());
        self.0.connection()?.execute(
            "UPDATE comc_sync_owned SET attempted_generation = (SELECT generation FROM comc_sync_run),
                 catalog_id = ?2, source_url = ?3 WHERE item_id = ?1",
            params![item, card.as_ref().map(|value| &value.catalog_id), card.as_ref().and_then(|value| value.source_url.as_deref())],
        )?;
        Ok(())
    }

    pub fn save_sales(&self, id: &str, check: SalesCheck) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        // Save observations and their checkpoint together so a retry cannot lose
        // the added-row count after importing sales but before recording progress.
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending: Option<bool> = tx
            .query_row(
                "SELECT checked_at IS NULL FROM comc_sync_sales_queue WHERE catalog_id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        match pending {
            Some(true) => {}
            Some(false) => return Ok(()),
            None => {
                return Err(InventoryError::Invalid("The COMC sales check is no longer queued."));
            }
        }
        let added = match check.observation {
            Some(observation) => {
                SalesHistory::save_in_transaction(&tx, observation, id)?.added
            }
            None => 0,
        };
        let unchanged = check.unchanged || check.incremental && added == 0;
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
        tx.execute(
            "UPDATE comc_sync_sales_queue SET checked_at = CURRENT_TIMESTAMP, unchanged = ?2, sales_added = ?3, no_sales = ?4
             WHERE catalog_id = ?1", params![id, unchanged, added, check.no_sales],
        )?;
        tx.execute(
            "UPDATE comc_sync_run SET updated_at = CURRENT_TIMESTAMP WHERE id = 1",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }
}
