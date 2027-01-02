//! Player scans share the COMC job, paced reader and verified sales history.
//! Their queue is keyed by exact listing URL because one catalogue ID can
//! have several conditions. No player scan advances a saved-search checkpoint.
use crate::{
    catalog_index::CatalogIndex,
    market::MarketCard,
    sales::{CardReference, SalesHistory},
    sync::{ComcSync, SalesCheck, SalesScope, SalesSkip, SalesSkipReason, SyncProgress, SyncStep},
    watchlist::{Listings, WatchConfig, WatchRow},
    InventoryError,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, InventoryError>;
pub struct WatchStore<'a>(pub &'a CatalogIndex);

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Load,
    Save { config: WatchConfig },
    Results { discovery: bool },
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    started_at: Option<String>,
    queried: usize,
    eligible: usize,
    rejected: BTreeMap<String, usize>,
    checked: usize,
    verified_asks: usize,
    reused: usize,
    skipped: usize,
}

#[derive(Default, Serialize)]
struct Report {
    summary: Summary,
    rows: Vec<WatchRow>,
}

fn encode(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|_| InventoryError::Unavailable)
}

fn decode<T: DeserializeOwned>(data: &str) -> Result<T> {
    serde_json::from_str(data).map_err(|_| InventoryError::Unavailable)
}

impl ComcSync<'_> {
    pub fn scheduled_scope(&self, now_ms: u64) -> Result<Option<SalesScope>> {
        let db = self.0.connection()?;
        let Some((data, saved)) = db
            .query_row(
                "SELECT config, saved_ms FROM comc_player_settings WHERE id=1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let config: WatchConfig = decode(&data)?;
        config.validate()?;
        let mut due = None;
        for (scope, interval) in [
            (
                SalesScope::Watchlist,
                config
                    .schedule_hours
                    .filter(|_| config.players.iter().any(|p| p.enabled)),
            ),
            (
                SalesScope::Discovery,
                config.discovery_hours.filter(|_| config.discovery_enabled),
            ),
        ] {
            let Some(hours) = interval else { continue };
            let last: Option<u64> = db.query_row(
                "SELECT max(unixepoch(started_at)*1000) FROM comc_player_runs WHERE discovery=?1",
                [scope == SalesScope::Discovery],
                |row| row.get(0),
            )?;
            let next = last
                .unwrap_or(0)
                .max(saved)
                .saturating_add(u64::from(hours) * 3_600_000);
            if next <= now_ms && due.is_none_or(|(when, _)| next < when) {
                due = Some((next, scope));
            }
        }
        Ok(due.map(|(_, scope)| scope))
    }
}

