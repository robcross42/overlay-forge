//! Product-owned SQLite storage for completed sales observed on COMC card pages.
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use url::Url;

use crate::{
    activity::{calendar_day, ActivityReason, ActivitySettings, SalesActivity, SalesActivityEvidence},
    InventoryError,
};

const HOST: &str = "www.comc.com";
const MAX_RECENT_ROWS: usize = 20_000;
const MAX_DISPLAY_ROWS: usize = 2_000;
const MAX_OVERLAP_ROWS: usize = 512;
const MIN_MARKET_PRICE_CENTS: i64 = 100;
const MAX_MARKET_PRICE_CENTS: i64 = 25_000;
const WEB_CURRENCY_BASIS: &str = "USD declared in card-page priceCurrency metadata; Recent Sales rows display $.";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardReference {
    pub(crate) catalog_id: String,
    pub(crate) source_url: Option<String>,
}

impl CardReference {
    fn from_input(input: &str) -> Result<Self, InventoryError> {
        let input = input.trim();
        if is_id(input) {
            return Ok(Self {
                catalog_id: input.into(),
                source_url: None,
            });
        }
        Self::from_market_url(input)
    }

    pub fn from_market_url(input: &str) -> Result<Self, InventoryError> {
        let invalid = InventoryError::Invalid("Enter a COMC sports card URL or a numeric catalog ID.");
        if input.len() > 2048 {
            return Err(invalid);
        }
        let url = Url::parse(input).map_err(|_| invalid)?;
        if url.scheme() != "https"
            || url.host_str() != Some(HOST)
            || url.port_or_known_default() != Some(443)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid);
        }
        let mut path = url.path_segments().ok_or(invalid)?;
        if path.next() != Some("Cards")
            || !matches!(path.next(), Some("Baseball" | "Basketball" | "Football" | "Hockey" | "Soccer")) {
            return Err(invalid);
        }
        let segments: Vec<_> = path.collect();
        let id = match segments.as_slice() {
            [_, _, _, _, id] => *id,
            [
                _, _, _, _, id,
                "Graded" | "Ungraded" | "AftermarketAuto" | "AfterAutoGraded",
                company, grade,
            ]
                if !company.is_empty() && !grade.is_empty() =>
            {
                *id
            }
            _ => return Err(invalid),
        };
        if !is_id(id) {
            return Err(invalid);
        }
        Ok(Self {
            catalog_id: id.into(),
            source_url: Some(url.into()),
        })
    }
    pub(crate) fn condition(&self) -> Option<String> {
        let url = Url::parse(self.source_url.as_deref()?).ok()?;
        let mut suffix = url.path_segments()?.skip(7);
        let kind = suffix.next()?;
        Some(
            std::iter::once(kind)
                .chain(suffix)
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    pub(crate) fn research_key(&self) -> (String, Option<String>) {
        (self.catalog_id.clone(), self.condition())
    }
}

fn is_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaleRow {
    sold_on: String,
    price_cents: i64,
    currency: String,
    item_uid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grade_notes: Option<String>,
}

fn valid_sale_date(sold_on: &str) -> bool {
    calendar_day(sold_on).is_some()
}

fn valid_sale_price(price_cents: i64) -> bool {
    (0..=1_000_000_000).contains(&price_cents)
}

impl SaleRow {
    pub(crate) fn valid(&self) -> bool {
        valid_sale_date(&self.sold_on)
            && valid_sale_price(self.price_cents)
            && self.currency == "USD"
            && self.item_uid.as_deref().is_none_or(is_id)
            && self.grade_notes.as_ref().is_none_or(|notes| notes.len() <= 512 && !notes.chars().any(char::is_control))
    }

    fn standard_raw(&self) -> bool {
        self.grade_notes.as_deref() == Some("")
    }
}

/// Extremes for the most recent complete sale date, where the provider does not publish times.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LatestSale {
    pub sold_on: String,
    pub min_price_cents: i64,
    pub max_price_cents: i64,
}

impl LatestSale {
    /// Price range among verified standard raw rows from the newest observed sale date.
    pub fn newest_observed_raw(rows: &[SaleRow]) -> Option<Self> {
        let rows = || rows.iter().filter(|row| row.valid() && row.standard_raw());
        let newest = rows().map(|row| row.sold_on.as_str()).max()?;
        let mut prices = rows().filter(|row| row.sold_on == newest).map(|row| row.price_cents);
        let first = prices.next()?;
        let (min_price_cents, max_price_cents) = prices.fold((first, first), |(min, max), price| {
            (min.min(price), max.max(price))
        });
        Some(Self { sold_on: newest.to_owned(), min_price_cents, max_price_cents })
    }

    pub fn valid(&self) -> bool {
        valid_sale_date(&self.sold_on)
            && valid_sale_price(self.min_price_cents)
            && valid_sale_price(self.max_price_cents)
            && self.min_price_cents <= self.max_price_cents
    }

    pub fn deferral_reason(&self) -> Option<PriceDeferralReason> {
        if !self.valid() { return None; }
        if self.max_price_cents < MIN_MARKET_PRICE_CENTS {
            Some(PriceDeferralReason::BelowMinimum)
        } else if self.min_price_cents > MAX_MARKET_PRICE_CENTS {
            Some(PriceDeferralReason::AboveMaximum)
        } else {
            None
        }
    }

