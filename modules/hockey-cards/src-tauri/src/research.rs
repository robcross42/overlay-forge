use crate::{
    epack::collection::{self, Card},
    market::{self, Source},
    AppState,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager, State};
type Result<T> = std::result::Result<T, String>;
fn db_error(_: rusqlite::Error) -> String {
    "Cannot access market research.".into()
}
fn card(db: &Connection, account: &str, template: &str) -> Result<Card> {
    if (account != crate::resale::ACCOUNT && !collection::valid_account(account))
        || !collection::valid_id(template)
    {
        return Err("Invalid card identity.".into());
    }
    let raw: String = db
        .query_row(
            "SELECT COALESCE(t.record_json,c.record_json) FROM research_targets t LEFT JOIN collection_cards c USING(account_key,template_id) WHERE t.account_key=?1 AND t.template_id=?2",
            params![account, template],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    serde_json::from_str(&raw).map_err(|_| "Saved card is invalid.".into())
}
fn query(db: &Connection, account: &str, card: &Card) -> Result<String> {
    Ok(db
        .query_row(
            "SELECT phrase FROM search_overrides WHERE account_key=?1 AND template_id=?2",
            params![account, card.template_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_error)?
        .unwrap_or_else(|| market::phrase(card)))
}
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}
fn contains(title: &[String], text: &str) -> bool {
    let expected = words(text);
    !expected.is_empty() && expected.iter().all(|word| title.contains(word))
}
fn matching(card: &Card, title: &str) -> (&'static str, &'static str) {
    let tokens = words(title);
    if [
        "lot", "lots", "bundle", "psa", "bgs", "sgc", "cgc", "graded", "reprint", "digital",
    ]
    .iter()
    .any(|s| tokens.iter().any(|v| v == s))
        || title.to_lowercase().contains("you pick")
    {
        return ("excluded", "Lot, graded, digital or selectable listing");
    }
    let Some(name) = card.player_name.as_deref().or(card.display_name.as_deref()) else {
        return ("uncertain", "Missing player identity");
    };
    let Some(set) = card.display_details.as_deref() else {
        return ("uncertain", "Missing set identity");
    };
    let Some(number) = card.card_number.as_deref() else {
        return ("uncertain", "Missing card number");
    };
    if !words(set)
        .iter()
        .any(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return ("uncertain", "Missing year identity");
    }
    if !contains(&tokens, name) || !contains(&tokens, set) || !contains(&tokens, number) {
        return (
            "uncertain",
            "Player, year, set or card number does not match",
        );
    }
    if let Some(parallel) = card.insert_name.as_deref().filter(|v| !v.is_empty()) {
        if !contains(&tokens, parallel) {
            return ("uncertain", "Parallel or insert does not match");
        }
    } else {
        return ("uncertain", "Parallel identity requires review");
    }
    // Extra parallel/serial/condition terms are not silently accepted as a base match.
    let identity = words(&market::phrase(card));
    if tokens.iter().any(|s| {
        [
            "gold",
            "silver",
            "red",
            "blue",
            "green",
            "black",
            "purple",
            "rainbow",
            "refractor",
            "auto",
            "autograph",
            "patch",
            "jersey",
            "numbered",
        ]
        .contains(&s.as_str())
            && !identity.contains(s)
    }) {
        return ("uncertain", "Additional variant terms require review");
    }
    ("matched", "Conservative title match; verify condition")
}
fn offers(db: &Connection, account: &str, card: &Card, format: &str) -> Result<Value> {
    let sql = if format == "fixed" {
        "SELECT result_json,observed_at FROM market_scans WHERE account_key=?1 AND template_id=?2 ORDER BY id DESC LIMIT 1"
    } else {
        "SELECT result_json,observed_at FROM auction_scans WHERE account_key=?1 AND template_id=?2 ORDER BY id DESC LIMIT 1"
    };
    let saved: Option<(String, String)> = db
        .query_row(sql, params![account, card.template_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(db_error)?;
    let Some((raw, time)) = saved else {
        return Ok(Value::Null);
    };
    let mut result: Value = serde_json::from_str(&raw).map_err(|_| "Saved research is invalid.")?;
    result["observed_at"] = json!(time);
    if let Some(offers) = result["offers"].as_array_mut() {
        for offer in offers {
            let (status, reason) = matching(card, offer["title"].as_str().unwrap_or(""));
            let reviewed: Option<bool> = db.query_row("SELECT included FROM candidate_reviews WHERE account_key=?1 AND template_id=?2 AND format=?3 AND item_id=?4 AND title=?5", params![account,card.template_id,format,offer["id"].as_str().unwrap_or(""),offer["title"].as_str().unwrap_or("")], |r|r.get(0)).optional().map_err(db_error)?;
            offer["match_status"] = json!(status);
            offer["match_reason"] = json!(reason);
            offer["reviewed"] = json!(reviewed.is_some());
            offer["included"] = json!(reviewed.unwrap_or(status == "matched"));
        }
    }
    Ok(result)
}
fn ranges(offers: &Value) -> Value {
    let mut result = Vec::new();
    for currency in ["USD", "CAD"] {
        let amounts: Vec<u64> = offers
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["included"] == true && o["currency"] == currency)
            .filter_map(|o| o["amount"].as_u64())
            .collect();
        if let (Some(min), Some(max)) = (amounts.iter().min(), amounts.iter().max()) {
            result.push(json!({"currency":currency,"min":min,"max":max,"count":amounts.len()}));
        }
    }
    json!(result)
}
fn sold(db: &Connection, account: &str, template: &str) -> Result<Value> {
    let mut stmt = db.prepare("SELECT id,amount,currency,sold_on,condition,reference,recorded_at FROM sold_evidence WHERE account_key=?1 AND template_id=?2 AND sold_on>=date('now','-90 days') ORDER BY sold_on DESC,id DESC").map_err(db_error)?;
    let rows = stmt.query_map(params![account,template], |r|Ok(json!({"id":r.get::<_,i64>(0)?,"amount":r.get::<_,i64>(1)?,"currency":r.get::<_,String>(2)?,"sold_on":r.get::<_,String>(3)?,"condition":r.get::<_,String>(4)?,"reference":r.get::<_,String>(5)?,"recorded_at":r.get::<_,String>(6)?,"source":"ebay","included":true}))).map_err(db_error)?.collect::<std::result::Result<Vec<_>,_>>().map_err(db_error)?;
    Ok(json!(rows))
}
pub fn details(db: &Connection, account: &str, template: &str) -> Result<Value> {
    let card = card(db, account, template)?;
    let fixed = offers(db, account, &card, "fixed")?;
    let auction = offers(db, account, &card, "auction")?;
    let sold = sold(db, account, template)?;
    let link: Option<Value> = db.query_row("SELECT product_id,condition FROM product_links WHERE account_key=?1 AND template_id=?2", params![account,template], |r|Ok(json!({"product_id":r.get::<_,String>(0)?,"condition":r.get::<_,String>(1)?}))).optional().map_err(db_error)?;
    let phrase = query(db, account, &card)?;
    let mut sold_search = reqwest::Url::parse("https://www.ebay.com/sch/i.html")
        .map_err(|_| "Cannot create sold search URL.")?;
    sold_search
        .query_pairs_mut()
        .append_pair("_nkw", &phrase)
        .append_pair("LH_Sold", "1")
        .append_pair("LH_Complete", "1");
    let sold_status = if sold.as_array().is_some_and(|rows| !rows.is_empty()) {
        "saved_evidence"
    } else {
        "no_saved_evidence"
    };
    Ok(
        json!({"query":phrase,"sold_search_url":sold_search.as_str(),"sold_status":sold_status,"fixed":fixed,"auction":auction,"sold":sold,"fixed_range":ranges(&fixed["offers"]),"auction_range":ranges(&auction["offers"]),"sold_range":ranges(&sold),"comc_link":link}),
    )
}
#[tauri::command]
pub fn research_collection(state: State<AppState>, query: String) -> Result<Value> {
    let session = state
        .epack_session
        .try_lock()
        .map_err(|_| "Account is busy.")?;
    let db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
    let snapshot = collection::snapshot(&db, session.as_ref().and_then(|s| s.account_key()), "", 0)
        .map_err(|e| e.to_string())?;
    let Some(account) = snapshot["account_key"].as_str() else {
        return Ok(json!({"account_key":null,"cards":[]}));
    };
    let mut rows = Vec::new();
    for card in market::cards(&db, account, &query)? {
        let detail = details(&db, account, &card.template_id)?;
        let mut record = serde_json::to_value(&card).map_err(|_| "Cannot read card.")?;
        record.as_object_mut().unwrap().remove("raw");
        record["pricing"] = json!({"fixed":detail["fixed_range"],"auction":detail["auction_range"],"sold":detail["sold_range"],"fixed_at":detail["fixed"]["observed_at"],"auction_at":detail["auction"]["observed_at"]});
        rows.push(record);
    }
    let total_owned:u64=db.query_row("SELECT count(*) FROM collection_cards WHERE account_key=?1 AND missing_since IS NULL AND json_extract(record_json,'$.owned')>0",[account],|r|r.get(0)).map_err(db_error)?;
    Ok(
        json!({"account_key":account,"cards":rows,"last_sync":snapshot["last_sync"],"total_owned":total_owned}),
    )
}
#[tauri::command]
pub fn research_open_url(url: String) -> Result<()> {
    let parsed = reqwest::Url::parse(&url).map_err(|_| "Invalid marketplace URL.")?;
    if url.len() > 2048
        || parsed.scheme() != "https"
        || ![
            Some("www.ebay.com"),
            Some("www.ebay.ca"),
            Some("www.comc.com"),
            Some("comc.com"),
            Some("www.theauthority.com"),
            Some("theauthority.com"),
        ]
        .contains(&parsed.host_str())
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port_or_known_default() != Some(443)
    {
        return Err("Invalid marketplace URL.".into());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let url: Vec<u16> = parsed.as_str().encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("Cannot open the default browser.".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Open this marketplace URL in your browser.".into())
    }
}
#[tauri::command]
pub fn research_detail(state: State<AppState>, account: String, template: String) -> Result<Value> {
    details(
        &*state.db.try_lock().map_err(|_| "Collection is busy.")?,
        &account,
        &template,
    )
}
#[tauri::command]
pub fn research_query(
    state: State<AppState>,
    account: String,
    template: String,
    phrase: String,
) -> Result<()> {
    if phrase.len() > 256 || phrase.chars().any(char::is_control) {
        return Err("Search phrase must be at most 256 characters.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
    card(&db, &account, &template)?;
    if phrase.trim().is_empty() {
        db.execute(
            "DELETE FROM search_overrides WHERE account_key=?1 AND template_id=?2",
            params![account, template],
        )
        .map_err(db_error)?;
    } else {
        db.execute("INSERT INTO search_overrides(account_key,template_id,phrase) VALUES(?1,?2,?3) ON CONFLICT(account_key,template_id) DO UPDATE SET phrase=excluded.phrase",params![account,template,phrase.trim()]).map_err(db_error)?;
    }
    Ok(())
}
#[tauri::command]
pub fn research_review(
    state: State<AppState>,
    account: String,
    template: String,
    format: String,
    item: String,
    included: bool,
) -> Result<()> {
    if !["fixed", "auction"].contains(&format.as_str()) || item.len() > 128 {
        return Err("Invalid candidate.".into());
    }
    let db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
    let card = card(&db, &account, &template)?;
    let result = offers(&db, &account, &card, &format)?;
    if !result["offers"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|r| r["id"] == item))
    {
        return Err("Candidate no longer belongs to the latest scan.".into());
    }
    let title = result["offers"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == item))
        .and_then(|r| r["title"].as_str())
        .ok_or("Candidate title unavailable.")?;
    let tx = db.unchecked_transaction().map_err(db_error)?;
    tx.execute("INSERT INTO candidate_reviews(account_key,template_id,format,item_id,title,included) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(account_key,template_id,format,item_id) DO UPDATE SET title=excluded.title,included=excluded.included,updated_at=CURRENT_TIMESTAMP",params![account,template,format,item,title,included]).map_err(db_error)?;
    tx.execute("INSERT INTO candidate_review_history(account_key,template_id,format,item_id,title,included) VALUES(?1,?2,?3,?4,?5,?6)",params![account,template,format,item,title,included]).map_err(db_error)?;
    tx.commit().map_err(db_error)?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sale {
    amount: String,
    currency: String,
    sold_on: String,
    condition: String,
    reference: String,
}
#[tauri::command]
pub fn research_sold_import(
    state: State<AppState>,
    account: String,
    template: String,
    sales: Vec<Sale>,
    confirmed: bool,
) -> Result<usize> {
    if !confirmed {
        return Err("Confirm exact card, parallel, condition and actual transaction prices before recording sales.".into());
    }
    if sales.is_empty() || sales.len() > 500 {
        return Err("Supply between 1 and 500 sales.".into());
    }
    let mut db = state.db.try_lock().map_err(|_| "Collection is busy.")?;
    card(&db, &account, &template)?;
    let tx = db.transaction().map_err(db_error)?;
    let mut inserted = 0;
    for sale in sales {
        let amount = market::cents(&sale.amount)
            .filter(|v| *v > 0 && *v <= 1_000_000_000)
            .ok_or("Invalid sale amount.")? as i64;
        let date_valid: bool = tx
            .query_row(
                "SELECT length(?1)=10 AND date(?1,'+0 days')=?1 AND ?1<=date('now')",
                [&sale.sold_on],
                |r| r.get(0),
            )
            .unwrap_or(false);
        let url = reqwest::Url::parse(&sale.reference)
            .map_err(|_| "Supply an eBay sale reference URL.")?;
        if !date_valid
            || !["USD", "CAD"].contains(&sale.currency.as_str())
            || url.port_or_known_default() != Some(443)
            || sale.condition.trim().is_empty()
            || sale.condition.len() > 128
            || sale.reference.len() > 2048
            || url.scheme() != "https"
            || ![Some("www.ebay.com"), Some("www.ebay.ca")].contains(&url.host_str())
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Invalid date, currency, condition or eBay reference.".to_owned());
        }
        inserted+=tx.execute("INSERT OR IGNORE INTO sold_evidence(account_key,template_id,amount,currency,sold_on,condition,reference) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![account,template,amount,sale.currency,sale.sold_on,sale.condition.trim(),sale.reference]).map_err(db_error)?;
    }
    tx.commit().map_err(db_error)?;
    Ok(inserted)
}
fn pace(cancel: &std::sync::atomic::AtomicBool) {
    for _ in 0..10 {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
#[tauri::command]
pub async fn research_scan(
    app: tauri::AppHandle,
    account: String,
    templates: Option<Vec<String>>,
) -> Result<Value> {
    if templates.as_ref().is_some_and(|v| {
        v.is_empty() || v.len() > 60000 || v.iter().any(|s| !collection::valid_id(s))
    }) {
        return Err("Invalid pricing selection.".into());
    }
    let state = app.state::<AppState>();
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("Pricing refresh already running.".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let worker = app.clone();
    let result=tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        let state=worker.state::<AppState>();
        let cards=if account==crate::resale::ACCOUNT && templates.as_ref().is_some_and(|ids|ids.iter().all(|id|id.starts_with("catalogue-"))) {
            let db=state.db.lock().map_err(|_|"Collection is busy.")?;
            templates.as_ref().unwrap().iter().map(|id|card(&db,&account,id)).collect::<Result<Vec<_>>>()?
        }else{market::cards(&*state.db.lock().map_err(|_|"Collection is busy.")?,&account,"")?.into_iter().filter(|c|templates.as_ref().is_none_or(|ids|ids.contains(&c.template_id))).collect::<Vec<_>>()};
        if cards.is_empty() {return Err("No owned cards selected.".into());}
        if templates.as_ref().is_some_and(|ids|ids.iter().collect::<std::collections::HashSet<_>>().len()!=cards.len()) {return Err("Some selected cards are no longer owned. Refresh your collection selection.".into());}
        let mut source=market::Ebay::new()?;
        let mut processed=0;
        worker.emit("market-progress",json!({"processed":0,"total":cards.len()})).ok();
        for card in &cards {
            if state.cancel.load(Ordering::SeqCst) {break;}
            let phrase=query(&*state.db.lock().map_err(|_|"Collection is busy.")?,&account,card)?;
            let fixed=market::normalize(&source.search(&phrase)?,&phrase)?;
            state.db.lock().map_err(|_|"Collection is busy.")?.execute("INSERT INTO market_scans(account_key,template_id,result_json) VALUES(?1,?2,?3)",params![account,card.template_id,fixed.to_string()]).map_err(db_error)?;
            pace(&state.cancel);
            if state.cancel.load(Ordering::SeqCst) {break;}
            let mut raw=source.auctions(&phrase)?;
            if let Some(rows)=raw.get_mut("itemSummaries").and_then(Value::as_array_mut) {for row in rows {if row["currentBidPrice"].is_object() {row["price"]=row["currentBidPrice"].clone();}}}
            let mut auction=market::normalize(&raw,&phrase)?;
            if let Some(rows)=auction["offers"].as_array_mut() {for offer in rows {if let Some(original)=raw["itemSummaries"].as_array().and_then(|rows|rows.iter().find(|r|r["itemId"]==offer["id"])) {
                offer["bid_count"]=original["bidCount"].as_u64().map_or(Value::Null,|v|json!(v));
                offer["ends_at"]=original["itemEndDate"].as_str().filter(|s|s.len()<64).map_or(Value::Null,|v|json!(v));
                offer["price_basis"]=json!(match original["bidCount"].as_u64() {Some(0)=>"starting price",Some(_)=>"current bid",None=>"bid/start unknown"});
            }}}
            state.db.lock().map_err(|_|"Collection is busy.")?.execute("INSERT INTO auction_scans(account_key,template_id,result_json) VALUES(?1,?2,?3)",params![account,card.template_id,auction.to_string()]).map_err(db_error)?;
            processed+=1;
            worker.emit("market-progress",json!({"processed":processed,"total":cards.len()})).ok();
            if processed<cards.len() {pace(&state.cancel);}
        }
        Ok(json!({"processed":processed,"total":cards.len(),"cancelled":state.cancel.load(Ordering::SeqCst)}))
    }).await;
    state.busy.store(false, Ordering::SeqCst);
    result.map_err(|_| "Pricing worker failed; completed results were retained.")?
}
