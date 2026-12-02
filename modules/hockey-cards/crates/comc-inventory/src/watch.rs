//! Durable diff of complete scans of the COMC numbered rookie watch.
use crate::{
    market::{ListingFormat, MarketCard, MarketView},
    sales::CardReference,
    InventoryError,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::ErrorKind,
    path::PathBuf,
    time::Duration,
};

const PAGES: usize = 10;
const SCARCE_MAX_COPIES: u32 = 99;
const INVALID_SCAN: InventoryError =
    InventoryError::Invalid("Expected ten complete COMC watch pages.");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchScan {
    pages: Vec<MarketView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReceipt {
    pub captured_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchDigest {
    alerts: Vec<WatchAlert>,
    last_scan_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WatchAlert {
    id: i64,
    kind: &'static str,
    title: String,
    listing_url: String,
    observed_at: String,
    asking_cents: Option<i64>,
    prior_asking_cents: Option<i64>,
    available_copies: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acknowledgement {
    ids: Vec<i64>,
}

impl Acknowledgement {
    pub fn from_ids(ids: Vec<i64>) -> Self {
        Self { ids }
    }
}

pub struct WatchStore(PathBuf);

impl WatchStore {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    fn connect(&self) -> Result<Connection, InventoryError> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&self.0) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => return Err(InventoryError::Unavailable),
        };
        let info = fs::symlink_metadata(&self.0).map_err(|_| InventoryError::Unavailable)?;
        if !info.is_file() {
            return Err(InventoryError::Unavailable);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if info.permissions().mode() & 0o077 != 0 {
                return Err(InventoryError::Unavailable);
            }
        }
        let db = Connection::open(&self.0)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS watch_scan (
                singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
                captured_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS watch_native_schedule (
                singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
                enabled INTEGER NOT NULL CHECK(enabled IN (0, 1))
            );
            CREATE TABLE IF NOT EXISTS watch_card (
                catalog_id TEXT NOT NULL,
                condition TEXT NOT NULL,
                asking_cents INTEGER,
                PRIMARY KEY (catalog_id, condition)
            );
            CREATE TABLE IF NOT EXISTS watch_alert (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                listing_url TEXT NOT NULL,
                observed_at TEXT NOT NULL,
                asking_cents INTEGER,
                prior_asking_cents INTEGER,
                available_copies INTEGER
            );",
        )?;
        Ok(db)
    }

    pub fn last_scan_at(&self) -> Result<Option<String>, InventoryError> {
        last_scan(&self.connect()?)
    }

    pub fn native_enabled(&self) -> Result<bool, InventoryError> {
        let db = self.connect()?;
        Ok(db
            .query_row(
                "SELECT enabled FROM watch_native_schedule WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    pub fn set_native_enabled(&self, enabled: bool) -> Result<(), InventoryError> {
        self.connect()?.execute(
            "INSERT INTO watch_native_schedule(singleton, enabled) VALUES (1, ?1)
             ON CONFLICT(singleton) DO UPDATE SET enabled = excluded.enabled",
            [enabled],
        )?;
        Ok(())
    }

    pub fn observe(&self, scan: WatchScan) -> Result<ScanReceipt, InventoryError> {
        let (captured_at, cards) = scan.cards()?;
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous_scan = last_scan(&tx)?;
        if previous_scan
            .as_ref()
            .is_some_and(|last| last >= &captured_at)
        {
            return Ok(ScanReceipt { captured_at });
        }

        {
            let mut previous = tx.prepare(
                "SELECT asking_cents FROM watch_card WHERE catalog_id = ?1 AND condition = ?2",
            )?;
            let mut upsert = tx.prepare(
                "INSERT INTO watch_card(catalog_id, condition, asking_cents)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(catalog_id, condition) DO UPDATE SET asking_cents = excluded.asking_cents",
            )?;
            let mut alert = tx.prepare(
                "INSERT INTO watch_alert(title, listing_url, observed_at, asking_cents, prior_asking_cents, available_copies)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for ((catalog_id, condition), card) in cards {
                let asking = fixed_ask(card);
                let prior = previous
                    .query_row(params![catalog_id, condition], |row| {
                        row.get::<_, Option<i64>>(0)
                    })
                    .optional()?;
                let price_drop = prior
                    .flatten()
                    .zip(asking)
                    .is_some_and(|(old, new)| new < old)
                    && card
                        .copies_for_sale
                        .is_some_and(|copies| copies <= SCARCE_MAX_COPIES);
                if previous_scan.is_some() && (prior.is_none() || price_drop) {
                    alert.execute(params![
                        card.title,
                        card.source_url,
                        captured_at,
                        asking,
                        prior.flatten(),
                        card.copies_for_sale,
                    ])?;
                }
                upsert.execute(params![catalog_id, condition, asking])?;
            }
        }
        tx.execute(
            "INSERT INTO watch_scan(singleton, captured_at) VALUES (1, ?1)
             ON CONFLICT(singleton) DO UPDATE SET captured_at = excluded.captured_at",
            [&captured_at],
        )?;
        tx.commit()?;
        Ok(ScanReceipt { captured_at })
    }

    pub fn digest(&self) -> Result<WatchDigest, InventoryError> {
        let mut db = self.connect()?;
        let tx = db.transaction()?;
        let last_scan_at = last_scan(&tx)?;
        let mut query = tx.prepare(
            "SELECT id, title, listing_url, observed_at, asking_cents, prior_asking_cents, available_copies
             FROM watch_alert ORDER BY observed_at DESC, id DESC",
        )?;
        let alerts = query
            .query_map([], |row| {
                let prior_asking_cents = row.get::<_, Option<i64>>(5)?;
                Ok(WatchAlert {
                    id: row.get(0)?,
                    kind: if prior_asking_cents.is_some() {
                        "price_drop"
                    } else {
                        "first_seen"
                    },
                    title: row.get(1)?,
                    listing_url: row.get(2)?,
                    observed_at: row.get(3)?,
                    asking_cents: row.get(4)?,
                    prior_asking_cents,
                    available_copies: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(WatchDigest {
            alerts,
            last_scan_at,
        })
    }

    pub fn acknowledge(&self, input: Acknowledgement) -> Result<(), InventoryError> {
        if input.ids.is_empty() || input.ids.len() > 1_000 || input.ids.iter().any(|id| *id <= 0) {
            return Err(InventoryError::Invalid("Invalid COMC watch alert IDs."));
        }
        let mut db = self.connect()?;
        let tx = db.transaction()?;
        {
            let mut delete = tx.prepare("DELETE FROM watch_alert WHERE id = ?1")?;
            for id in input.ids {
                delete.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

type WatchCards<'a> = HashMap<(String, String), &'a MarketCard>;

impl WatchScan {
    pub const PAGE_COUNT: usize = PAGES;

    pub fn from_pages(pages: Vec<MarketView>) -> Self {
        Self { pages }
    }

    fn cards(&self) -> Result<(String, WatchCards<'_>), InventoryError> {
        if self.pages.len() != PAGES {
            return Err(INVALID_SCAN);
        }
        let mut cards = WatchCards::new();
        let mut captured_at = "";
        let mut page_signatures = HashSet::new();
        for page in &self.pages {
            page.validate()?;
            let mut urls = page
                .cards
                .iter()
                .map(|card| card.source_url.as_str())
                .collect::<Vec<_>>();
            urls.sort_unstable();
            if !page_signatures.insert(urls) {
                return Err(InventoryError::Invalid(
                    "COMC repeated a watch result page.",
                ));
            }
            let at = page.captured_at.as_bytes();
            // Date.toISOString() yields a fixed-width UTC timestamp that sorts chronologically.
            if at.len() != 24
                || at.iter().enumerate().any(|(index, byte)| match index {
                    4 | 7 => *byte != b'-',
                    10 => *byte != b'T',
                    13 | 16 => *byte != b':',
                    19 => *byte != b'.',
                    23 => *byte != b'Z',
                    _ => !byte.is_ascii_digit(),
                })
                || captured_at > page.captured_at.as_str()
            {
                return Err(INVALID_SCAN);
            }
            captured_at = &page.captured_at;
            for card in &page.cards {
                let (catalog_id, condition) =
                    CardReference::from_market_url(&card.source_url)?.research_key();
                let key = (catalog_id, condition.unwrap_or_default());
                cards
                    .entry(key)
                    .and_modify(|current| {
                        if fixed_ask(card)
                            .is_some_and(|new| fixed_ask(current).is_none_or(|old| new < old))
                        {
                            *current = card;
                        }
                    })
                    .or_insert(card);
            }
        }
        Ok((captured_at.to_owned(), cards))
    }
}

fn fixed_ask(card: &MarketCard) -> Option<i64> {
    if card.format == ListingFormat::FixedPrice {
        card.asking_cents
    } else {
        None
    }
}

fn last_scan(db: &Connection) -> Result<Option<String>, InventoryError> {
    Ok(db
        .query_row(
            "SELECT captured_at FROM watch_scan WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

#[cfg(test)]
mod tests;