    pub fn deferral_price(&self) -> Option<i64> {
        match self.deferral_reason()? {
            PriceDeferralReason::BelowMinimum => Some(self.max_price_cents),
            PriceDeferralReason::AboveMaximum => Some(self.min_price_cents),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PriceDeferralReason {
    BelowMinimum,
    AboveMaximum,
}

impl PriceDeferralReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BelowMinimum => "belowMinimum",
            Self::AboveMaximum => "aboveMaximum",
        }
    }

    pub fn from_saved(value: &str) -> Option<Self> {
        match value {
            "belowMinimum" => Some(Self::BelowMinimum),
            "aboveMaximum" => Some(Self::AboveMaximum),
            _ => None,
        }
    }

    pub fn from_price(price_cents: i64) -> Option<Self> {
        if !valid_sale_price(price_cents) { return None; }
        if price_cents < MIN_MARKET_PRICE_CENTS {
            Some(Self::BelowMinimum)
        } else if price_cents > MAX_MARKET_PRICE_CENTS {
            Some(Self::AboveMaximum)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceDeferralEvidence {
    pub sold_on: String,
    pub price_cents: i64,
    pub checked_at: String,
    pub recheck_at: String,
    pub reason: PriceDeferralReason,
}

impl PriceDeferralEvidence {
    pub fn valid(&self) -> bool {
        valid_sale_date(&self.sold_on)
            && PriceDeferralReason::from_price(self.price_cents) == Some(self.reason)
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesReadCheckpoint {
    #[serde(skip)]
    pub watch_listings: bool,
    previous_head: Option<String>,
    saved_rows: Vec<SaleRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_below_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_above_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    market_activity: Option<ActivitySettings>,
}

impl SalesReadCheckpoint {
    pub fn has_previous_page(&self) -> bool {
        self.previous_head.is_some()
    }

    pub fn overlap_row_count(&self) -> usize {
        self.saved_rows.len()
    }

    pub fn with_market_price_range(mut self, enabled: bool) -> Self {
        self.stop_below_cents = enabled.then_some(MIN_MARKET_PRICE_CENTS);
        self.stop_above_cents = enabled.then_some(MAX_MARKET_PRICE_CENTS);
        self
    }

    pub fn with_market_activity(mut self, settings: Option<ActivitySettings>) -> Self {
        self.market_activity = settings;
        self
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SalesObservation {
    pub source_url: String,
    pub sales: Vec<SaleRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SalesQuery {
    pub card: Option<String>,
    #[serde(default)]
    pub all_conditions: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesPage {
    pub cards: Vec<CardReference>,
    pub selected: Option<CardReference>,
    pub sales: Vec<SaleRow>,
    pub saved_cards: i64,
    pub saved_sales: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSalePrice {
    pub sold_on: String,
    pub price_cents: i64,
}

#[derive(Serialize)]
pub struct SalesImport {
    pub added: usize,
}

pub struct SalesHistory {
    database: PathBuf,
}

impl SalesHistory {
    pub fn new(database: PathBuf) -> Self {
        Self { database }
    }

    fn connection(&self, flags: OpenFlags) -> Result<Connection, InventoryError> {
        let db = Connection::open_with_flags(&self.database, flags)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
        Ok(db)
    }

    pub fn query(&self, input: SalesQuery) -> Result<SalesPage, InventoryError> {
        let db = self.connection(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let catalog_cards = has_catalog_cards(&db)?;
        let saved_cards = db.query_row(
            if catalog_cards {
                "SELECT COUNT(*) FROM comc_sales_cards"
            } else {
                "SELECT COUNT(DISTINCT catalog_id) FROM comc_sales_observations"
            },
            [],
            |row| row.get(0),
        )?;
        let saved_sales = db.query_row(
            "SELECT COUNT(*) FROM comc_sales_observations",
            [],
            |row| row.get(0),
        )?;
        let cards_query = if catalog_cards {
            "SELECT card.catalog_id, card.source_url FROM comc_sales_cards card
             JOIN comc_sales_observations o USING(catalog_id)
             GROUP BY card.catalog_id ORDER BY max(o.sold_on) DESC, card.catalog_id LIMIT 50"
        } else {
            "SELECT o.catalog_id, max(c.source_url)
             FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
             GROUP BY o.catalog_id ORDER BY max(o.sold_on) DESC, o.catalog_id LIMIT 50"
        };
        let mut cards = db.prepare(cards_query)?;
        let cards = cards
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(|(catalog_id, url)| {
                let source_url = CardReference::from_market_url(&url)
                    .ok()
                    .filter(|card| card.catalog_id == catalog_id)
                    .and_then(|card| card.source_url);
                CardReference {
                    catalog_id,
                    source_url,
                }
            })
            .collect::<Vec<_>>();
        let mut selected = input
            .card
            .as_deref()
            .map(CardReference::from_input)
            .transpose()?;
        let mut sales = Vec::new();
        if let Some(card) = selected.as_mut() {
            if card.source_url.is_none() {
                card.source_url = cards
                    .iter()
                    .find(|saved| saved.catalog_id == card.catalog_id)
                    .and_then(|saved| saved.source_url.clone());
            }
            sales = Self::saved_rows(&db, &card.catalog_id, MAX_DISPLAY_ROWS as i64, !input.all_conditions)?;
        }
        Ok(SalesPage {
            cards,
            selected,
            sales,
            saved_cards,
            saved_sales,
        })
    }

    fn saved_rows_statement(db: &Connection, raw_only: bool) -> Result<rusqlite::CachedStatement<'_>, InventoryError> {
        let has_notes = has_column(db, "comc_sales_observations", "grade_notes")?;
        let sql = match (raw_only, has_notes) {
            (true, true) => "SELECT o.sold_on, o.price_cents, o.currency, o.item_uid, o.grade_notes
                FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
                WHERE o.catalog_id = ?1 AND o.grade_notes = '' AND
                    (c.source_file = 'COMC Recent Sales displayed on ' || c.source_url OR
                     c.source_file = 'User-provided COMC Recent Sales transcription from ' || c.source_url)
                ORDER BY o.sold_on DESC, o.capture_sha256, o.row_number LIMIT ?2",
            (true, false) => "SELECT sold_on, price_cents, currency, item_uid, NULL
                FROM comc_sales_observations WHERE catalog_id = ?1 AND 0 LIMIT ?2",
            (false, true) => "SELECT sold_on, price_cents, currency, item_uid, grade_notes
                FROM comc_sales_observations WHERE catalog_id = ?1
                ORDER BY sold_on DESC, capture_sha256, row_number LIMIT ?2",
            (false, false) => "SELECT sold_on, price_cents, currency, item_uid, NULL
                FROM comc_sales_observations WHERE catalog_id = ?1
                ORDER BY sold_on DESC, capture_sha256, row_number LIMIT ?2",
        };
        Ok(db.prepare_cached(sql)?)
    }

    fn saved_rows(db: &Connection, catalog_id: &str, limit: i64, raw_only: bool) -> Result<Vec<SaleRow>, InventoryError> {
        let mut statement = Self::saved_rows_statement(db, raw_only)?;
        let rows = statement.query_map(params![catalog_id, limit], read_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every verified unmarked raw USD sale, newest date first, for the catalogue card.
    pub(crate) fn saved_prices(db: &Connection, catalog_id: &str) -> Result<Vec<SavedSalePrice>, InventoryError> {
        if !has_sales_history(db)? {
            return Ok(Vec::new());
        }
        Ok(Self::saved_rows(db, catalog_id, -1, true)?
            .into_iter()
            .filter(SaleRow::valid)
            .map(|row| SavedSalePrice { sold_on: row.sold_on, price_cents: row.price_cents })
            .collect())
    }

    /// Exact provider page plus an explicit matching Grade & Notes cell. Unknown,
    /// marked, ambiguous or historical pooled rows cannot support a watchlist estimate.
    pub(crate) fn exact_prices(
        db: &Connection,
        card: &CardReference,
    ) -> Result<Vec<SavedSalePrice>, InventoryError> {
        if !has_sales_history(db)? || !has_column(db, "comc_sales_observations", "grade_notes")? {
            return Ok(Vec::new());
        }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let condition = card.condition().unwrap_or_default();
        let notes = condition.strip_prefix("Graded ").unwrap_or(&condition).replace('_', " ");
        let mut statement = db.prepare_cached(
            "SELECT o.sold_on, o.price_cents, o.currency, o.item_uid, o.grade_notes
             FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
             WHERE o.catalog_id = ?1 AND c.source_file IN (?2, ?3)
               AND o.grade_notes = ?4 COLLATE NOCASE ORDER BY o.sold_on DESC",
        )?;
        let rows = statement.query_map(
            params![card.catalog_id, web_sale_evidence(source),
                format!("User-provided COMC Recent Sales transcription from {source}"), notes],
            read_row,
        )?;
        let mut prices = Vec::new();
        for row in rows {
            let sale = row?;
            if sale.valid() {
                prices.push(SavedSalePrice { sold_on: sale.sold_on, price_cents: sale.price_cents });
            }
        }
        Ok(prices)
    }

    /// Read only the first verified unmarked raw USD sale for each card when ranking results.
    pub(crate) fn latest_saved_prices<'a>(db: &Connection, ids: impl Iterator<Item = &'a str>)
        -> Result<BTreeMap<String, SavedSalePrice>, InventoryError> {
        let mut prices = BTreeMap::new();
        if !has_sales_history(db)? {
            return Ok(prices);
        }
        let mut statement = Self::saved_rows_statement(db, true)?;
        for id in ids {
            for row in statement.query_map(params![id, -1_i64], read_row)? {
                let sale = row?;
                if sale.valid() {
                    prices.insert(id.to_owned(), SavedSalePrice { sold_on: sale.sold_on, price_cents: sale.price_cents });
                    break;
                }
            }
        }
        Ok(prices)
    }

    /// Supply recent complete date groups only when this card has a verified
    /// history from the catalogue index or a completed unified sales read.
    pub fn sync_checkpoint(
        &self,
        source: &str,
        previous_head: Option<String>,
    ) -> Result<SalesReadCheckpoint, InventoryError> {
        let card = CardReference::from_market_url(source)?;
        let mut checkpoint = SalesReadCheckpoint {
            watch_listings: false,
            previous_head,
            saved_rows: Vec::new(),
            stop_below_cents: None,
            stop_above_cents: None,
            market_activity: None,
        };
        // Older history pools conditions under the same catalogue ID. Keep
        // condition-specific URLs on the full-read path.
        if card.condition().is_some() {
            checkpoint.previous_head = None;
            return Ok(checkpoint);
        }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let db = self.connection(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if checkpoint.previous_head.is_none() {
            let indexed: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM comc_index_cards
                 WHERE catalog_id = ?1 AND source_url = ?2 AND sales_status = 'complete')",
                params![card.catalog_id, source],
                |row| row.get(0),
            )?;
            if !indexed {
                return Ok(checkpoint);
            }
        }
        if !has_column(&db, "comc_sales_observations", "grade_notes")? {
            checkpoint.previous_head = None;
            return Ok(checkpoint);
        }
        let mut statement = db.prepare(
            "SELECT sold_on, price_cents, currency, item_uid, grade_notes
             FROM comc_sales_observations JOIN comc_sales_captures USING(capture_sha256)
             WHERE catalog_id = ?1 AND source_file = ?2 AND grade_notes IS NOT NULL
             ORDER BY sold_on DESC LIMIT ?3",
        )?;
        let mut rows = statement
            .query_map(
                params![card.catalog_id, web_sale_evidence(source), MAX_OVERLAP_ROWS + 1],
                read_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.len() > MAX_OVERLAP_ROWS {
            // The last day can straddle the local row limit.
            let truncated_day = &rows[MAX_OVERLAP_ROWS].sold_on;
            let complete_rows = rows.partition_point(|row| row.sold_on > *truncated_day);
            rows.truncate(complete_rows);
        }
        if rows.iter().all(SaleRow::valid) {
            checkpoint.saved_rows = rows;
        }
        if checkpoint.saved_rows.is_empty() {
            checkpoint.previous_head = None;
        }
        Ok(checkpoint)
    }

    /// Seed a market-only deferral from the newest exact-source browser capture.
    /// Its complete observed row set must have survived legacy deduplication,
    /// and a second sale date must close the newest date group.
    pub(crate) fn recent_price_deferral(
        tx: &Transaction<'_>,
        source: &str,
        id: &str,
    ) -> Result<Option<PriceDeferralEvidence>, InventoryError> {
        let Ok(card) = CardReference::from_market_url(source) else { return Ok(None) };
        if card.catalog_id != id || card.condition().is_some() || !has_sales_history(tx)?
            || !has_column(tx, "comc_sales_observations", "grade_notes")? {
            return Ok(None);
        }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let capture = tx.query_row(
            "SELECT capture_sha256, captured_at, strftime('%Y-%m-%dT%H:%M:%fZ', captured_at, '+7 days')
             FROM comc_sales_captures WHERE source_file = ?1 AND source_url = ?2 AND currency_basis = ?3
                AND julianday(captured_at) > julianday('now', '-7 days')
                AND julianday(captured_at) <= julianday('now')
             ORDER BY julianday(captured_at) DESC, capture_sha256 DESC LIMIT 1",
            params![web_sale_evidence(source), source, WEB_CURRENCY_BASIS],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
        ).optional()?;
        let Some((hash, checked_at, recheck_at)) = capture else { return Ok(None) };
        let mut statement = tx.prepare(
            "SELECT sold_on, price_cents, currency, item_uid, grade_notes FROM comc_sales_observations
             WHERE capture_sha256 = ?1 AND catalog_id = ?2 LIMIT ?3"
        )?;
        let mut rows = statement.query_map(params![hash, id, MAX_RECENT_ROWS + 1], read_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if rows.is_empty() || rows.len() > MAX_RECENT_ROWS || !rows.iter().all(|row| row.valid() && row.grade_notes.is_some())
            || fingerprint(id, source, &mut rows) != hash
        {
            return Ok(None);
        }
        rows.retain(SaleRow::standard_raw);
        let Some(newest) = rows.last() else { return Ok(None); };
        if rows.first().is_none_or(|row| row.sold_on == newest.sold_on) {
            // A single date may have continued on an unread page.
            return Ok(None);
        }
        let mut latest = LatestSale {
            sold_on: newest.sold_on.clone(),
            min_price_cents: newest.price_cents,
            max_price_cents: newest.price_cents,
        };
        for row in rows.iter().rev().take_while(|row| row.sold_on == latest.sold_on) {
            latest.min_price_cents = latest.min_price_cents.min(row.price_cents);
            latest.max_price_cents = latest.max_price_cents.max(row.price_cents);
        }
        let (Some(reason), Some(price_cents)) = (latest.deferral_reason(), latest.deferral_price()) else {
            return Ok(None);
        };
        let evidence = PriceDeferralEvidence { sold_on: latest.sold_on, price_cents, checked_at, recheck_at, reason };
        if Self::price_deferral_superseded(tx, source, id, &evidence)? {
            return Ok(None);
        }
        Ok(Some(evidence))
    }

    /// A newer observed sale date or a contradictory same-day price invalidates
    /// a saved deferral, even when the later capture was partially deduplicated.
    pub(crate) fn price_deferral_superseded(
        tx: &Transaction<'_>,
        source: &str,
        id: &str,
        evidence: &PriceDeferralEvidence,
    ) -> Result<bool, InventoryError> {
        let Ok(card) = CardReference::from_market_url(source) else { return Ok(true) };
        if card.catalog_id != id || !evidence.valid() {
            return Ok(true);
        }
        if !has_sales_history(tx)? || !has_column(tx, "comc_sales_observations", "grade_notes")? {
            return Ok(false);
        }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        Ok(tx.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
                WHERE o.catalog_id = ?1 AND c.source_file = ?2 AND c.currency_basis = ?3
                  AND o.currency = 'USD' AND o.grade_notes = '' AND julianday(c.captured_at) > julianday(?4)
                  AND (o.sold_on > ?5 OR (o.sold_on = ?5 AND (
                    (?6 AND o.price_cents >= ?7) OR (NOT ?6 AND o.price_cents <= ?8)
                  )))
             )",
            params![id, web_sale_evidence(source), WEB_CURRENCY_BASIS, evidence.checked_at,
                evidence.sold_on, evidence.reason == PriceDeferralReason::BelowMinimum,
                MIN_MARKET_PRICE_CENTS, MAX_MARKET_PRICE_CENTS],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn condition_storage_ready(db: &Connection) -> Result<bool, InventoryError> {
        Ok((!has_sales_history(db)? || has_column(db, "comc_sales_observations", "grade_notes")?)
            && (!table_exists(db, "comc_sync_price_deferral")? || has_column(db, "comc_sync_price_deferral", "raw_only")?)
            && (!has_activity_storage(db)? || has_column(db, "comc_sync_sales_activity", "raw_only")?))
    }

    /// Older imports omitted the Grade & Notes column. NULL keeps that provenance
    /// unknown rather than interpreting a missing value as an unmarked raw sale.
    pub(crate) fn initialize_condition_storage(db: &Connection) -> Result<(), InventoryError> {
        if has_sales_history(db)? && !has_column(db, "comc_sales_observations", "grade_notes")? {
            db.execute_batch("ALTER TABLE comc_sales_observations ADD COLUMN grade_notes TEXT;")?;
        }
        if table_exists(db, "comc_sync_price_deferral")? && !has_column(db, "comc_sync_price_deferral", "raw_only")? {
            db.execute_batch("ALTER TABLE comc_sync_price_deferral ADD COLUMN raw_only INTEGER NOT NULL DEFAULT 0 CHECK(raw_only IN (0, 1));")?;
        }
        if has_activity_storage(db)? && !has_column(db, "comc_sync_sales_activity", "raw_only")? {
            db.execute_batch("ALTER TABLE comc_sync_sales_activity ADD COLUMN raw_only INTEGER NOT NULL DEFAULT 0 CHECK(raw_only IN (0, 1));")?;
        }
        Ok(())
    }

    pub(crate) fn initialize_activity_storage(db: &Connection) -> Result<(), InventoryError> {
        if !has_activity_storage(db)? {
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS comc_sync_sales_activity (
                    source_url TEXT PRIMARY KEY,
                    catalog_id TEXT NOT NULL,
                    checked_at TEXT NOT NULL,
                    evidence TEXT NOT NULL,
                    deferral_reason TEXT CHECK(deferral_reason IN ('inactive','noRecordedSales','lowVolume')),
                    recheck_at TEXT,
                    raw_only INTEGER NOT NULL DEFAULT 0 CHECK(raw_only IN (0, 1)),
                    CHECK((deferral_reason IS NULL) = (recheck_at IS NULL))
                 );",
            )?;
        }
        Ok(())
    }

    pub(crate) fn has_recorded_sales(tx: &Transaction<'_>, id: &str) -> Result<bool, InventoryError> {
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'comc_sales_observations')",
            [], |row| row.get::<_, bool>(0),
        )? {
            return Ok(false);
        }
        Ok(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_sales_observations WHERE catalog_id = ?1)",
            [id], |row| row.get(0),
        )?)
    }

    /// Any newer exact-source web capture can supersede stored turnover, even
    /// when the importer deduplicated its sale rows against existing history.
    pub(crate) fn activity_superseded(
        tx: &Transaction<'_>, source: &str, id: &str, checked_at: &str,
    ) -> Result<bool, InventoryError> {
        let Ok(card) = CardReference::from_market_url(source) else { return Ok(true) };
        if card.catalog_id != id { return Ok(true); }
        if !has_sales_history(tx)? { return Ok(false); }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        Ok(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_sales_captures
             WHERE source_file = ?1 AND currency_basis = ?2
               AND julianday(captured_at) > julianday(?3))",
            params![web_sale_evidence(source), WEB_CURRENCY_BASIS, checked_at],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn stored_activity(
        tx: &Transaction<'_>, source: &str, id: &str,
    ) -> Result<Option<SalesActivityEvidence>, InventoryError> {
        let Ok(card) = CardReference::from_market_url(source) else { return Ok(None) };
        if card.catalog_id != id || !has_activity_storage(tx)? || !has_column(tx, "comc_sync_sales_activity", "raw_only")? { return Ok(None); }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let record = tx.query_row(
            "SELECT evidence, checked_at, deferral_reason, recheck_at FROM comc_sync_sales_activity
             WHERE source_url = ?1 AND catalog_id = ?2 AND raw_only = 1
               AND julianday(checked_at) <= julianday('now')
               AND (deferral_reason IS NULL OR julianday(recheck_at) > julianday(checked_at))",
            params![source, id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?, row.get::<_, Option<String>>(3)?)),
        ).optional()?;
        let Some((data, checked_at, reason, recheck_at)) = record else { return Ok(None) };
        let Ok(evidence) = serde_json::from_str::<SalesActivity>(&data) else { return Ok(None) };
        if !evidence.valid() { return Ok(None); }
        let deferral_reason = if let Some(reason) = reason {
            let Some(reason) = ActivityReason::from_saved(&reason) else { return Ok(None) };
            if !reason.supported_by(&evidence) || recheck_at.is_none() { return Ok(None); }
            Some(reason)
        } else {
            if recheck_at.is_some() { return Ok(None); }
            None
        };
        Ok(Some(SalesActivityEvidence { evidence, checked_at, deferral_reason, recheck_at }))
    }

    pub(crate) fn save_activity_in_transaction(
        tx: &Transaction<'_>, source: &str, id: &str, activity: &SalesActivity,
        reason: Option<ActivityReason>, cooldown_days: Option<u16>,
    ) -> Result<(), InventoryError> {
        let checked_at: String = tx.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| row.get(0),
        )?;
        Self::save_activity_at_in_transaction(tx, source, id, activity, reason, cooldown_days, &checked_at)
    }

    /// Also used for legacy verified no-sales observations using their original
    /// check time, so migration cannot renew an expired cooldown.
    pub(crate) fn save_activity_at_in_transaction(
        tx: &Transaction<'_>, source: &str, id: &str, activity: &SalesActivity,
        reason: Option<ActivityReason>, cooldown_days: Option<u16>, checked_at: &str,
    ) -> Result<(), InventoryError> {
        let invalid = InventoryError::Invalid("Invalid COMC sales activity evidence.");
        let card = CardReference::from_market_url(source)?;
        if card.catalog_id != id || !activity.valid() { return Err(invalid); }
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let modifier = match (reason, cooldown_days) {
            (Some(reason), Some(days)) if (1..=365).contains(&days) && reason.supported_by(activity) =>
                Some(format!("+{days} days")),
            (None, None) => None,
            _ => return Err(invalid),
        };
        let (checked_at, recheck_at): (Option<String>, Option<String>) = tx.query_row(
            "SELECT CASE WHEN julianday(?1) <= julianday('now') THEN strftime('%Y-%m-%dT%H:%M:%fZ',?1) END,
               CASE WHEN ?2 IS NOT NULL THEN strftime('%Y-%m-%dT%H:%M:%fZ',?1,?2) END",
            params![checked_at, modifier], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let checked_at = checked_at.ok_or(invalid)?;
        if reason.is_some() != recheck_at.is_some() { return Err(invalid); }
        Self::initialize_activity_storage(tx)?;
        Self::initialize_condition_storage(tx)?;
        if !activity.verified_latest() && Self::stored_activity(tx, source, id)?
            .is_some_and(|existing| existing.evidence.verified_latest()) {
            // An unreadable or unsorted result must not erase verified evidence.
            return Ok(());
        }
        let data = serde_json::to_string(activity).map_err(|_| InventoryError::Unavailable)?;
        tx.execute(
            "INSERT INTO comc_sync_sales_activity(source_url, catalog_id, checked_at, evidence, deferral_reason, recheck_at, raw_only)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1) ON CONFLICT(source_url) DO UPDATE SET
               catalog_id = excluded.catalog_id, checked_at = excluded.checked_at,
               evidence = excluded.evidence, deferral_reason = excluded.deferral_reason,
               recheck_at = excluded.recheck_at
             WHERE julianday(excluded.checked_at) >= julianday(comc_sync_sales_activity.checked_at)",
            params![source, id, checked_at, data, reason.map(ActivityReason::as_str), recheck_at],
        )?;
        Ok(())
    }

    /// Legacy history pools rows by catalog ID. Reuse a browser capture only
    /// when its complete row set survived that pooling and its evidence names
    /// this exact card URL. Older or mixed-condition rows remain in History.
    pub(crate) fn research_observation(
        &self,
        card: &CardReference,
    ) -> Result<Option<crate::research::Observation>, InventoryError> {
        let Some(source) = card.source_url.as_deref() else {
            return Ok(None);
        };
        let db = self.connection(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let evidence = web_sale_evidence(source);
        let mut captures = db.prepare(
            "SELECT capture_sha256, captured_at FROM comc_sales_captures
             WHERE source_file = ?1 ORDER BY captured_at DESC",
        )?;
        let selected = captures.query_map([evidence], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let grade_column = if has_column(&db, "comc_sales_observations", "grade_notes")? { "grade_notes" } else { "NULL" };
        let mut rows = db.prepare(&format!(
            "SELECT sold_on, price_cents, currency, item_uid, {grade_column} FROM comc_sales_observations
             WHERE capture_sha256 = ?1 AND catalog_id = ?2 ORDER BY sold_on DESC LIMIT ?3",
        ))?;
        for capture in selected {
            let (hash, observed_at) = capture?;
            let mut sales = rows
                .query_map(params![hash, card.catalog_id, MAX_RECENT_ROWS], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // The capture fingerprint covers multiplicity, including rows
            // discarded by the old cross-condition deduplication.
            if !sales.is_empty() && fingerprint(&card.catalog_id, source, &mut sales.clone()) == hash {
                if card.condition().is_none() {
                    sales.retain(SaleRow::standard_raw);
                    if sales.is_empty() { continue; }
                }
                sales.truncate(20);
                return Ok(Some(crate::research::Observation {
                    observed_at,
                    source: source.into(),
                    condition: None,
                    sales,
                }));
            }
        }
        Ok(None)
    }

    /// Import the observed table while retaining the maximum observed multiplicity of each row.
    /// COMC can repeat the same sales across visits and omits transaction IDs in this table.
    pub fn save(&self, observation: SalesObservation) -> Result<SalesImport, InventoryError> {
        self.save_with_evidence(observation, false)
    }

    /// A manual or catalogue-index read can invalidate a prior market deferral
    /// even if all of its observed sales were already saved.
    pub fn save_verified_read(
        &self,
        observation: SalesObservation,
        latest_sale: Option<LatestSale>,
        sales_activity: Option<SalesActivity>,
    ) -> Result<SalesImport, InventoryError> {
        let card = CardReference::from_market_url(&observation.source_url)?;
        let source = card.source_url.as_deref().ok_or(InventoryError::Unavailable)?;
        let empty = observation.sales.is_empty();
        let no_sales = sales_activity.as_ref().is_some_and(|activity| activity.no_recorded_sales);
        if latest_sale.as_ref().is_some_and(|sale| !sale.valid()) || empty && latest_sale.is_some()
            || sales_activity.as_ref().is_some_and(|activity| !activity.valid())
            || no_sales && observation.sales.iter().any(SaleRow::standard_raw)
        {
            return Err(InventoryError::Invalid("Invalid latest COMC sale evidence."));
        }
        let mut db = self.connection(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let imported = if empty {
            SalesImport { added: 0 }
        } else {
            Self::save_in_transaction(&tx, observation, &card.catalog_id)?
        };
        Self::clear_conflicting_price_deferral(
            &tx, source, &card.catalog_id, latest_sale.as_ref(), no_sales,
        )?;
        if let Some(activity) = sales_activity.as_ref() {
            Self::save_activity_in_transaction(&tx, source, &card.catalog_id, activity, None, None)?;
        }
        tx.commit()?;
        Ok(imported)
    }

    pub(crate) fn clear_conflicting_price_deferral(
        tx: &Transaction<'_>,
        source: &str,
        id: &str,
        latest_sale: Option<&LatestSale>,
        no_sales: bool,
    ) -> Result<(), InventoryError> {
        if !no_sales && latest_sale.is_none() {
            return Ok(());
        }
        if !tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'comc_sync_price_deferral')",
            [], |row| row.get::<_, bool>(0),
        )? {
            return Ok(());
        }
        let reason = latest_sale.and_then(LatestSale::deferral_reason).map(PriceDeferralReason::as_str);
        tx.execute(
            "DELETE FROM comc_sync_price_deferral WHERE source_url = ?1 AND catalog_id = ?2
             AND (?3 IS NULL OR reason <> ?3)",
            params![source, id, reason],
        )?;
        Ok(())
    }

    pub fn save_user_transcription(
        &self,
        observation: SalesObservation,
    ) -> Result<SalesImport, InventoryError> {
        self.save_with_evidence(observation, true)
    }

    fn save_with_evidence(
        &self,
        observation: SalesObservation,
        transcribed: bool,
    ) -> Result<SalesImport, InventoryError> {
        let capture = PreparedSalesCapture::new(observation, transcribed)?;
        let mut db = self.connection(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let imported = capture.save(&tx)?;
        tx.commit()?;
        Ok(imported)
    }

    pub(crate) fn save_in_transaction(
        tx: &Transaction<'_>,
        observation: SalesObservation,
        expected_catalog_id: &str,
    ) -> Result<SalesImport, InventoryError> {
        let capture = PreparedSalesCapture::new(observation, false)?;
        if capture.catalog_id != expected_catalog_id {
            return Err(InventoryError::Invalid(
                "The COMC sales page does not match the queued card.",
            ));
        }
        capture.save(tx)
    }
}

struct PreparedSalesCapture {
    catalog_id: String,
    base: String,
    source: String,
    evidence: String,
    currency_basis: &'static str,
    capture: String,
    sales: Vec<SaleRow>,
}

impl PreparedSalesCapture {
    fn new(observation: SalesObservation, transcribed: bool) -> Result<Self, InventoryError> {
        let card = CardReference::from_market_url(&observation.source_url)?;
        let source = card
            .source_url
            .as_deref()
            .ok_or(InventoryError::Unavailable)?;
        let base = if source.rsplit('/').next() == Some(card.catalog_id.as_str()) {
            source
        } else {
            source
                .rsplitn(4, '/')
                .nth(3)
                .ok_or(InventoryError::Unavailable)?
        }
        .to_owned();
        let evidence = if transcribed {
            format!("User-provided COMC Recent Sales transcription from {source}")
        } else {
            web_sale_evidence(source)
        };
        let currency_basis = if transcribed {
            "USD card prices transcribed from the user’s COMC Recent Sales table."
        } else {
            WEB_CURRENCY_BASIS
        };
        if observation.sales.is_empty()
            || observation.sales.len() > MAX_RECENT_ROWS
            || !observation.sales.iter().all(SaleRow::valid)
        {
            return Err(InventoryError::Invalid(
                "Invalid or empty COMC Recent Sales table.",
            ));
        }
        let mut sales = observation.sales;
        let capture = fingerprint(&card.catalog_id, source, &mut sales);
        Ok(Self {
            catalog_id: card.catalog_id,
            base,
            source: source.to_owned(),
            evidence,
            currency_basis,
            capture,
            sales,
        })
    }

    fn save(self, tx: &Transaction<'_>) -> Result<SalesImport, InventoryError> {
        SalesHistory::initialize_condition_storage(tx)?;
        if !has_catalog_cards(tx)? {
            tx.execute_batch(
                "CREATE TABLE comc_sales_cards (
                    catalog_id TEXT PRIMARY KEY NOT NULL
                        CHECK(length(catalog_id) > 0 AND catalog_id NOT GLOB '*[^0-9]*'),
                    source_url TEXT NOT NULL
                 );
                 INSERT INTO comc_sales_cards(catalog_id, source_url)
                 SELECT o.catalog_id, max(c.source_url)
                 FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
                 GROUP BY o.catalog_id;",
            )?;
        }
        tx.execute(
            "INSERT INTO comc_sales_cards(catalog_id, source_url) VALUES(?1, ?2)
             ON CONFLICT(catalog_id) DO UPDATE SET source_url = excluded.source_url",
            params![self.catalog_id, self.base],
        )?;
        let inserted = tx.execute(
            "INSERT INTO comc_sales_captures(capture_sha256, source_file, source_url, captured_at, currency_basis)
             VALUES(?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%fZ','now'), ?4)
             ON CONFLICT(capture_sha256) DO NOTHING",
            params![self.capture, self.evidence, self.base, self.currency_basis],
        )?;
        if inserted == 0 {
            return Ok(SalesImport { added: 0 });
        }
        let mut known = BTreeMap::<SaleRow, usize>::new();
        {
            let mut statement = tx.prepare(
                "SELECT o.sold_on, o.price_cents, o.currency, o.item_uid, o.grade_notes, count(*)
                 FROM comc_sales_observations o JOIN comc_sales_captures c USING(capture_sha256)
                 WHERE o.catalog_id = ?1 AND (o.grade_notes IS NULL OR c.source_file IN (?2, ?3))
                 GROUP BY o.sold_on, o.price_cents, o.currency, o.item_uid, o.grade_notes",
            )?;
            for row in
                statement.query_map(params![self.catalog_id, web_sale_evidence(&self.source), format!("User-provided COMC Recent Sales transcription from {}", self.source)], |row| Ok((read_row(row)?, row.get(5)?)))?
            {
                let (sale, count) = row?;
                known.insert(sale, count);
            }
        }
        let mut seen = BTreeMap::new();
        let mut added = 0;
        for (index, sale) in self.sales.into_iter().enumerate() {
            let count = seen.entry(sale.clone()).or_insert(0);
            *count += 1;
            if *count > known.get(&sale).copied().unwrap_or(0) {
                added += tx.execute(
                    "INSERT INTO comc_sales_observations(capture_sha256, row_number, catalog_id, item_uid, sold_on, price_cents, currency, grade_notes)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![self.capture, index + 1, self.catalog_id, sale.item_uid, sale.sold_on, sale.price_cents, sale.currency, sale.grade_notes],
                )?;
            }
        }
        Ok(SalesImport { added })
    }
}

fn web_sale_evidence(source: &str) -> String {
    format!("COMC Recent Sales displayed on {source}")
}

pub(crate) fn has_column(db: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)", params![table, column], |row| row.get(0))
}

fn table_exists(db: &Connection, table: &str) -> rusqlite::Result<bool> {
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)", [table], |row| row.get(0))
}

fn has_activity_storage(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'comc_sync_sales_activity')",
        [], |row| row.get(0),
    )
}

fn has_sales_history(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT count(*) = 2 FROM sqlite_schema
         WHERE type = 'table' AND name IN ('comc_sales_captures', 'comc_sales_observations')",
        [],
        |row| row.get(0),
    )
}

fn has_catalog_cards(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='comc_sales_cards')",
        [],
        |row| row.get(0),
    )
}

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SaleRow> {
    Ok(SaleRow {
        sold_on: row.get(0)?,
        price_cents: row.get(1)?,
        currency: row.get(2)?,
        item_uid: row.get(3)?,
        grade_notes: row.get(4)?,
    })
}

fn fingerprint(catalog_id: &str, source: &str, rows: &mut [SaleRow]) -> String {
    rows.sort();
    let mut digest = Sha256::new();
    let verified_notes = rows.iter().any(|row| row.grade_notes.is_some());
    if verified_notes {
        digest.update(b"comc-recent-sales-v2\n");
        digest.update(source.as_bytes());
        digest.update(b"\n");
    } else {
        digest.update(b"comc-recent-sales-v1\n");
    }
    digest.update(catalog_id.as_bytes());
    for row in rows {
        digest.update(format!(
            "\n{}:{}:{}:{}",
            row.sold_on,
            row.price_cents,
            row.currency,
            row.item_uid.as_deref().unwrap_or("")
        ));
        if verified_notes {
            if let Some(notes) = &row.grade_notes {
                digest.update(format!(":{}:", notes.len()));
                digest.update(notes.as_bytes());
            } else {
                digest.update(b":unknown");
            }
        }
    }
    format!("{:x}", digest.finalize())
}
