use std::{collections::HashSet, fs::OpenOptions};

use rusqlite::{params, TransactionBehavior};
use sha2::{Digest, Sha256};

use super::{sales::CardReference, *};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct InventoryCapture {
    pages: Vec<CapturedPage>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CapturedPage {
    page: u32,
    has_more: bool,
    rows: Vec<CapturedItem>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CapturedItem {
    item_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    catalogue_url: Option<String>,
    title: String,
    status: Status,
    asking: String,
    list: String,
}

pub struct OwnedCardReference {
    pub(crate) item_id: String,
    pub(crate) card: Option<CardReference>,
}

#[derive(Serialize)]
pub struct InventoryImport {
    pub pages: usize,
    pub items: usize,
    pub partial: bool,
}

const INVALID_CAPTURE: InventoryError = InventoryError::Invalid(
    "The inventory capture has unsupported or conflicting card or page data.",
);

impl InventoryCapture {
    pub fn owned_cards(&self) -> Result<Vec<OwnedCardReference>, InventoryError> {
        Ok(self
            .items()?
            .into_iter()
            .map(|item| OwnedCardReference {
                item_id: item.item_id.clone(),
                card: item
                    .catalogue_url
                    .as_deref()
                    .and_then(|url| CardReference::from_market_url(url).ok()),
            })
            .collect())
    }

    fn items(&self) -> Result<Vec<&CapturedItem>, InventoryError> {
        if self.pages.is_empty() || self.pages.len() > 600 {
            return Err(INVALID_CAPTURE);
        }
        let mut previous_page = 0;
        let mut ids = HashSet::new();
        let mut items = Vec::new();
        for (index, page) in self.pages.iter().enumerate() {
            if page.page <= previous_page
                || page.page > MAX_ITEMS
                || page.rows.len() > 500
                || (!page.has_more && index + 1 != self.pages.len())
            {
                return Err(INVALID_CAPTURE);
            }
            previous_page = page.page;
            for item in &page.rows {
                if item.item_id.is_empty()
                    || item.item_id.len() > 20
                    || !item.item_id.bytes().all(|byte| byte.is_ascii_digit())
                    || !ids.insert(item.item_id.as_str())
                    || item.title.trim().is_empty()
                    || item.title.len() > 1024
                    || item.title.chars().any(char::is_control)
                    || item.catalogue_url.as_ref().is_some_and(|url| url.len() > 2048)
                    || item.asking.len() > 40
                    || item.list.len() > 40
                {
                    return Err(INVALID_CAPTURE);
                }
                items.push(item);
            }
        }
        if items.len() > MAX_ITEMS as usize {
            return Err(INVALID_CAPTURE);
        }
        Ok(items)
    }
}

impl CapturedItem {
    fn prices(&self) -> Result<(Option<i64>, Option<i64>), InventoryError> {
        let parse = |value: &str| {
            let value = value.trim();
            let price = value.strip_prefix('$').unwrap_or(value).replace(',', "");
            cents(&price)
        };
        let asking = parse(&self.asking)?;
        let list = parse(&self.list)?;
        if matches!(self.status, Status::ForSale) && asking.is_none_or(|price| price <= 0) {
            return Err(INVALID_CAPTURE);
        }
        Ok((
            asking.filter(|price| *price > 0),
            list.filter(|price| *price > 0),
        ))
    }
}

impl Inventory {
    pub fn save_browser_capture(
        &self,
        capture: InventoryCapture,
    ) -> Result<InventoryImport, InventoryError> {
        self.save_capture(capture, false)
    }

    pub fn save_complete_capture(
        &self,
        capture: InventoryCapture,
    ) -> Result<InventoryImport, InventoryError> {
        self.save_capture(capture, true)
    }

    fn save_capture(
        &self,
        capture: InventoryCapture,
        require_complete: bool,
    ) -> Result<InventoryImport, InventoryError> {
        if !self.accepts_captures {
            return Err(InventoryError::Invalid(
                "The configured inventory database is read-only.",
            ));
        }
        let items = capture.items()?;
        let prices = items
            .iter()
            .map(|item| item.prices())
            .collect::<Result<Vec<_>, _>>()?;
        let partial = capture.pages.last().is_some_and(|page| page.has_more)
            || capture
                .pages
                .iter()
                .enumerate()
                .any(|(i, page)| page.page as usize != i + 1);
        if require_complete && partial {
            return Err(InventoryError::Invalid(
                "COMC did not return a complete inventory. The previous snapshot is still available.",
            ));
        }
        let report = InventoryImport {
            pages: capture.pages.len(),
            items: items.len(),
            partial,
        };
        let data = serde_json::to_vec(&capture).map_err(|_| InventoryError::Unavailable)?;
        let digest = Sha256::digest(data);
        let mut prefix = [0; 16];
        prefix.copy_from_slice(&digest[..16]);
        let id = u128::from_be_bytes(prefix).to_string();

        let mut file = OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            file.mode(0o600);
        }
        match file.open(&self.path) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let metadata = std::fs::symlink_metadata(&self.path)
                    .map_err(|_| InventoryError::Unavailable)?;
                if !metadata.is_file() {
                    return Err(InventoryError::Unavailable);
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if metadata.permissions().mode() & 0o077 != 0 {
                        return Err(InventoryError::Unavailable);
                    }
                }
            }
            Err(_) => return Err(InventoryError::Unavailable),
        }

        let mut db = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let application: i32 = tx.pragma_query_value(None, "application_id", |row| row.get(0))?;
        const BROWSER_INVENTORY: i32 = 0x4f464843;
        if application == 0 {
            let tables: u32 =
                tx.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
            if tables != 0 {
                return Err(InventoryError::Invalid(
                    "Browser snapshots need a separate inventory database.",
                ));
            }
            tx.execute_batch(include_str!("../../../src-tauri/migrations/010.sql"))?;
            tx.pragma_update(None, "application_id", BROWSER_INVENTORY)?;
        } else if application != BROWSER_INVENTORY {
            return Err(InventoryError::Unavailable);
        }
        let now: String =
            tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
                row.get(0)
            })?;
        let state = if partial { "partial" } else { "complete" };
        let expected = (!partial).then_some(items.len());
        let inserted = tx.execute(
            "INSERT INTO comc_collection_scans
             (id, state, finished_at, parser_version, coverage, currency, currency_evidence, expected_count, pages, items)
             VALUES (?1, ?2, ?3, 1, 'browserCapture', 'USD', 'COMC inventory USD', ?4, ?5, ?6)
             ON CONFLICT(id) DO NOTHING",
            params![id, state, now, expected, report.pages, report.items],
        )?;
        if inserted != 0 {
            let mut insert = tx.prepare(
                "INSERT INTO comc_collection_items (scan_id, item_id, data, observed_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (item, (asking_cents, list_cents)) in items.into_iter().zip(prices) {
                let row = Item {
                    item_id: item.item_id.clone(),
                    title: item.title.clone(),
                    status: item.status.label().into(),
                    asking_cents,
                    list_cents,
                    raw_asking: item.asking.clone(),
                    raw_list: item.list.clone(),
                    url: format!("https://www.comc.com/item/{}", item.item_id),
                    observed_at: now.clone(),
                };
                let data = serde_json::to_string(&row).map_err(|_| InventoryError::Unavailable)?;
                insert.execute(params![id, row.item_id, data, now])?;
            }
        }
        tx.commit()?;
        Ok(report)
    }
}
