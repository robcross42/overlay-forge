//! Read-only COMC catalogue discovery, kept separate from owned inventory.
use crate::InventoryError;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::Duration};
use url::Url;

const SPORTS: &[(&str, bool)] = &[("Hockey", true)];
const FAMILIES: &[(&str, &str)] = &[
    ("topps-chrome", "Topps Chrome"),
    ("panini-prizm", "Panini Prizm"),
    ("bowman-chrome", "Bowman Chrome"),
    ("donruss-optic", "Donruss Optic"),
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogScope {
    pub key: String,
    pub sport: String,
    pub season: String,
    pub family: String,
    pub query: String,
    pub filter: String,
}

impl CatalogScope {
    pub fn all() -> Vec<Self> {
        let mut scopes = Vec::new();
        for year in 2021..=2025 {
            scopes.push(Self {
                key: format!("young-guns-{year}"),
                sport: "Hockey".into(),
                season: format!("{year}-{:02}", (year + 1) % 100),
                family: "young-guns".into(),
                query: "Young Guns".into(),
                filter: "all".into(),
            });
            for &(sport, seasonal) in SPORTS {
                let season = if seasonal {
                    format!("{year}-{:02}", (year + 1) % 100)
                } else {
                    year.to_string()
                };
                for &(family, query) in FAMILIES {
                    for filter in ["rookie", "numbered"] {
                        scopes.push(Self {
                            key: format!("{family}-{}-{season}-{filter}", sport.to_lowercase()),
                            sport: sport.into(),
                            season: season.clone(),
                            family: family.into(),
                            query: query.into(),
                            filter: filter.into(),
                        });
                    }
                }
            }
        }
        scopes
    }

    pub fn start_url(&self) -> String {
        let term = self.query.replace(' ', "+");
        let filter = match self.filter.as_str() {
            "rookie" => ",_RC",
            "numbered" => ",_SN",
            _ => "",
        };
        format!(
            "https://www.comc.com/Cards/{}/{},sc{},={term}",
            self.sport, self.season, filter
        )
    }

    fn accepts(&self, card: &CatalogCard) -> bool {
        let Ok(url) = Url::parse(&card.source_url) else { return false };
        if url.scheme() != "https" || url.host_str() != Some("www.comc.com")
            || url.port_or_known_default() != Some(443) || !url.username().is_empty()
            || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
            return false;
        }
        let Some(parts) = url.path_segments().map(|parts| parts.collect::<Vec<_>>()) else {
            return false;
        };
        let ["Cards", sport, season, set, number, subject, id] = parts.as_slice() else {
            return false;
        };
        if *sport != self.sport || *season != self.season || !is_id(id)
            || number.is_empty() || subject.is_empty() {
            return false;
        }
        match self.family.as_str() {
            "young-guns" => is_young_guns(set, subject),
            "topps-chrome" => set.contains("Topps_Chrome"),
            "panini-prizm" => set.contains("Panini_Prizm") || set.starts_with("Prizm_-"),
            "bowman-chrome" => set.contains("Bowman_Chrome") || set.contains("Bowman_-_Chrome"),
            "donruss-optic" => set.contains("Donruss_Optic"),
            _ => false,
        }
    }
}

pub(crate) fn is_young_guns(set: &str, subject: &str) -> bool {
    (set.starts_with("Upper_Deck_Series_1_-")
        || set.starts_with("Upper_Deck_Series_2_-")
        || set.starts_with("Upper_Deck_Extended_Series_-")
        || set.starts_with("Upper_Deck_-"))
        && subject.contains("Young_Guns")
}