impl WatchStore<'_> {
    pub(crate) fn initialize(&self) -> Result<()> {
        self.0.connection()?.execute_batch(
            "CREATE TABLE IF NOT EXISTS comc_player_settings(
                id INTEGER PRIMARY KEY CHECK(id=1), config TEXT NOT NULL, saved_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_player_runs(
                generation INTEGER PRIMARY KEY, discovery INTEGER NOT NULL, config TEXT NOT NULL,
                started_at TEXT NOT NULL, rejected TEXT
             );
             CREATE TABLE IF NOT EXISTS comc_player_market(
                source_url TEXT PRIMARY KEY, card TEXT NOT NULL, observed_at TEXT NOT NULL,
                previous_ask INTEGER, generation INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_player_reads(
                source_url TEXT PRIMARY KEY, ask INTEGER NOT NULL, checked_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_player_results(
                generation INTEGER NOT NULL REFERENCES comc_player_runs(generation) ON DELETE CASCADE,
                source_url TEXT NOT NULL, catalog_id TEXT NOT NULL, card TEXT NOT NULL,
                observed_at TEXT NOT NULL, previous_ask INTEGER, matches TEXT NOT NULL,
                outcome TEXT NOT NULL CHECK(outcome IN ('pending','checked','skipped','reused')),
                checked_at TEXT, skipped_reason TEXT, sales_added INTEGER DEFAULT 0,
                unchanged INTEGER DEFAULT 0, no_sales INTEGER DEFAULT 0,
                PRIMARY KEY(generation,source_url)
             );
             CREATE TABLE IF NOT EXISTS comc_player_listings(
                generation INTEGER NOT NULL, source_url TEXT NOT NULL, observed_at TEXT NOT NULL,
                book TEXT NOT NULL, PRIMARY KEY(generation,source_url),
                FOREIGN KEY(generation,source_url) REFERENCES comc_player_results(generation,source_url) ON DELETE CASCADE
             );
             CREATE INDEX IF NOT EXISTS comc_player_pending ON comc_player_results(generation,outcome,source_url);"
        )?;
        Ok(())
    }

    pub fn execute(&self, request: Request) -> Result<Value> {
        self.initialize()?;
        let db = self.0.connection()?;
        match request {
            Request::Load => serde_json::to_value(Self::config(&db)?),
            Request::Save { config } => {
                config.validate()?;
                db.execute(
                    "INSERT INTO comc_player_settings VALUES(1,?1,unixepoch()*1000)
                     ON CONFLICT(id) DO UPDATE SET config=excluded.config, saved_ms=excluded.saved_ms",
                    [encode(&config)?])?;
                serde_json::to_value(config)
            }
            Request::Results { discovery } => serde_json::to_value(Self::report(&db, discovery)?),
        }.map_err(|_|InventoryError::Unavailable)
    }

    fn config(db: &Connection) -> Result<WatchConfig> {
        let json: Option<String> = db
            .query_row(
                "SELECT config FROM comc_player_settings WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        json.map(|value| decode(&value))
            .transpose()
            .map(Option::unwrap_or_default)
    }

    pub(crate) fn current_scope(db: &Connection) -> Result<Option<SalesScope>> {
        let discovery: Option<bool> = db.query_row(
            "SELECT discovery FROM comc_player_runs JOIN comc_sync_run USING(generation) WHERE id=1",
            [], |r| r.get(0),
        ).optional()?;
        Ok(discovery.map(|enabled| {
            if enabled {
                SalesScope::Discovery
            } else {
                SalesScope::Watchlist
            }
        }))
    }

    pub(crate) fn begin(tx: &Transaction, scope: SalesScope) -> Result<()> {
        let config = Self::config(tx)?;
        config.validate()?;
        let discovery = scope == SalesScope::Discovery;
        if discovery && !config.discovery_enabled {
            return Err(InventoryError::Invalid(
                "Enable discovery in Watchlist before starting it.",
            ));
        }
        if !discovery && !config.players.iter().any(|p| p.enabled) {
            return Err(InventoryError::Invalid(
                "Enable at least one player before starting the watchlist.",
            ));
        }
        tx.execute(
            "DELETE FROM comc_player_runs WHERE rejected IS NULL AND discovery=?1",
            [discovery],
        )?;
        tx.execute(
            "INSERT INTO comc_player_runs(generation,discovery,config,started_at)
                    SELECT generation,?1,?2,started_at FROM comc_sync_run WHERE id=1",
            params![discovery, encode(&config)?],
        )?;
        Ok(())
    }

    pub(crate) fn observe(tx: &Transaction, card: &MarketCard, observed: &str) -> Result<()> {
        tx.execute(
            "INSERT INTO comc_player_market(source_url,card,observed_at,generation,previous_ask)
             SELECT ?1,?2,?3,generation,(SELECT json_extract(card,'$.askingCents')
               FROM comc_sync_market WHERE source_url=?1) FROM comc_sync_run WHERE id=1
             ON CONFLICT(source_url) DO UPDATE SET
               previous_ask=CASE WHEN comc_player_market.generation <> excluded.generation
                    THEN json_extract(comc_player_market.card,'$.askingCents') ELSE previous_ask END,
               card=excluded.card, observed_at=excluded.observed_at, generation=excluded.generation",
            params![card.source_url,encode(card)?,observed])?;
        Ok(())
    }

    pub(crate) fn prepare(db: &Connection, scope: SalesScope) -> Result<()> {
        let tx = db.unchecked_transaction()?;
        let (generation, json): (i64, String) = tx.query_row(
            "SELECT generation,config FROM comc_player_runs JOIN comc_sync_run USING(generation)
             WHERE id=1 AND phase=5",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let config: WatchConfig = decode(&json)?;
        let policy = config.policy()?;
        let discovery = scope == SalesScope::Discovery;
        let mut rejected = BTreeMap::<&str, usize>::new();
        // Keep manual scans independent. Prefer the latest observation from
        // either index, including listings outside the bounded live pages.
        {
            let mut candidates = tx.prepare(
                "SELECT w.source_url,w.card,w.observed_at,w.previous_ask
                 FROM comc_player_market w LEFT JOIN comc_sync_market m USING(source_url)
                 WHERE (?1 AND w.generation=?2) OR (NOT ?1 AND (m.observed_at IS NULL OR w.observed_at>=m.observed_at))
                 UNION ALL
                 SELECT m.source_url,m.card,m.observed_at,json_extract(w.card,'$.askingCents')
                 FROM comc_sync_market m LEFT JOIN comc_player_market w USING(source_url)
                 WHERE NOT ?1 AND (w.observed_at IS NULL OR m.observed_at>w.observed_at)
                 ORDER BY 3 DESC,1 LIMIT ?3")?;
            let limit = if discovery {
                i64::from(config.discovery_limit)
            } else {
                -1
            };
            let mut rows = candidates.query(params![discovery, generation, limit])?;
            let mut insert = tx.prepare(
                "INSERT INTO comc_player_results(generation,source_url,catalog_id,card,observed_at,previous_ask,matches,outcome,checked_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,CASE WHEN ?8 IS NULL THEN 'pending' ELSE 'reused' END,?8)")?;
            while let Some(row) = rows.next()? {
                let source: String = row.get(0)?;
                let data: String = row.get(1)?;
                let card: MarketCard = decode(&data)?;
                let matches = match policy.qualify(&card, discovery) {
                    Ok(m) => m,
                    Err(reason) => {
                        *rejected.entry(reason).or_default() += 1;
                        continue;
                    }
                };
                let reference = CardReference::from_market_url(&source)?;
                if source != card.source_url {
                    return Err(InventoryError::Unavailable);
                }
                let observed: String = row.get(2)?;
                let previous: Option<i64> = row.get(3)?;
                let fresh = Self::recent_check(&tx, &card, previous, config.ttl_hours)?;
                insert.execute(params![
                    generation,
                    source,
                    reference.catalog_id,
                    data,
                    observed,
                    previous,
                    encode(&matches)?,
                    fresh
                ])?;
            }
        }
        // A saved sales check alone cannot verify today's ask. The desktop worker
        // collects both from one card page. Reuse the last book only when the
        // same condition, ask and visible supply still agree within the TTL.
        tx.execute(
            "INSERT INTO comc_player_listings(generation,source_url,observed_at,book)
             SELECT r.generation,r.source_url,l.observed_at,l.book
             FROM comc_player_results r JOIN comc_player_listings l USING(source_url)
             JOIN comc_player_results old ON old.generation=l.generation AND old.source_url=l.source_url
             JOIN comc_player_runs previous ON previous.generation=l.generation
             WHERE r.generation=?1 AND r.outcome='reused' AND previous.discovery=?2
               AND json_extract(l.book,'$.state')='verified'
               AND unixepoch()-unixepoch(l.observed_at) BETWEEN 0 AND ?3*3600
               AND json_extract(old.card,'$.askingCents')=json_extract(r.card,'$.askingCents')
               AND json_extract(old.card,'$.copiesForSale') IS json_extract(r.card,'$.copiesForSale')",
            params![generation,discovery,config.ttl_hours],
        )?;
        tx.execute(
            "UPDATE comc_player_results AS r SET outcome='pending',checked_at=NULL
             WHERE generation=?1 AND outcome='reused'
               AND (SELECT active OR category IS NOT NULL FROM comc_sync_job JOIN comc_sync_summary USING(id) WHERE id=1)
               AND NOT EXISTS(SELECT 1 FROM comc_player_listings l
                 WHERE l.generation=r.generation AND l.source_url=r.source_url)",
            [generation],
        )?;
        tx.execute(
            "UPDATE comc_player_runs SET rejected=?1 WHERE generation=?2",
            params![encode(&rejected)?, generation],
        )?;
        tx.execute(
            "DELETE FROM comc_player_runs WHERE discovery=?1 AND generation<>?2",
            params![discovery, generation],
        )?;
        tx.execute(
            "UPDATE comc_sync_run SET phase=3,updated_at=CURRENT_TIMESTAMP WHERE generation=?1",
            [generation],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn recent_check(
        db: &Connection,
        card: &MarketCard,
        previous: Option<i64>,
        hours: u16,
    ) -> Result<Option<String>> {
        let known: Option<(i64, String)> = db
            .query_row(
                "SELECT ask,checked_at FROM comc_player_reads WHERE source_url=?1",
                [&card.source_url],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if known
            .as_ref()
            .map(|k| k.0)
            .or(previous)
            .is_some_and(|price| Some(price) != card.asking_cents)
        {
            return Ok(None);
        }
        // An unchanged or empty successful read is also valid cache evidence.
        // A manual scan can have newer exact evidence than the previous watchlist read.
        let capture: Option<String> =
            if crate::sales::has_column(db, "comc_sales_captures", "captured_at")? {
                db.query_row(
                    "SELECT max(captured_at) FROM comc_sales_captures
                 WHERE source_file='COMC Recent Sales displayed on ' || ?1",
                    [&card.source_url],
                    |r| r.get(0),
                )?
            } else {
                None
            };
        Ok(db.query_row(
            "SELECT datetime(max(unixepoch(checked)), 'unixepoch') FROM (
                 SELECT ?1 AS checked UNION ALL SELECT ?2 UNION ALL
                 SELECT checked_at FROM comc_sync_sales_activity
                 WHERE source_url=?3 AND raw_only=1 AND deferral_reason IS NULL
             ) WHERE unixepoch()-unixepoch(checked) BETWEEN 0 AND ?4*3600",
            params![known.map(|k| k.1), capture, card.source_url, hours],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn progress(db: &Connection, status: &mut SyncProgress) -> Result<()> {
        status.market_matched_listings = None;
        status.market_checkpoint_listings = None;
        db.query_row(
            "SELECT count(*) FILTER(WHERE outcome='pending'),count(*) FILTER(WHERE outcome='checked'),
                count(*) FILTER(WHERE outcome='skipped'),coalesce(sum(sales_added),0),
                coalesce(sum(unchanged),0),coalesce(sum(no_sales),0)
             FROM comc_player_results JOIN comc_sync_run USING(generation) WHERE id=1",
            [], |row| {
                status.sales_pending = row.get(0)?;
                status.sales_checked = row.get(1)?;
                status.sales_skips = row.get(2)?;
                status.sales_added = row.get(3)?;
                status.sales_unchanged = row.get(4)?;
                status.sales_empty = row.get(5)?;
                Ok(())
            },
        )?;
        let mut statement = db.prepare(
            "SELECT catalog_id,skipped_reason FROM comc_player_results JOIN comc_sync_run USING(generation)
             WHERE id=1 AND outcome='skipped' ORDER BY checked_at DESC, source_url DESC LIMIT 20")?;
        status.recent_sales_skips = statement
            .query_map([], |r| {
                Ok(SalesSkip {
                    catalog_id: r.get(0)?,
                    reason: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(())
    }

    fn pending(db: &Connection) -> Result<Option<(String, String)>> {
        Ok(db.query_row(
            "SELECT catalog_id,source_url FROM comc_player_results JOIN comc_sync_run USING(generation)
             WHERE id=1 AND phase=3 AND outcome='pending' ORDER BY source_url LIMIT 1",
            [], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?)
    }

    pub(crate) fn next(db: &Connection) -> Result<SyncStep> {
        if let Some((id, url)) = Self::pending(db)? {
            if CardReference::from_market_url(&url)?.catalog_id != id {
                return Err(InventoryError::Invalid("Invalid queued watchlist card."));
            }
            return Ok(SyncStep::Sales {
                id,
                url,
                head: None,
                watch_listings: true,
                price_deferral_eligible: false,
                activity: None,
            });
        }
        db.execute(
            "UPDATE comc_sync_run SET phase=4,updated_at=CURRENT_TIMESTAMP WHERE id=1 AND phase=3",
            [],
        )?;
        Ok(SyncStep::Finished)
    }

    fn save_listings(tx: &Transaction, url: &str, listings: Listings) -> Result<()> {
        let levels = listings.levels()?;
        let (generation, data, observed): (i64, String, String) = tx.query_row(
            "SELECT generation,card,strftime('%Y-%m-%dT%H:%M:%fZ','now')
             FROM comc_player_results JOIN comc_sync_run USING(generation) WHERE id=1 AND source_url=?1",
            [url],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        )?;
        tx.execute(
            "INSERT INTO comc_player_listings(generation,source_url,observed_at,book)
                    VALUES(?1,?2,?3,?4)",
            params![generation, url, observed, encode(&listings)?],
        )?;
        // Never stamp an indexed price as current when verification failed.
        if let Some(low) = levels.first() {
            let mut card: MarketCard = decode(&data)?;
            let previous = card.asking_cents;
            card.asking_cents = Some(low.cents);
            card.copies_for_sale = Some(levels.iter().map(|level| level.copies).sum());
            tx.execute(
                "UPDATE comc_player_results SET card=?3,observed_at=?4,
                    previous_ask=CASE WHEN ?5<>?6 THEN ?5 ELSE previous_ask END
                 WHERE generation=?1 AND source_url=?2",
                params![
                    generation,
                    url,
                    encode(&card)?,
                    observed,
                    previous,
                    low.cents
                ],
            )?;
            Self::observe(tx, &card, &observed)?;
        }
        Ok(())
    }

    pub(crate) fn complete(
        tx: &Transaction,
        id: &str,
        url: &str,
        result: std::result::Result<(SalesCheck, Option<Listings>), SalesSkipReason>,
    ) -> Result<bool> {
        // Replaying an empty read or skip must never consume the next condition.
        let pending: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_player_results JOIN comc_sync_run USING(generation)
             WHERE id=1 AND phase=3 AND outcome='pending' AND catalog_id=?1 AND source_url=?2)",
            params![id, url],
            |r| r.get(0),
        )?;
        if !pending {
            return Ok(false);
        }
        match result {
            Ok((check, listings)) => {
                if let Some(listings) = listings {
                    Self::save_listings(tx, url, listings)?;
                }
                let added = if let Some(observation) = check.observation {
                    if observation.source_url != url {
                        return Err(InventoryError::Invalid(
                            "The sale condition does not match the queued listing.",
                        ));
                    }
                    SalesHistory::save_in_transaction(tx, observation, id)?.added
                } else {
                    0
                };
                tx.execute(
                    "UPDATE comc_player_results SET outcome='checked',checked_at=CURRENT_TIMESTAMP,
                         sales_added=?2,unchanged=?3,no_sales=?4
                     WHERE generation=(SELECT generation FROM comc_sync_run WHERE id=1) AND source_url=?1",
                    params![url,added,check.unchanged,check.no_sales])?;
                tx.execute(
                    "INSERT INTO comc_player_reads(source_url,ask,checked_at)
                     SELECT source_url,json_extract(card,'$.askingCents'),checked_at FROM comc_player_results
                     WHERE generation=(SELECT generation FROM comc_sync_run WHERE id=1) AND source_url=?1
                     ON CONFLICT(source_url) DO UPDATE SET ask=excluded.ask, checked_at=excluded.checked_at",
                    [&url])?;
            }
            Err(reason) => {
                tx.execute(
                    "UPDATE comc_player_results SET outcome='skipped',checked_at=CURRENT_TIMESTAMP, skipped_reason=?2
                     WHERE generation=(SELECT generation FROM comc_sync_run WHERE id=1) AND source_url=?1",
                    params![url,reason.as_str()])?;
            }
        }
        tx.execute(
            "UPDATE comc_sync_run SET updated_at=CURRENT_TIMESTAMP WHERE id=1",
            [],
        )?;
        // Another condition of the same catalogue card gets its own retry budget.
        tx.execute("UPDATE comc_sync_job SET retry_attempt=0,retry_step=NULL,message=NULL WHERE id=1 AND active=1",[])?;
        Ok(true)
    }

    fn report(db: &Connection, discovery: bool) -> Result<Report> {
        let tx = db.unchecked_transaction()?;
        let mut report = Report::default();
        let run = tx.query_row(
            "SELECT generation,config,started_at,rejected,date('now','localtime') FROM comc_player_runs
             WHERE discovery=?1 AND rejected IS NOT NULL ORDER BY generation DESC LIMIT 1",
            [discovery], |r| {
                Ok((r.get::<_,i64>(0)?, r.get::<_,String>(1)?, r.get::<_,String>(2)?,
                    r.get::<_,String>(3)?, r.get::<_,String>(4)?))
            },
        ).optional()?;
        let Some((generation, config, started, rejected, today)) = run else {
            return Ok(report);
        };
        let config: WatchConfig = decode(&config)?;
        let policy = config.policy()?;
        let summary = &mut report.summary;
        summary.started_at = Some(started);
        summary.rejected = decode(&rejected)?;
        let mut statement = tx.prepare(
            "SELECT r.card,r.matches,r.observed_at,r.previous_ask,r.outcome,
                coalesce(unixepoch()-unixepoch(r.checked_at) BETWEEN 0 AND ?2*3600 AND
                         unixepoch()-unixepoch(r.observed_at) BETWEEN 0 AND ?2*3600 AND
                         (l.observed_at IS NULL OR unixepoch()-unixepoch(l.observed_at) BETWEEN 0 AND ?2*3600),0),
                l.book,l.observed_at
             FROM comc_player_results r LEFT JOIN comc_player_listings l USING(generation,source_url)
             WHERE r.generation=?1 ORDER BY r.source_url",
        )?;
        let mut rows = statement.query(params![generation, config.ttl_hours])?;
        while let Some(row) = rows.next()? {
            let outcome: String = row.get(4)?;
            let verified = match outcome.as_str() {
                "checked" => {
                    summary.checked += 1;
                    true
                }
                "reused" => {
                    summary.reused += 1;
                    true
                }
                "skipped" => {
                    summary.skipped += 1;
                    false
                }
                _ => false,
            };
            let card: MarketCard = decode(&row.get::<_, String>(0)?)?;
            let listings: Option<Listings> = row
                .get::<_, Option<String>>(6)?
                .as_deref()
                .map(decode)
                .transpose()?;
            if matches!(listings, Some(Listings::SoldOut)) {
                *summary
                    .rejected
                    .entry("No longer available".into())
                    .or_default() += 1;
                continue;
            }
            let levels = listings
                .as_ref()
                .map(Listings::levels)
                .transpose()?
                .unwrap_or_default();
            let matches = if !levels.is_empty() {
                match policy.qualify(&card, discovery) {
                    Ok(matches) => matches,
                    Err(reason) => {
                        *summary
                            .rejected
                            .entry(format!("After refresh · {reason}"))
                            .or_default() += 1;
                        continue;
                    }
                }
            } else {
                decode(&row.get::<_, String>(1)?)?
            };
            let fresh =
                verified && !matches!(listings, Some(Listings::Unverified)) && row.get(5)?;
            let mut result = config.row(&tx, card, matches, &today, fresh, row.get(3)?)?;
            result.observed_at = row.get(2)?;
            if !levels.is_empty() {
                summary.verified_asks += 1;
                result.price_levels = levels;
                result.listings_at = row.get(7)?;
            }
            report.rows.push(result);
        }
        summary.eligible = report.rows.len();
        summary.queried = summary.eligible + summary.rejected.values().sum::<usize>();
        Ok(report)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
