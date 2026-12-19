//! Product-owned SQLite storage for completed sales observed on COMC card pages.
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
use url::Url;

use crate::InventoryError;

const HOST: &str = "www.comc.com";
const MAX_RECENT_ROWS: usize = 20_000;
const MAX_DISPLAY_ROWS: usize = 2_000;
const MAX_OVERLAP_ROWS: usize = 512;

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
}

impl SaleRow {
    pub(crate) fn valid(&self) -> bool {
        let [year, month, day] = self.sold_on.split('-').collect::<Vec<_>>()[..] else {
            return false;
        };
        let widths = [(year, 4), (month, 2), (day, 2)];
        if widths
            .iter()
            .any(|(part, width)| part.len() != *width || !part.bytes().all(|b| b.is_ascii_digit()))
        {
            return false;
        }
        let (Ok(year), Ok(month), Ok(day)) =
            (year.parse::<u16>(), month.parse::<u8>(), day.parse::<u8>())
        else {
            return false;
        };
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => return false,
        };
        (2000..=2100).contains(&year)
            && (1..=days).contains(&day)
            && (0..=1_000_000_000).contains(&self.price_cents)
            && self.currency == "USD"
            && self.item_uid.as_deref().is_none_or(is_id)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesReadCheckpoint {
    previous_head: Option<String>,
    saved_rows: Vec<SaleRow>,
}

impl SalesReadCheckpoint {
    pub fn has_previous_page(&self) -> bool {
        self.previous_head.is_some()
    }

    pub fn overlap_row_count(&self) -> usize {
        self.saved_rows.len()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SalesObservation {
    pub source_url: String,
    pub sales: Vec<SaleRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SalesQuery {
    pub card: Option<String>,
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
            let mut statement = db.prepare(
                "SELECT sold_on, price_cents, currency, item_uid FROM comc_sales_observations
                 WHERE catalog_id = ?1 ORDER BY sold_on DESC, capture_sha256, row_number LIMIT ?2",
            )?;
            sales = statement
                .query_map(params![card.catalog_id, MAX_DISPLAY_ROWS], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
        }
        Ok(SalesPage {
            cards,
            selected,
            sales,
            saved_cards,
            saved_sales,
        })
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
            previous_head,
            saved_rows: Vec::new(),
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
        let mut statement = db.prepare(
            "SELECT sold_on, price_cents, currency, item_uid
             FROM comc_sales_observations JOIN comc_sales_captures USING(capture_sha256)
             WHERE catalog_id = ?1 AND source_file = ?2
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
        let mut rows = db.prepare(
            "SELECT sold_on, price_cents, currency, item_uid FROM comc_sales_observations
             WHERE capture_sha256 = ?1 AND catalog_id = ?2 ORDER BY sold_on DESC LIMIT ?3",
        )?;
        for capture in selected {
            let (hash, observed_at) = capture?;
            let mut sales = rows
                .query_map(params![hash, card.catalog_id, MAX_RECENT_ROWS], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // The capture fingerprint covers multiplicity, including rows
            // discarded by the old cross-condition deduplication.
            if !sales.is_empty() && fingerprint(&card.catalog_id, &mut sales.clone()) == hash {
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
            "USD declared in card-page priceCurrency metadata; Recent Sales rows display $."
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
        let capture = fingerprint(&card.catalog_id, &mut sales);
        Ok(Self {
            catalog_id: card.catalog_id,
            base,
            evidence,
            currency_basis,
            capture,
            sales,
        })
    }

    fn save(self, tx: &Transaction<'_>) -> Result<SalesImport, InventoryError> {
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
                "SELECT sold_on, price_cents, currency, item_uid, count(*)
                 FROM comc_sales_observations WHERE catalog_id = ?1
                 GROUP BY sold_on, price_cents, currency, item_uid",
            )?;
            for row in
                statement.query_map([&self.catalog_id], |row| Ok((read_row(row)?, row.get(4)?)))?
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
                    "INSERT INTO comc_sales_observations(capture_sha256, row_number, catalog_id, item_uid, sold_on, price_cents, currency)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![self.capture, index + 1, self.catalog_id, sale.item_uid, sale.sold_on, sale.price_cents, sale.currency],
                )?;
            }
        }
        Ok(SalesImport { added })
    }
}

fn web_sale_evidence(source: &str) -> String {
    format!("COMC Recent Sales displayed on {source}")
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
    })
}

fn fingerprint(catalog_id: &str, rows: &mut [SaleRow]) -> String {
    rows.sort();
    let mut digest = Sha256::new();
    digest.update(b"comc-recent-sales-v1\n");
    digest.update(catalog_id.as_bytes());
    for row in rows {
        digest.update(format!(
            "\n{}:{}:{}:{}",
            row.sold_on,
            row.price_cents,
            row.currency,
            row.item_uid.as_deref().unwrap_or("")
        ));
    }
    format!("{:x}", digest.finalize())
}
