//! Access to saved COMC inventory observations.
pub mod import;
pub mod catalog_index;
pub mod sync;
pub mod search;
pub mod activity;
pub mod market;
pub mod research;
pub mod sales;
pub mod watch;
pub mod watchlist;
pub mod watch_store;
pub mod remote_sync;
pub mod physical;
use rusqlite::{
    functions::FunctionFlags, params_from_iter, types::Value, Connection, OpenFlags,
    OptionalExtension,
};
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

const PAGE_SIZE: u32 = 50;
const MAX_ITEMS: u32 = 60_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub item_id: String,
    pub title: String,
    pub status: String,
    pub asking_cents: Option<i64>,
    pub list_cents: Option<i64>,
    pub raw_asking: String,
    pub raw_list: String,
    pub url: String,
    pub observed_at: String,
}

#[derive(Clone, Copy, Debug)]
pub enum InventoryError {
    Invalid(&'static str),
    Busy,
    Unavailable,
}

impl std::fmt::Display for InventoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Busy => f.write_str("Saved COMC data is temporarily busy."),
            Self::Unavailable => f.write_str("Saved COMC inventory could not be read."),
        }
    }
}

impl From<rusqlite::Error> for InventoryError {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::SqliteFailure(error, _)
                if matches!(
                    error.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) => Self::Busy,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    ForSale,
    NotForSale,
    Unpriced,
    ReadyToShip,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::ForSale => "For Sale",
            Self::NotForSale => "Not For Sale",
            Self::Unpriced => "Asking Price Not Set",
            Self::ReadyToShip => "Ready to Ship",
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Title,
    AskingLow,
    AskingHigh,
    ListLow,
    ListHigh,
    Status,
    ItemId,
}

