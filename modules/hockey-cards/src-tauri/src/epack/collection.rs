use super::http::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

pub const FILTERS: &str = "o_u,tran";
pub fn valid_account(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn account_key(username: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("epack:{}", username.trim().to_lowercase()).as_bytes())
    )
}
pub fn http_status(status: u16) -> Result<()> {
    match status {
        200 => Ok(()),
        401 | 403 => Err(Error::new(
            "session_expired",
            "e-Pack session expired or access was denied. Sign in again.",
        )),
        429 => Err(Error::new(
            "rate_limited",
            "e-Pack rate limit reached. Wait before retrying collection sync.",
        )),
        500..=599 => Err(Error::new(
            "provider_unavailable",
            "e-Pack collection service is unavailable. Retry later.",
        )),
        _ => Err(Error::new(
            "collection_http",
            "Unexpected collection response. Sign in again or retry later.",
        )),
    }
}
fn schema() -> Error {
    Error::schema(
        "Collection response changed or pagination is incomplete. Previous collection was kept.",
    )
}
fn db_error(_: rusqlite::Error) -> Error {
    Error::new(
        "collection_database",
        "Could not update the local e-Pack collection.",
    )
}
pub fn lock(db: &Mutex<Connection>) -> Result<std::sync::MutexGuard<'_, Connection>> {
    db.lock()
        .map_err(|_| Error::new("collection_database", "Collection database is unavailable."))
}
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn field(value: &Value, key: &str) -> Result<Option<String>> {
    match &value[key] {
        Value::Null => Ok(None),
        Value::String(s) if s.len() <= 4096 => Ok(Some(s.clone())),
        _ => Err(schema()),
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Card {
    pub template_id: String,
    pub card_template_id: Option<String>,
    pub product_id: Option<String>,
    pub display_name: Option<String>,
    pub display_details: Option<String>,
    pub player_name: Option<String>,
    pub insert_name: Option<String>,
    pub card_number: Option<String>,
    pub team: Option<String>,
    pub team_city: Option<String>,
    pub owned: u64,
    pub front_image_url: Option<String>,
    pub back_image_url: Option<String>,
    pub image_warning: bool,
    pub raw: Value,
}
fn image_field(card: &Value, side: &str) -> Result<Option<String>> {
    let primary = field(card, &format!("{side}Image"))?.filter(|s| !s.is_empty());
    if primary.is_some() {
        return Ok(primary);
    }
    let nested = field(&card["Image"], side)?.filter(|s| !s.is_empty());
    if nested.is_some() {
        return Ok(nested);
    }
    Ok(field(&card["CardTemplate"]["Image"], side)?.filter(|s| !s.is_empty()))
}
pub fn normalize(raw: &Value) -> Result<Card> {
    let template_id = field(raw, "TemplateId")?
        .filter(|s| valid_id(s))
        .ok_or_else(schema)?;
    let template = &raw["CardTemplate"];
    if !template.is_object() {
        return Err(schema());
    }
    let owned = template["Owned"]
        .as_u64()
        .filter(|n| *n <= 1_000_000)
        .ok_or_else(schema)?;
    let mut image_warning = false;
    let mut image = |side| -> Result<Option<String>> {
        let url = image_field(raw, side)?;
        Ok(
            url.and_then(|url| match super::images::canonical_url(&url) {
                Ok(url) => Some(url),
                Err(_) => {
                    image_warning = true;
                    None
                }
            }),
        )
    };
    let front_image_url = image("Front")?;
    let back_image_url = image("Back")?;
    // Retain observed card evidence only, never Owner/account profiles, buttons,
    // response headers or arbitrary future token-bearing fields.
    let mut evidence = serde_json::Map::new();
    for key in [
        "TemplateId",
        "DisplayName",
        "DisplayDetails",
        "Action",
        "CanViewCard",
        "IsPhysical",
        "IsPendingPhysicalLocked",
        "IsPendingScan",
    ] {
        if let Some(value) = raw.get(key).filter(|v| !v.is_object() && !v.is_array()) {
            evidence.insert(key.into(), value.clone());
        }
    }
    let mut card_evidence = serde_json::Map::new();
    for key in [
        "CardTemplateID",
        "ProductID",
        "InsertName",
        "PlayerName",
        "CardNumber",
        "Team",
        "TeamCity",
        "Owned",
        "IsTransferable",
        "IsPhysical",
        "IsPendingScan",
        "IsPendingPhysicalLocked",
        "InTrade",
        "CardInInventory",
        "ItemType",
        "FormNumber",
        "NumInSeries",
        "Size",
    ] {
        if let Some(value) = template
            .get(key)
            .filter(|v| !v.is_object() && !v.is_array())
        {
            card_evidence.insert(key.into(), value.clone());
        }
    }
    evidence.insert("CardTemplate".into(), Value::Object(card_evidence));
    evidence.insert("FrontImage".into(), json!(front_image_url));
    evidence.insert("BackImage".into(), json!(back_image_url));
    Ok(Card {
        template_id,
        card_template_id: field(template, "CardTemplateID")?,
        product_id: field(template, "ProductID")?,
        display_name: field(raw, "DisplayName")?,
        display_details: field(raw, "DisplayDetails")?,
        player_name: field(template, "PlayerName")?,
        insert_name: field(template, "InsertName")?,
        card_number: field(template, "CardNumber")?,
        team: field(template, "Team")?,
        team_city: field(template, "TeamCity")?,
        owned,
        front_image_url,
        back_image_url,
        image_warning,
        raw: Value::Object(evidence),
    })
}
pub trait Client {
    fn page(&mut self, page: u32) -> Result<Value>;
}
impl Client for super::auth::Session {
    fn page(&mut self, page: u32) -> Result<Value> {
        self.collection_page(page)
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Progress {
    pub pages_fetched: u32,
    pub cards_returned: usize,
    pub templates: usize,
    pub inserted: usize,
    pub updated: usize,
    pub removed_or_missing: usize,
    pub image_urls_discovered: usize,
    pub image_warnings: usize,
    pub status: String,
}
fn count(value: &Value, key: &str) -> Result<Option<u32>> {
    if value[key].is_null() {
        return Ok(None);
    }
    value[key]
        .as_u64()
        .and_then(|v| v.try_into().ok())
        .map(Some)
        .ok_or_else(schema)
}
fn collect(
    client: &mut impl Client,
    account: &str,
    cancel: &AtomicBool,
    progress: &mut Progress,
    emit: &mut impl FnMut(&Progress),
) -> Result<Vec<Card>> {
    let mut cards = BTreeMap::<String, Card>::new();
    let mut expected_pages = None;
    let mut expected_total = None;
    let mut signatures = HashSet::new();
    let mut bytes = 0;
    for page in 1..=2000 {
        if cancel.load(Ordering::SeqCst) {
            return Err(Error::new(
                "cancelled",
                "Collection sync cancelled. Previous collection was kept.",
            ));
        }
        let response = client.page(page)?;
        let owner = response["Owner"]["UserName"].as_str().ok_or_else(schema)?;
        if account_key(owner) != account {
            return Err(Error::new(
                "account_mismatch",
                "Collection account does not match the signed-in session.",
            ));
        }
        if let Some(filters) = response["Filters"].as_str() {
            if filters.replace("%2C", ",").replace("%2c", ",") != FILTERS {
                return Err(schema());
            }
        }
        let rows = response["DisplayCards"].as_array().ok_or_else(schema)?;
        let reported_page = count(&response, "Page")?;
        let pages = count(&response, "Pages")?;
        let total = count(&response, "TotalItems")?;
        if reported_page.is_some_and(|p| p != page)
            || pages.is_some_and(|p| p > 2000)
            || total.is_some_and(|n| n > 60_000)
            || rows.len() > 500
        {
            return Err(schema());
        }
        if page == 1 {
            expected_pages = pages;
            expected_total = total;
        } else if pages != expected_pages || total != expected_total {
            return Err(schema());
        }
        if count(&response, "ResultCount")?.is_some_and(|n| n as usize != rows.len()) {
            return Err(schema());
        }
        let mut ids = Vec::new();
        let previous_count = cards.len();
        for row in rows {
            bytes += serde_json::to_vec(row).map_err(|_| schema())?.len();
            if bytes > 64 * 1024 * 1024 {
                return Err(schema());
            }
            let card = normalize(row)?;
            ids.push(card.template_id.clone());
            if let Some(previous) = cards.get(&card.template_id) {
                if previous != &card {
                    return Err(schema());
                }
            } else {
                cards.insert(card.template_id.clone(), card);
            }
        }
        ids.sort();
        if !rows.is_empty() && (!signatures.insert(ids) || cards.len() == previous_count) {
            return Err(schema());
        }
        progress.pages_fetched = page;
        progress.cards_returned += rows.len();
        progress.templates = cards.len();
        emit(progress);
        let last = if let Some(pages) = expected_pages {
            if pages == 0 {
                if page != 1 || !rows.is_empty() {
                    return Err(schema());
                }
                true
            } else {
                if page > pages || (rows.is_empty() && page < pages) {
                    return Err(schema());
                }
                page == pages
            }
        } else if let Some(total) = expected_total {
            if cards.len() > total as usize || (rows.is_empty() && cards.len() != total as usize) {
                return Err(schema());
            }
            cards.len() == total as usize
        } else {
            rows.len() < 30
        };
        if last {
            if expected_total.is_some_and(|n| n as usize != cards.len()) {
                return Err(schema());
            }
            if cancel.load(Ordering::SeqCst) {
                return Err(Error::new(
                    "cancelled",
                    "Collection sync cancelled. Previous collection was kept.",
                ));
            }
            return Ok(cards.into_values().collect());
        }
        // Bounded sequential requests, with cancellation checked after pacing.
        std::thread::sleep(Duration::from_millis(350));
    }
    Err(schema())
}
pub fn sync(
    db: &Mutex<Connection>,
    client: &mut impl Client,
    account: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(&Progress),
) -> Result<Progress> {
    let run = {
        let db = lock(db)?;
        db.execute(
            "INSERT INTO collection_runs(account_key,status) VALUES(?1,'running')",
            [account],
        )
        .map_err(db_error)?;
        db.last_insert_rowid()
    };
    let mut progress = Progress {
        status: "fetching".into(),
        ..Default::default()
    };
    emit(&progress);
    let result = collect(client,account,cancel,&mut progress,&mut emit).and_then(|cards| {
        let mut db = lock(db)?;
        let tx = db.transaction().map_err(db_error)?;
        for card in &cards {
            let json = serde_json::to_string(card).map_err(|_| schema())?;
            let old: Option<String> = tx.query_row("SELECT record_json FROM collection_cards WHERE account_key=?1 AND template_id=?2",params![account,card.template_id],|r|r.get(0)).optional().map_err(db_error)?;
            if old.as_ref() != Some(&json) {
                if old.is_some() { progress.updated += 1; } else { progress.inserted += 1; }
                tx.execute("INSERT INTO collection_card_history(account_key,template_id,run_id,record_json) VALUES(?1,?2,?3,?4)",params![account,card.template_id,run,json]).map_err(db_error)?;
            }
            tx.execute("INSERT INTO collection_cards(account_key,template_id,record_json,last_run_id) VALUES(?1,?2,?3,?4) ON CONFLICT(account_key,template_id) DO UPDATE SET record_json=excluded.record_json,last_seen_at=CURRENT_TIMESTAMP,last_run_id=excluded.last_run_id,missing_since=NULL",params![account,card.template_id,json,run]).map_err(db_error)?;
            progress.image_urls_discovered += usize::from(card.front_image_url.is_some()) + usize::from(card.back_image_url.is_some());
            progress.image_warnings += usize::from(card.image_warning);
        }
        progress.removed_or_missing = tx.execute("UPDATE collection_cards SET missing_since=COALESCE(missing_since,CURRENT_TIMESTAMP) WHERE account_key=?1 AND last_run_id<>?2",params![account,run]).map_err(db_error)?;
        progress.status = "complete".into();
        tx.execute("UPDATE collection_runs SET status='complete',completed_at=CURRENT_TIMESTAMP,result_json=?2 WHERE id=?1",params![run,serde_json::to_string(&progress).map_err(|_|schema())?]).map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(())
    });
    if let Err(error) = result {
        progress.inserted = 0;
        progress.updated = 0;
        progress.removed_or_missing = 0;
        progress.status = if error.code == "cancelled" {
            "cancelled"
        } else {
            "failed"
        }
        .into();
        lock(db)?.execute("UPDATE collection_runs SET status=?2,completed_at=CURRENT_TIMESTAMP,result_json=?3 WHERE id=?1",params![run,progress.status,json!({"progress":progress,"error_code":error.code,"message":error.message}).to_string()]).map_err(db_error)?;
        emit(&progress);
        return Err(error);
    }
    emit(&progress);
    Ok(progress)
}
pub fn snapshot(db: &Connection, account: Option<&str>, query: &str, offset: u32) -> Result<Value> {
    if query.len() > 256 || offset > 60_000 || account.is_some_and(|key| !valid_account(key)) {
        return Err(schema());
    }
    let account = match account {
        Some(key) => Some(key.to_owned()),
        None => db.query_row("SELECT account_key FROM collection_runs WHERE status='complete' ORDER BY id DESC LIMIT 1",[],|r|r.get::<_,String>(0)).optional().map_err(db_error)?,
    };
    let Some(account) = account else {
        return Ok(json!({"account_key":null,"cards":[],"total":0,"missing":0,"last_sync":null}));
    };
    let search = format!(
        "%{}%",
        query
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    );
    let predicate = "account_key=?1 AND (json_extract(record_json,'$.display_name') LIKE ?2 ESCAPE '!' OR json_extract(record_json,'$.display_details') LIKE ?2 ESCAPE '!' OR json_extract(record_json,'$.player_name') LIKE ?2 ESCAPE '!' OR ?2='%%')";
    let total: u64 = db
        .query_row(
            &format!("SELECT count(*) FROM collection_cards WHERE {predicate}"),
            params![account, search],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    let missing: u64 = db.query_row("SELECT count(*) FROM collection_cards WHERE account_key=?1 AND missing_since IS NOT NULL",[&account],|r|r.get(0)).map_err(db_error)?;
    let mut stmt = db.prepare(&format!("SELECT record_json,first_seen_at,last_seen_at,missing_since FROM collection_cards WHERE {predicate} ORDER BY missing_since IS NOT NULL, json_extract(record_json,'$.display_name'),template_id LIMIT 12 OFFSET ?3")).map_err(db_error)?;
    let cards = stmt
        .query_map(params![account, search, offset], |r| {
            let raw: String = r.get(0)?;
            let mut card: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            card["first_seen_at"] = json!(r.get::<_, String>(1)?);
            card["last_seen_at"] = json!(r.get::<_, String>(2)?);
            card["missing_since"] = json!(r.get::<_, Option<String>>(3)?);
            if let Some(object) = card.as_object_mut() {
                object.remove("raw");
            }
            Ok(card)
        })
        .map_err(db_error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let last: Option<String> = db.query_row("SELECT completed_at FROM collection_runs WHERE account_key=?1 AND status='complete' ORDER BY id DESC LIMIT 1",[&account],|r|r.get(0)).optional().map_err(db_error)?;
    Ok(
        json!({"account_key":account,"cards":cards,"total":total,"missing":missing,"last_sync":last}),
    )
}
pub fn image_url(
    db: &Connection,
    account: &str,
    template: &str,
    side: &str,
) -> Result<Option<String>> {
    if !valid_id(template) || !matches!(side, "front" | "back") || !valid_account(account) {
        return Err(schema());
    }
    let json: String = db
        .query_row(
            "SELECT record_json FROM collection_cards WHERE account_key=?1 AND template_id=?2",
            params![account, template],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    let card: Card = serde_json::from_str(&json).map_err(|_| schema())?;
    Ok(if side == "front" {
        card.front_image_url
    } else {
        card.back_image_url
    })
}

#[cfg(test)]
#[path = "collection_tests.rs"]
mod tests;