fn is_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogCard {
    pub source_url: String,
    pub title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogPage {
    pub url: String,
    pub page: u32,
    pub total_pages: u32,
    pub page_size: u32,
    pub sort: String,
    pub cards: Vec<CatalogCard>,
    pub next_url: Option<String>,
    pub all_items: bool,
    pub filter: String,
    pub query: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogProgress {
    pub scopes: usize,
    pub completed_scopes: usize,
    pub verified_pages: usize,
    pub cards: usize,
    pub pending_sales: usize,
    pub completed_sales: usize,
    pub no_sales: usize,
}

pub struct CatalogIndex {
    database: PathBuf,
}

impl CatalogIndex {
    pub fn new(database: PathBuf) -> Self { Self { database } }

    pub(crate) fn connection(&self) -> Result<Connection, InventoryError> {
        let db = Connection::open_with_flags(&self.database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
        Ok(db)
    }

    pub fn initialize(&self) -> Result<(), InventoryError> {
        let mut db = self.connection()?;
        // Sync and Card Index can initialize concurrently when Hockey Cards opens.
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS comc_index_scopes (
                scope_key TEXT PRIMARY KEY, sport TEXT NOT NULL, season TEXT NOT NULL,
                family TEXT NOT NULL, query TEXT NOT NULL, filter TEXT NOT NULL,
                next_url TEXT NOT NULL, last_page INTEGER NOT NULL DEFAULT 0,
                total_pages INTEGER, complete INTEGER NOT NULL DEFAULT 0,
                sort_phase TEXT NOT NULL DEFAULT 'card',
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE IF NOT EXISTS comc_index_cards (
                catalog_id TEXT PRIMARY KEY, source_url TEXT NOT NULL, title TEXT NOT NULL,
                sport TEXT NOT NULL, season TEXT NOT NULL, set_name TEXT NOT NULL,
                card_number TEXT NOT NULL, subject TEXT NOT NULL,
                sales_status TEXT NOT NULL DEFAULT 'pending'
                    CHECK(sales_status IN ('pending','complete','no_sales')),
                sales_checked_at TEXT,
                first_seen TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                last_seen TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE IF NOT EXISTS comc_index_scope_cards (
                scope_key TEXT NOT NULL REFERENCES comc_index_scopes(scope_key),
                catalog_id TEXT NOT NULL REFERENCES comc_index_cards(catalog_id),
                PRIMARY KEY(scope_key,catalog_id)
            );
            CREATE INDEX IF NOT EXISTS comc_index_sales_queue
                ON comc_index_cards(sales_status,catalog_id);"
        )?;
        let has_phase: i64 = tx.query_row(
            "SELECT count(*) FROM pragma_table_info('comc_index_scopes') WHERE name='sort_phase'",
            [], |r| r.get(0))?;
        if has_phase == 0 {
            tx.execute_batch("ALTER TABLE comc_index_scopes ADD COLUMN sort_phase TEXT NOT NULL DEFAULT 'card'")?;
        }
        for scope in CatalogScope::all() {
            tx.execute(
                "INSERT OR IGNORE INTO comc_index_scopes
                 (scope_key,sport,season,family,query,filter,next_url)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![scope.key, scope.sport, scope.season, scope.family,
                    scope.query, scope.filter, scope.start_url()],
            )?;
            tx.execute("UPDATE comc_index_scopes SET next_url=?2,last_page=0,total_pages=NULL
                WHERE scope_key=?1 AND complete=0 AND sort_phase='card'
                AND total_pages>100 AND last_page>0",
                params![scope.key, scope.start_url()])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn next_scope(&self) -> Result<Option<(CatalogScope, String, u32)>, InventoryError> {
        let db = self.connection()?;
        db.query_row(
            "SELECT scope_key,sport,season,family,query,filter,next_url,
                CASE sort_phase WHEN 'oldest' THEN last_page-99 ELSE last_page+1 END
             FROM comc_index_scopes WHERE complete=0 AND sport='Hockey'
             ORDER BY CASE WHEN family='young-guns' THEN 0 ELSE 1 END,
                 season, sport, family LIMIT 1",
            [],
            |r| Ok((CatalogScope { key:r.get(0)?, sport:r.get(1)?, season:r.get(2)?,
                family:r.get(3)?, query:r.get(4)?, filter:r.get(5)? }, r.get(6)?, r.get(7)?)),
        ).optional().map_err(Into::into)
    }

    pub fn save_page(&self, scope: &CatalogScope, expected_url: &str,
        expected_page: u32, page: CatalogPage) -> Result<usize, InventoryError> {
        let invalid = InventoryError::Invalid("COMC did not return the verified catalogue page.");
        let actual = Url::parse(&page.url).map_err(|_| invalid)?;
        let expected = Url::parse(expected_url).map_err(|_| invalid)?;
        let sort_segment = match page.sort.as_str() {
            "c" => "sc", "n" => "sn", "o" => "so", _ => return Err(invalid),
        };
        if actual.scheme() != "https" || actual.host_str() != Some("www.comc.com")
            || actual.port_or_known_default() != Some(443) || !actual.username().is_empty()
            || actual.password().is_some()
            || actual.query().is_some() || actual.fragment().is_some()
            || !actual.path().starts_with(&format!("/Cards/{}/{},", scope.sport,scope.season))
            || actual.path().split(',').nth(1) != Some(sort_segment)
            || expected.scheme() != "https" || expected.host_str() != Some("www.comc.com")
            || expected.port_or_known_default() != Some(443) || !expected.username().is_empty()
            || expected.password().is_some() || expected.query().is_some()
            || expected.fragment().is_some()
            || page.page != expected_page || page.total_pages < page.page
            || page.total_pages > 200 || !page.all_items || page.page_size != 100
            || (page.total_pages > 1 && page.cards.is_empty())
            || page.filter != scope.filter
            || !page.query.eq_ignore_ascii_case(&scope.query)
            || page.cards.len() > page.page_size as usize {
            return Err(invalid);
        }
        if page.page < page.total_pages {
            let next = Url::parse(page.next_url.as_deref().ok_or(invalid)?).map_err(|_| invalid)?;
            if next.host_str() != Some("www.comc.com") || next.scheme() != "https"
                || next.port_or_known_default() != Some(443) || !next.username().is_empty()
                || next.password().is_some() || next.query().is_some() || next.fragment().is_some()
                || !next.path().starts_with(&format!("/Cards/{}/{},", scope.sport,scope.season))
                || next.path().split(',').nth(1) != Some(sort_segment)
                || !next.path().ends_with(&format!(",p{}",page.page+1)) {
                return Err(invalid);
            }
        }
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let (last_page, total, phase): (u32,Option<u32>,String) = tx.query_row(
            "SELECT last_page,total_pages,sort_phase FROM comc_index_scopes WHERE scope_key=?1",
            [&scope.key], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        )?;
        let expected_sort = match phase.as_str() {
            "card" if page.total_pages <= 100 => "c",
            "card" | "newest" => "n",
            "oldest" => "o",
            _ => return Err(invalid),
        };
        let expected_last = if phase == "oldest" { page.page + 100 } else { page.page };
        if last_page + 1 != expected_last || page.page > 100
            || page.sort != expected_sort
            || total.is_some_and(|n| n != page.total_pages) {
            return Err(invalid);
        }
        let mut added = 0;
        for card in page.cards {
            if !scope.accepts(&card) { continue; }
            let url = Url::parse(&card.source_url).map_err(|_| invalid)?;
            let parts = url.path_segments().ok_or(invalid)?.collect::<Vec<_>>();
            let id = parts[6];
            if card.title.is_empty() || card.title.len() > 512 { return Err(invalid); }
            added += tx.execute(
                "INSERT OR IGNORE INTO comc_index_cards
                 (catalog_id,source_url,title,sport,season,set_name,card_number,subject)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![id,card.source_url,card.title,parts[1],parts[2],parts[3],parts[4],parts[5]],
            )?;
            tx.execute("UPDATE comc_index_cards SET last_seen=CURRENT_TIMESTAMP WHERE catalog_id=?1",[id])?;
            tx.execute("INSERT OR IGNORE INTO comc_index_scope_cards(scope_key,catalog_id) VALUES(?1,?2)",
                params![scope.key,id])?;
        }
        let (next_url, next_phase, complete) = if page.total_pages > 100 && page.page == 100
            && phase != "oldest" {
            let oldest = page.url.replace(",sn,", ",so,");
            if oldest == page.url || !oldest.ends_with(",p100") { return Err(invalid); }
            (oldest.trim_end_matches(",p100").to_string(), "oldest", false)
        } else {
            (page.next_url.unwrap_or_default(),
                if phase == "card" && page.total_pages > 100 { "newest" }
                else { phase.as_str() },
                page.page == page.total_pages.min(100))
        };
        tx.execute(
            "UPDATE comc_index_scopes SET next_url=?2,last_page=?3,total_pages=?4,
             complete=?5,sort_phase=?6,updated_at=CURRENT_TIMESTAMP WHERE scope_key=?1",
            params![scope.key,next_url,expected_last,page.total_pages,complete,next_phase],
        )?;
        tx.commit()?;
        Ok(added)
    }

    pub fn next_sale(&self, skipped: &HashSet<String>) -> Result<Option<(String,String)>, InventoryError> {
        let db = self.connection()?;
        let mut statement = db.prepare("SELECT catalog_id,source_url FROM comc_index_cards
            WHERE sport='Hockey' AND sales_status='pending' ORDER BY catalog_id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if !skipped.contains(&id) {
                return Ok(Some((id, row.get(1)?)));
            }
        }
        Ok(None)
    }

    pub fn mark_sale(&self, catalog_id: &str, rows: usize) -> Result<(), InventoryError> {
        let db = self.connection()?;
        let status = if rows == 0 { "no_sales" } else { "complete" };
        db.execute("UPDATE comc_index_cards SET sales_status=?2,sales_checked_at=CURRENT_TIMESTAMP
            WHERE catalog_id=?1",params![catalog_id,status])?;
        Ok(())
    }

    pub fn progress(&self) -> Result<CatalogProgress, InventoryError> {
        let db = self.connection()?;
        Ok(CatalogProgress {
            scopes: db.query_row("SELECT count(*) FROM comc_index_scopes WHERE sport='Hockey'",[],|r|r.get(0))?,
            completed_scopes: db.query_row("SELECT count(*) FROM comc_index_scopes WHERE sport='Hockey' AND complete=1",[],|r|r.get(0))?,
            verified_pages: db.query_row("SELECT coalesce(sum(last_page),0) FROM comc_index_scopes WHERE sport='Hockey'",[],|r|r.get(0))?,
            cards: db.query_row("SELECT count(*) FROM comc_index_cards WHERE sport='Hockey'",[],|r|r.get(0))?,
            pending_sales: db.query_row("SELECT count(*) FROM comc_index_cards WHERE sport='Hockey' AND sales_status='pending'",[],|r|r.get(0))?,
            completed_sales: db.query_row("SELECT count(*) FROM comc_index_cards WHERE sport='Hockey' AND sales_status='complete'",[],|r|r.get(0))?,
            no_sales: db.query_row("SELECT count(*) FROM comc_index_cards WHERE sport='Hockey' AND sales_status='no_sales'",[],|r|r.get(0))?,
        })
    }
}
