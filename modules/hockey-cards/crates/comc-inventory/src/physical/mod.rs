//! Physical copies and their explicitly requested price observations.
#[cfg(target_os = "linux")]
mod ocr;
mod photos;

use crate::{
    catalog_index::CatalogIndex,
    sales::{CardReference, LatestSale},
    InventoryError,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

const PAGE_SIZE: u32 = 30;

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Request {
    List { page: u32 },
    Image { id: i64 },
    Identify { image: String },
    Search { query: String },
    Save { catalog_id: String, image: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    catalog_id: String,
    title: String,
    source_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Copy {
    id: i64,
    card: Candidate,
    checked_at: Option<String>,
    sale: Option<LatestSale>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    copies: Vec<Copy>,
    has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Identification {
    text: String,
    matches: Vec<Candidate>,
    warning: Option<&'static str>,
}

pub struct PhysicalInventory<'a>(pub &'a CatalogIndex);

impl PhysicalInventory<'_> {
    fn connection(&self) -> Result<Connection, InventoryError> {
        let db = self.0.connection()?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS hockey_physical_copies (
                id INTEGER PRIMARY KEY,
                catalog_id TEXT NOT NULL,
                title TEXT NOT NULL,
                source_url TEXT NOT NULL,
                screenshot BLOB NOT NULL
             );
             CREATE INDEX IF NOT EXISTS hockey_physical_copies_catalogue
                ON hockey_physical_copies(catalog_id);
             CREATE TABLE IF NOT EXISTS hockey_physical_prices (
                catalog_id TEXT PRIMARY KEY,
                checked_at TEXT NOT NULL,
                sold_on TEXT,
                min_price_cents INTEGER,
                max_price_cents INTEGER
             );",
        )?;
        Ok(db)
    }

    pub fn execute(&self, request: Request) -> Result<serde_json::Value, InventoryError> {
        fn value(data: impl Serialize) -> Result<serde_json::Value, InventoryError> {
            serde_json::to_value(data).map_err(|_| InventoryError::Unavailable)
        }
        match request {
            Request::List { page } => value(self.list(page)?),
            Request::Image { id } => {
                let image: Vec<u8> = self
                    .connection()?
                    .query_row(
                        "SELECT screenshot FROM hockey_physical_copies WHERE id = ?1",
                        [id],
                        |row| row.get(0),
                    )
                    .optional()?
                    .ok_or(InventoryError::Invalid(
                        "That physical copy is unavailable.",
                    ))?;
                value(STANDARD.encode(image))
            }
            Request::Search { query } => value(self.search(&query, false)?),
            Request::Identify { image } => value(self.identify(&image)?),
            Request::Save { catalog_id, image } => {
                let db = self.connection()?;
                let card = self.candidate(&db, &catalog_id)?;
                let screenshot = photos::prepare(&image)?;
                db.execute(
                    "INSERT INTO hockey_physical_copies(catalog_id,title,source_url,screenshot)
                     VALUES (?1,?2,?3,?4)",
                    params![card.catalog_id, card.title, card.source_url, screenshot],
                )?;
                value(db.last_insert_rowid())
            }
        }
    }

    fn list(&self, page: u32) -> Result<Page, InventoryError> {
        let db = self.connection()?;
        let mut statement = db.prepare(
            "SELECT c.id,c.catalog_id,c.title,c.source_url,p.checked_at,p.sold_on,
                    p.min_price_cents,p.max_price_cents
             FROM hockey_physical_copies c LEFT JOIN hockey_physical_prices p USING(catalog_id)
             ORDER BY c.id DESC LIMIT ?1 OFFSET ?2",
        )?;
        let mut copies = statement
            .query_map(
                params![PAGE_SIZE + 1, u64::from(page) * u64::from(PAGE_SIZE)],
                |row| {
                    let sold_on: Option<String> = row.get(5)?;
                    let sale = match sold_on {
                        Some(sold_on) => Some(LatestSale {
                            sold_on,
                            min_price_cents: row.get(6)?,
                            max_price_cents: row.get(7)?,
                        }),
                        None => None,
                    };
                    Ok(Copy {
                        id: row.get(0)?,
                        card: candidate_row(row, 1)?,
                        checked_at: row.get(4)?,
                        sale,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = copies.len() > PAGE_SIZE as usize;
        copies.truncate(PAGE_SIZE as usize);
        Ok(Page { copies, has_more })
    }

    fn identify(&self, image: &str) -> Result<Identification, InventoryError> {
        let jpeg = photos::prepare(image)?;
        #[cfg(target_os = "linux")]
        let recognized = ocr::read(&jpeg);
        #[cfg(not(target_os = "linux"))]
        let recognized: Result<String, &'static str> = Err(
            "Screenshot recognition is available on Ubuntu. You can search the catalogue manually.",
        );
        let _ = jpeg;
        match recognized {
            Ok(text) if !text.is_empty() => {
                let matches = self.search(&text, true)?;
                Ok(Identification {
                    text,
                    matches,
                    warning: None,
                })
            }
            Ok(_) => Ok(Identification {
                text: String::new(),
                matches: Vec::new(),
                warning: Some("No card text was detected. Search the catalogue manually."),
            }),
            Err(warning) => Ok(Identification {
                text: String::new(),
                matches: Vec::new(),
                warning: Some(warning),
            }),
        }
    }

    fn search(&self, text: &str, from_image: bool) -> Result<Vec<Candidate>, InventoryError> {
        let mut words = Vec::new();
        for word in text
            .chars()
            .take(1024)
            .collect::<String>()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty() && (!from_image || word.len() >= 3))
            .map(str::to_lowercase)
        {
            if !words.contains(&word) {
                words.push(word);
            }
            if words.len() == 24 {
                break;
            }
        }
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let db = self.connection()?;
        let sources = catalogue_sources(&db)?;
        let sql = format!(
            "WITH candidates AS ({sources}),
             scored AS (
                 SELECT catalog_id, title, source_url, priority,
                   (SELECT count(*) FROM json_each(?1)
                    WHERE instr(lower(title || ' ' || replace(source_url,'_',' ')), value) > 0) AS score
                 FROM candidates
                 WHERE source_url LIKE 'https://www.comc.com/Cards/Hockey/%'
                   AND length(source_url)-length(replace(source_url,'/',''))=9
             ), ranked AS (
                 SELECT *, row_number() OVER(PARTITION BY catalog_id ORDER BY score DESC, priority, source_url) AS rank
                 FROM scored WHERE score >= ?2
             )
             SELECT catalog_id,title,source_url FROM ranked WHERE rank=1
             ORDER BY score DESC, priority, title, catalog_id LIMIT 20"
        );
        let threshold = if from_image {
            words.len().min(2)
        } else {
            words.len()
        };
        let json = serde_json::to_string(&words).map_err(|_| InventoryError::Unavailable)?;
        let mut statement = db.prepare(&sql)?;
        let matches = statement
            .query_map(params![json, threshold], |row| candidate_row(row, 0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(matches.into_iter().filter_map(valid_candidate).collect())
    }

    fn candidate(&self, db: &Connection, id: &str) -> Result<Candidate, InventoryError> {
        let sql = format!(
            "SELECT catalog_id,title,source_url FROM ({})
                           WHERE catalog_id=?1 ORDER BY priority, source_url",
            catalogue_sources(db)?
        );
        let mut statement = db.prepare(&sql)?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            if let Some(card) = valid_candidate(candidate_row(row, 0)?) {
                return Ok(card);
            }
        }
        Err(InventoryError::Invalid(
            "Choose an exact variant from the saved hockey catalogue.",
        ))
    }

    pub fn price_targets(&self) -> Result<Vec<(String, String)>, InventoryError> {
        let db = self.connection()?;
        let mut statement = db.prepare(
            "SELECT catalog_id, min(source_url) FROM hockey_physical_copies
             GROUP BY catalog_id ORDER BY catalog_id",
        )?;
        let targets = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(targets)
    }

    pub fn save_price(&self, id: &str, sale: Option<&LatestSale>) -> Result<(), InventoryError> {
        if sale.is_some_and(|sale| !sale.valid()) {
            return Err(InventoryError::Invalid("COMC returned an invalid price."));
        }
        self.connection()?.execute(
            "INSERT INTO hockey_physical_prices(catalog_id,checked_at,sold_on,min_price_cents,max_price_cents)
             VALUES (?1,CURRENT_TIMESTAMP,?2,?3,?4) ON CONFLICT(catalog_id) DO UPDATE SET
                checked_at=excluded.checked_at,sold_on=excluded.sold_on,
                min_price_cents=excluded.min_price_cents,max_price_cents=excluded.max_price_cents",
            params![id, sale.map(|s| &s.sold_on), sale.map(|s| s.min_price_cents), sale.map(|s| s.max_price_cents)],
        )?;
        Ok(())
    }
}

fn candidate_row(row: &Row<'_>, offset: usize) -> rusqlite::Result<Candidate> {
    Ok(Candidate {
        catalog_id: row.get(offset)?,
        title: row.get(offset + 1)?,
        source_url: row.get(offset + 2)?,
    })
}

fn valid_candidate(mut candidate: Candidate) -> Option<Candidate> {
    let card = CardReference::from_market_url(&candidate.source_url).ok()?;
    if card.catalog_id != candidate.catalog_id
        || card.condition().is_some()
        || !candidate
            .source_url
            .starts_with("https://www.comc.com/Cards/Hockey/")
    {
        return None;
    }
    if candidate.title.is_empty() {
        candidate.title = candidate
            .source_url
            .split('/')
            .skip(5)
            .take(4)
            .collect::<Vec<_>>()
            .join(" ")
            .replace('_', " ");
    }
    Some(candidate)
}

fn catalogue_sources(db: &Connection) -> Result<String, InventoryError> {
    let mut sources =
        vec!["SELECT '' AS catalog_id, '' AS title, '' AS source_url, 3 AS priority WHERE 0"];
    let exists = |name: &str| -> rusqlite::Result<bool> {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)",
            [name],
            |row| row.get(0),
        )
    };
    if exists("comc_index_cards")? {
        sources.push(
            "SELECT catalog_id,title,source_url,0 FROM comc_index_cards WHERE sport='Hockey'",
        );
    }
    if exists("comc_sync_market")? {
        sources.push(
            "SELECT catalog_id,coalesce(json_extract(card,'$.title'),''),source_url,1
                      FROM comc_sync_market WHERE catalog_id IS NOT NULL AND json_valid(card)",
        );
    }
    if exists("comc_sales_cards")? {
        sources.push("SELECT catalog_id,'',source_url,2 FROM comc_sales_cards WHERE source_url LIKE 'https://www.comc.com/Cards/Hockey/%'");
    }
    Ok(sources.join(" UNION ALL "))
}
