#[path = "market_saved.rs"]
mod saved;
use crate::epack::collection::{self, Card};
use reqwest::{blocking::Client, redirect::Policy, Url};
use rusqlite::{params, Connection};
pub use saved::import_saved;
use serde_json::{json, Value};
use std::{
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use zeroize::Zeroizing;
type Result<T> = std::result::Result<T, String>;
const MAX_BODY: u64 = 2 * 1024 * 1024;
pub fn phrase(card: &Card) -> String {
    let mut parts = Vec::new();
    for part in [
        card.display_details.as_deref(),
        card.display_name.as_deref().or(card.player_name.as_deref()),
        card.insert_name.as_deref(),
        card.card_number.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let clean = part.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        if !clean.is_empty()
            && !format!(" {} ", words(&parts.join(" "))).contains(&format!(" {} ", words(&clean)))
        {
            parts.push(clean);
        }
    }
    parts
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}
pub fn cards(db: &Connection, account: &str, query: &str) -> Result<Vec<Card>> {
    if (account != crate::resale::ACCOUNT && !collection::valid_account(account))
        || query.len() > 256
    {
        return Err("Invalid collection selection.".into());
    }
    if account == crate::resale::ACCOUNT {
        let mut stmt = db.prepare("SELECT t.record_json FROM resale_holdings h JOIN research_targets t ON t.account_key='holdings' AND t.template_id=CAST(h.id AS TEXT)||'-'||h.revision WHERE json_extract(h.data,'$.quantity')>0 ORDER BY h.id").map_err(|_| "Cannot read holdings")?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| "Cannot read holdings")?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| "Cannot read holdings")?;
        return rows
            .into_iter()
            .map(|raw| {
                serde_json::from_str::<Card>(&raw)
                    .map_err(|_| "Invalid holding research identity".into())
            })
            .filter(|c| {
                c.as_ref().map_or(true, |c| {
                    phrase(c).to_lowercase().contains(&query.to_lowercase())
                })
            })
            .collect();
    }
    let search = format!(
        "%{}%",
        query
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    );
    let mut stmt = db.prepare("SELECT record_json FROM collection_cards WHERE account_key=?1 AND missing_since IS NULL AND json_extract(record_json,'$.owned')>0 AND (json_extract(record_json,'$.display_name') LIKE ?2 ESCAPE '!' OR json_extract(record_json,'$.display_details') LIKE ?2 ESCAPE '!' OR json_extract(record_json,'$.player_name') LIKE ?2 ESCAPE '!' OR ?2='%%') ORDER BY json_extract(record_json,'$.display_name'),template_id LIMIT 60001").map_err(|_|"Cannot read collection.")?;
    let rows = stmt
        .query_map(params![account, search], |r| r.get::<_, String>(0))
        .map_err(|_| "Cannot read collection.")?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "Cannot read collection.")?;
    if rows.len() > 60000 {
        return Err("Collection exceeds the scan limit.".into());
    }
    rows.into_iter()
        .map(|s| serde_json::from_str(&s).map_err(|_| "Invalid saved card.".into()))
        .collect()
}
pub fn export(
    db: &Connection,
    account: &str,
    query: &str,
    directory: &std::path::Path,
) -> Result<String> {
    use std::io::Write;
    let lines = cards(db, account, query)?
        .iter()
        .map(phrase)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if lines.is_empty() {
        return Err("No matching owned cards to export.".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "Clock unavailable.")?
        .as_nanos();
    let path = directory.join(format!("hockey-card-searches-{stamp}.txt"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Cannot create search list in Downloads.")?;
    file.write_all(format!("{}\r\n", lines.join("\r\n")).as_bytes())
        .map_err(|_| "Cannot write search list.")?;
    Ok(path.to_string_lossy().into())
}
fn response(request: reqwest::blocking::RequestBuilder, capture: bool) -> Result<Value> {
    let trace = crate::diagnostics::Trace::begin(&request);
    let response = trace
        .send(request)
        .map_err(|_| "Cannot connect to eBay. Previous results were kept.")?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 => {
            return Err(
                "eBay access denied. Check production developer credentials and Browse access."
                    .into(),
            )
        }
        429 => return Err("eBay rate limit reached. Scan stopped; retry later.".into()),
        500..=599 => return Err("eBay unavailable. Scan stopped; retry later.".into()),
        _ => return Err("Unexpected eBay response. Previous results were kept.".into()),
    }
    if response.content_length().is_some_and(|n| n > MAX_BODY) {
        return Err("eBay response exceeds limit.".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    response
        .take(MAX_BODY + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read eBay response.")?;
    if bytes.len() as u64 > MAX_BODY {
        return Err("eBay response exceeds limit.".into());
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| "eBay returned invalid data.")?;
    if capture {
        trace.payload(crate::diagnostics::Payload::Ebay, &value);
    }
    Ok(value)
}
pub trait Source {
    fn search(&mut self, query: &str) -> Result<Value>;
}
pub struct Ebay {
    client: Client,
    token: Zeroizing<String>,
}
impl Ebay {
    fn client() -> Result<Client> {
        Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .referer(false)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("HockeyCardCompanion/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "Cannot start eBay client.".to_owned())
    }
    pub fn new() -> Result<Self> {
        let credentials = crate::market_credentials::load()?;
        let client = Self::client()?;
        let mut value = response(
            client
                .post("https://api.ebay.com/identity/v1/oauth2/token")
                .basic_auth(credentials.id.as_str(), Some(credentials.secret.as_str()))
                .form(&[
                    ("grant_type", "client_credentials"),
                    ("scope", "https://api.ebay.com/oauth/api_scope"),
                ]),
            false,
        )?;
        let token = Zeroizing::new(
            value["access_token"]
                .take()
                .as_str()
                .filter(|s| !s.is_empty() && s.len() < 16384)
                .ok_or("eBay did not supply an access token.")?
                .to_owned(),
        );
        Ok(Self { client, token })
    }
}
impl Source for Ebay {
    fn search(&mut self, query: &str) -> Result<Value> {
        response(
            self.client
                .get("https://api.ebay.com/buy/browse/v1/item_summary/search")
                .bearer_auth(self.token.as_str())
                .header("X-EBAY-C-MARKETPLACE-ID", "EBAY_US")
                .query(&[
                    ("q", query),
                    ("limit", "50"),
                    ("filter", "buyingOptions:{FIXED_PRICE}"),
                ]),
            true,
        )
    }
}
pub(crate) fn cents(value: &str) -> Option<u64> {
    let mut split = value.split('.');
    let whole = split.next()?;
    let fraction = split.next().unwrap_or("");
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || split.next().is_some()
    {
        return None;
    }
    let amount = whole
        .parse::<u64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(format!("{fraction:0<2}").parse::<u64>().ok()?)?;
    (amount > 0 && amount <= 1_000_000_000).then_some(amount)
}
impl Ebay {
    pub fn auctions(&mut self, query: &str) -> Result<Value> {
        response(
            self.client
                .get("https://api.ebay.com/buy/browse/v1/item_summary/search")
                .bearer_auth(self.token.as_str())
                .header("X-EBAY-C-MARKETPLACE-ID", "EBAY_US")
                .query(&[
                    ("q", query),
                    ("limit", "50"),
                    ("filter", "buyingOptions:{AUCTION}"),
                ]),
            true,
        )
    }
}
pub fn normalize(value: &Value, query: &str) -> Result<Value> {
    let total = value["total"]
        .as_u64()
        .ok_or("eBay search response changed.")?;
    let empty = Vec::new();
    let rows = match value.get("itemSummaries") {
        Some(v) => v.as_array().ok_or("eBay search response changed.")?,
        None if total == 0 => &empty,
        _ => return Err("eBay search response changed.".into()),
    };
    if rows.len() > 50 {
        return Err("eBay search exceeds sample limit.".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut offers = Vec::new();
    for row in rows {
        let Some(id) = row["itemId"].as_str().filter(|s| s.len() <= 128) else {
            continue;
        };
        let Some(title) = row["title"].as_str().filter(|s| s.len() <= 512) else {
            continue;
        };
        let Some(amount) = row["price"]["value"].as_str().and_then(cents) else {
            continue;
        };
        let Some(currency) = row["price"]["currency"]
            .as_str()
            .filter(|s| ["USD", "CAD"].contains(s))
        else {
            continue;
        };
        let Some(mut url) = row["itemWebUrl"].as_str().and_then(|s| Url::parse(s).ok()) else {
            continue;
        };
        if url.scheme() != "https"
            || ![Some("www.ebay.com"), Some("www.ebay.ca")].contains(&url.host_str())
            || !url.path().starts_with("/itm/")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port_or_known_default() != Some(443)
        {
            continue;
        }
        if !seen.insert(id) {
            continue;
        }
        url.set_query(None);
        url.set_fragment(None);
        offers.push(json!({"id":id,"title":title,"amount":amount,"currency":currency,"url":url.as_str(),"kind":"asking","match":"unverified"}));
    }
    Ok(
        json!({"source":"ebay","query":query,"total":total,"sample_limit":50,"offers":offers,"market_estimate":null,"estimate_reason":"No verified sold evidence. Listings may differ in variant, grade or quantity; prices exclude shipping and tax."}),
    )
}
pub fn latest(db: &Connection, account: &str, template: &str) -> Result<Value> {
    if !collection::valid_account(account) || !collection::valid_id(template) {
        return Err("Invalid card.".into());
    }
    use rusqlite::OptionalExtension;
    let value=db.query_row("SELECT result_json,observed_at FROM market_scans WHERE account_key=?1 AND template_id=?2 ORDER BY id DESC LIMIT 1",params![account,template],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional().map_err(|_|"Cannot read market history.")?;
    let raw_card: String = db
        .query_row(
            "SELECT record_json FROM collection_cards WHERE account_key=?1 AND template_id=?2",
            params![account, template],
            |r| r.get(0),
        )
        .map_err(|_| "Card unavailable.")?;
    let card: Card = serde_json::from_str(&raw_card).map_err(|_| "Invalid saved card.")?;
    let result = match value {
        Some((raw, time)) => {
            let mut v: Value = serde_json::from_str(&raw).map_err(|_| "Invalid market history.")?;
            v["observed_at"] = json!(time);
            v
        }
        None => Value::Null,
    };
    Ok(json!({"query":phrase(&card),"result":result}))
}
pub fn scan(
    db: &Mutex<Connection>,
    account: &str,
    query: &str,
    template: Option<&str>,
    source: &mut impl Source,
    cancel: &AtomicBool,
    mut emit: impl FnMut(&Value),
) -> Result<Value> {
    let selected = cards(&*db.lock().map_err(|_| "Collection busy.")?, account, query)?
        .into_iter()
        .filter(|c| template.is_none_or(|id| c.template_id == id))
        .collect::<Vec<_>>();
    let mut processed = 0;
    for card in &selected {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let phrase = phrase(card);
        if !phrase.is_empty() {
            let result = normalize(&source.search(&phrase)?, &phrase)?;
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            db.lock().map_err(|_|"Collection busy.")?.execute("INSERT INTO market_scans(account_key,template_id,result_json) VALUES(?1,?2,?3)",params![account,card.template_id,result.to_string()]).map_err(|_|"Cannot save market research.")?;
        }
        processed += 1;
        emit(&json!({"processed":processed,"total":selected.len()}));
        if processed < selected.len() {
            for _ in 0..10 {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    Ok(
        json!({"processed":processed,"total":selected.len(),"cancelled":cancel.load(Ordering::SeqCst)}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Mutex<Connection>, String) {
        let db = Connection::open_in_memory().unwrap();
        crate::store::initialize(&db).unwrap();
        let key = collection::account_key("fixture");
        db.execute(
            "INSERT INTO collection_runs(id,account_key,status) VALUES(1,?1,'complete')",
            [&key],
        )
        .unwrap();
        for i in 0..14 {
            let raw = json!({"TemplateId":format!("card-{i}"),"DisplayName":"Synthetic Player","DisplayDetails":format!("2023-24 Allure Red Rainbow {i}"),"CardTemplate":{"Owned":3,"CardNumber":i.to_string(),"InsertName":"Red Rainbow"}});
            let card = collection::normalize(&raw).unwrap();
            db.execute("INSERT INTO collection_cards(account_key,template_id,record_json,last_run_id) VALUES(?1,?2,?3,1)",params![key,card.template_id,serde_json::to_string(&card).unwrap()]).unwrap();
        }
        (Mutex::new(db), key)
    }
    #[test]
    fn search_export_covers_all_pages_without_private_metadata_or_quantity_duplicates() {
        let (db, key) = fixture();
        let db = db.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = export(&db, &key, "", dir.path()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 14);
        let mut numbered = cards(&db, &key, "").unwrap().remove(0);
        numbered.display_details = Some("2021-22 Allure".into());
        numbered.card_number = Some("1".into());
        assert!(phrase(&numbered).ends_with(" 1"));
        assert!(text.contains("2023-24 Allure Red Rainbow 13 Synthetic Player"));
        assert!(!text.contains(&key));
        assert!(!text.contains("card-"));
        assert!(!text.contains("http"));
        assert_eq!(cards(&db, &key, "Rainbow 13").unwrap().len(), 1);
        assert_eq!(cards(&db, &key, "%").unwrap().len(), 0);
        assert_eq!(
            cards(&db, &collection::account_key("another"), "")
                .unwrap()
                .len(),
            0
        );
        assert_ne!(export(&db, &key, "", dir.path()).unwrap(), path);
    }
    #[test]
    fn asking_candidates_never_become_sold_estimates_and_amounts_are_exact() {
        let offer = json!({"itemId":"v1|123|0","title":"Synthetic Player PSA 10 lot","price":{"value":"12.34","currency":"USD"},"itemWebUrl":"https://www.ebay.com/itm/123?tracking=removed"});
        let bad = json!({"itemId":"v1|124|0","title":"Other","price":{"value":"12.34","currency":"USD"},"itemWebUrl":"https://untrusted.invalid/itm/124"});
        let result = normalize(
            &json!({"total":100,"itemSummaries":[offer.clone(),offer,bad]}),
            "Synthetic Player",
        )
        .unwrap();
        assert_eq!(result["offers"].as_array().unwrap().len(), 1);
        assert_eq!(result["offers"][0]["amount"], 1234);
        assert_eq!(result["offers"][0]["kind"], "asking");
        assert_eq!(result["offers"][0]["match"], "unverified");
        assert_eq!(result["offers"][0]["url"], "https://www.ebay.com/itm/123");
        assert!(result["market_estimate"].is_null());
        for invalid in ["-1", "NaN", "1.234", "1e3", "0", "99999999999999999999"] {
            assert_eq!(cents(invalid), None);
        }
        assert!(normalize(&json!({"total":0}), "q").is_ok());
        assert!(normalize(&json!({"total":2}), "q").is_err());
    }
    struct Fake {
        calls: usize,
        fail: bool,
    }
    impl Source for Fake {
        fn search(&mut self, _: &str) -> Result<Value> {
            self.calls += 1;
            if self.fail {
                Err("source unavailable".into())
            } else {
                Ok(json!({"total":0}))
            }
        }
    }
    #[test]
    fn saved_research_survives_failure_and_cancel_and_has_account_scope() {
        let (db, key) = fixture();
        let cancel = AtomicBool::new(false);
        let mut source = Fake {
            calls: 0,
            fail: false,
        };
        scan(&db, &key, "", Some("card-0"), &mut source, &cancel, |_| {}).unwrap();
        let saved = latest(&db.lock().unwrap(), &key, "card-0").unwrap();
        assert!(saved["result"]["observed_at"].is_string());
        source.fail = true;
        assert!(scan(&db, &key, "", Some("card-0"), &mut source, &cancel, |_| {}).is_err());
        assert_eq!(latest(&db.lock().unwrap(), &key, "card-0").unwrap(), saved);
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            scan(&db, &key, "", None, &mut source, &cancel, |_| {}).unwrap()["processed"],
            0
        );
        assert_eq!(source.calls, 2);
        assert!(latest(
            &db.lock().unwrap(),
            &collection::account_key("other"),
            "card-0"
        )
        .is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.sqlite3");
        db.lock()
            .unwrap()
            .backup(rusqlite::DatabaseName::Main, &path, None)
            .unwrap();
        assert_eq!(
            latest(&Connection::open(path).unwrap(), &key, "card-0").unwrap(),
            saved
        );
    }
    #[test]
    fn v6_upgrade_backs_up_existing_collection() {
        let (db, _) = fixture();
        let db = db.lock().unwrap();
        db.execute_batch("DROP TABLE comc_collection_changes; DROP TABLE comc_collection_items; DROP TABLE comc_collection_scans;").unwrap();
        db.execute_batch("DROP TABLE catalogue_sale_sources; DROP TABLE catalogue_saved_results; DROP TABLE catalogue_history; DROP TABLE catalogue_evidence; DROP TABLE catalogue_sources; DROP TABLE catalogue_card_subjects; DROP TABLE catalogue_cards; DROP TABLE catalogue_variants; DROP TABLE catalogue_families; DROP TABLE catalogue_products; DROP TABLE catalogue_aliases; DROP TABLE catalogue_subjects; DROP TABLE catalogue_settings; DROP TABLE resale_research_links; DROP TABLE resale_events; DROP TABLE resale_holdings; DROP TABLE resale_imports; DROP TABLE resale_history; DROP TRIGGER collection_research_target; DROP TABLE market_scans; DROP TABLE auction_scans; DROP TABLE sold_evidence; DROP TABLE product_links; DROP TABLE research_targets; DROP TABLE candidate_reviews; DROP TABLE search_overrides; DROP TABLE candidate_review_history; DROP TABLE watches; DROP TABLE deal_alerts; DROP TABLE comc_snapshots; DROP TABLE comc_research; DROP TABLE comc_products; DROP TABLE monitoring_settings; PRAGMA user_version=5;")
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("collection.sqlite3");
        db.backup(rusqlite::DatabaseName::Main, &path, None)
            .unwrap();
        let db = Connection::open(&path).unwrap();
        crate::store::initialize(&db).unwrap();
        crate::store::initialize(&db).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM collection_cards", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            14
        );
        let before = Connection::open(path.with_extension("pre-v6.sqlite3")).unwrap();
        assert_eq!(
            before
                .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            5
        );
    }
    fn saved_csv(query: &str, price: &str, format: &str) -> String {
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer
            .write_record([
                "query",
                "title",
                "price",
                "currency",
                "shipping",
                "url",
                "captured_on",
                "buying_format",
            ])
            .unwrap();
        writer
            .write_record([
                query,
                "Synthetic Player, Red Rainbow",
                price,
                "USD",
                "0",
                "https://www.ebay.com/itm/123456?tracking=remove",
                "2026-01-02",
                format,
            ])
            .unwrap();
        String::from_utf8(writer.into_inner().unwrap()).unwrap()
    }
    #[test]
    fn saved_bin_import_is_atomic_idempotent_and_keeps_capture_date() {
        let (db, key) = fixture();
        let mut db = db.lock().unwrap();
        let query = phrase(&cards(&db, &key, "").unwrap()[0]);
        let csv = saved_csv(&query, "12.34", "buy_it_now");
        assert_eq!(import_saved(&mut db, &key, &csv).unwrap()["updated"], 1);
        assert_eq!(import_saved(&mut db, &key, &csv).unwrap()["skipped"], 1);
        let result = latest(&db, &key, "card-0").unwrap();
        assert_eq!(result["result"]["source"], "ebay_saved_listings");
        assert_eq!(result["result"]["offers"][0]["captured_on"], "2026-01-02");
        assert_eq!(result["result"]["offers"][0]["amount"], 1234);
        assert_eq!(result["result"]["offers"][0]["shipping"], 0);
        assert!(result["result"]["market_estimate"].is_null());
        assert_eq!(
            result["result"]["offers"][0]["url"],
            "https://www.ebay.com/itm/123456"
        );
        assert!(import_saved(&mut db, &key, &saved_csv(&query, "12.34", "auction")).is_err());
        assert!(import_saved(&mut db, &collection::account_key("other"), &csv).is_err());
        let invalid = csv.replace("2026-01-02", "2099-02-31");
        assert!(import_saved(&mut db, &key, &invalid).is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM market_scans", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn invalid_second_saved_listing_prevents_partial_import() {
        let (db, key) = fixture();
        let mut db = db.lock().unwrap();
        let query = phrase(&cards(&db, &key, "").unwrap()[0]);
        let mut csv = saved_csv(&query, "12.34", "buy_it_now");
        let bad = saved_csv(&query, "not a price", "buy_it_now");
        csv.push_str(bad.split_once('\n').unwrap().1);
        assert!(import_saved(&mut db, &key, &csv).is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM market_scans", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }
}