impl Sort {
    fn order(&self) -> &'static str {
        match self {
            Self::Title => "comc_fold(title)",
            Self::AskingLow => "asking_cents IS NULL, asking_cents",
            Self::AskingHigh => "asking_cents IS NULL, asking_cents DESC",
            Self::ListLow => "list_cents IS NULL, list_cents",
            Self::ListHigh => "list_cents IS NULL, list_cents DESC",
            Self::Status => "status, comc_fold(title)",
            Self::ItemId => "length(item_id)",
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct InventoryQuery {
    text: String,
    year: String,
    status: Option<Status>,
    min_asking: String,
    max_asking: String,
    sort: Sort,
    offset: u32,
    snapshot_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryRow {
    item_id: String,
    title: String,
    status: String,
    asking_cents: Option<i64>,
    list_cents: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryPage {
    snapshot_id: Option<String>,
    observed_at: Option<String>,
    owned: u32,
    partial: bool,
    captured_pages: u32,
    matched: u32,
    offset: u32,
    page_size: u32,
    rows: Vec<InventoryRow>,
}

impl InventoryPage {
    pub fn has_complete_snapshot(&self) -> bool {
        self.snapshot_id.is_some() && !self.partial
    }

    fn empty() -> Self {
        Self {
            snapshot_id: None,
            observed_at: None,
            owned: 0,
            partial: false,
            captured_pages: 0,
            matched: 0,
            offset: 0,
            page_size: PAGE_SIZE,
            rows: Vec::new(),
        }
    }
}

/// Hosts supply the path at startup. Renderers cannot configure the path or write to it.
pub struct Inventory {
    path: PathBuf,
    accepts_captures: bool,
}

impl Inventory {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            accepts_captures: false,
        }
    }

    pub fn browser_capture_database(path: impl AsRef<Path>) -> Self {
        Self {
            accepts_captures: true,
            ..Self::new(path)
        }
    }

    pub fn query(&self, query: InventoryQuery) -> Result<InventoryPage, InventoryError> {
        let (conditions, values) = query.filters()?;
        match std::fs::metadata(&self.path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(InventoryPage::empty()),
            _ => return Err(InventoryError::Unavailable),
        }
        let mut db = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")?;
        db.create_scalar_function(
            "comc_fold",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |context| Ok(context.get::<String>(0)?.to_lowercase()),
        )?;

        let tx = db.transaction()?;
        let baseline: Option<(String, String, u32, bool, u32)> = tx
            .query_row(
                "SELECT id, finished_at, items, state = 'partial', pages FROM comc_collection_scans
             WHERE currency = 'USD' AND finished_at IS NOT NULL AND items BETWEEN 0 AND 60000
               AND ((state = 'complete' AND expected_count = items)
                    OR (state = 'partial' AND coverage = 'browserCapture'))
             ORDER BY state = 'complete' DESC, rowid DESC LIMIT 1",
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
            )
            .optional()?;
        let Some((id, observed_at, owned, partial, captured_pages)) = baseline else {
            return Ok(InventoryPage::empty());
        };
        let offset = if query.snapshot_id.as_deref() == Some(id.as_str()) {
            query.offset
        } else {
            0
        };

        let mut parameters = vec![Value::Text(id.clone())];
        parameters.extend(values);
        let selection = format!(
            "FROM (
                SELECT item_id, json_extract(data, '$.title') AS title,
                       json_extract(data, '$.status') AS status,
                       json_extract(data, '$.asking_cents') AS asking_cents,
                       json_extract(data, '$.list_cents') AS list_cents
                FROM comc_collection_items WHERE scan_id = ?
            ) WHERE {conditions}"
        );
        let matched = tx.query_row(
            &format!("SELECT count(*) {selection}"),
            params_from_iter(&parameters),
            |row| row.get(0),
        )?;
        parameters.extend([
            Value::Integer(PAGE_SIZE.into()),
            Value::Integer(offset.into()),
        ]);
        let sql = format!(
            "SELECT item_id, title, status, asking_cents, list_cents {selection}
             ORDER BY {}, item_id LIMIT ? OFFSET ?",
            query.sort.order()
        );
        let mut statement = tx.prepare(&sql)?;
        let rows = statement
            .query_map(params_from_iter(&parameters), |row| {
                Ok(InventoryRow {
                    item_id: row.get(0)?,
                    title: row.get(1)?,
                    status: row.get(2)?,
                    asking_cents: row.get(3)?,
                    list_cents: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(InventoryPage {
            snapshot_id: Some(id),
            observed_at: Some(observed_at),
            owned,
            partial,
            captured_pages,
            matched,
            offset,
            page_size: PAGE_SIZE,
            rows,
        })
    }
}

impl InventoryQuery {
    fn filters(&self) -> Result<(String, Vec<Value>), InventoryError> {
        if self.text.len() > 160
            || self.text.chars().any(char::is_control)
            || self.offset > MAX_ITEMS
            || self.snapshot_id.as_ref().is_some_and(|id| {
                id.is_empty() || id.len() > 64 || !id.bytes().all(|byte| byte.is_ascii_digit())
            })
        {
            return Err(InventoryError::Invalid(
                "Search or page selection is invalid.",
            ));
        }
        let terms: Vec<_> = self.text.split_whitespace().collect();
        if terms.len() > 12 {
            return Err(InventoryError::Invalid("Use up to 12 search terms."));
        }
        let mut conditions = vec!["1"];
        let mut values = Vec::new();
        for term in terms {
            conditions.push("instr(comc_fold(title) || ' ' || item_id, ?) > 0");
            values.push(Value::Text(term.to_lowercase()));
        }
        let year = self.year.trim();
        if !year.is_empty() {
            if year.len() != 4 || !year.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(InventoryError::Invalid("Enter a four-digit year."));
            }
            conditions.push("(' ' || title || ' ') GLOB ?");
            values.push(Value::Text(format!("*[^0-9]{year}[^0-9]*")));
        }
        if let Some(status) = self.status {
            conditions.push("status = ?");
            values.push(Value::Text(status.label().into()));
        }
        let min = cents(&self.min_asking)?;
        let max = cents(&self.max_asking)?;
        if let (Some(min), Some(max)) = (min, max) {
            if min > max {
                return Err(InventoryError::Invalid(
                    "Minimum asking price exceeds maximum.",
                ));
            }
        }
        if let Some(min) = min {
            conditions.push("asking_cents >= ?");
            values.push(Value::Integer(min));
        }
        if let Some(max) = max {
            conditions.push("asking_cents <= ?");
            values.push(Value::Integer(max));
        }
        Ok((conditions.join(" AND "), values))
    }
}

fn cents(value: &str) -> Result<Option<i64>, InventoryError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let invalid = InventoryError::Invalid("Enter a USD amount with up to two decimal places.");
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || whole.len() > 8
        || fraction.len() > 2
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
        || (value.contains('.') && fraction.is_empty())
    {
        return Err(invalid);
    }
    let whole = whole
        .parse::<i64>()
        .map_err(|_| InventoryError::Unavailable)?;
    let fraction = match fraction.len() {
        0 => 0,
        1 => {
            fraction
                .parse::<i64>()
                .map_err(|_| InventoryError::Unavailable)?
                * 10
        }
        _ => fraction
            .parse::<i64>()
            .map_err(|_| InventoryError::Unavailable)?,
    };
    Ok(Some(whole * 100 + fraction))
}
