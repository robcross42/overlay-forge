use super::{
    http::{Error, Response, Result, DETAILS, ROOT},
    Product, Progress,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::{Mutex, MutexGuard};
fn err(_: rusqlite::Error) -> Error {
    Error::new(
        "database",
        "Catalog database operation failed. Previous committed products remain saved.",
    )
}
fn lock(db: &Mutex<Connection>) -> Result<MutexGuard<'_, Connection>> {
    db.lock()
        .map_err(|_| Error::new("database", "Database lock failed."))
}
pub fn start(db: &Mutex<Connection>) -> Result<i64> {
    let db = lock(db)?;
    db.execute("INSERT INTO provider_sync_runs DEFAULT VALUES", [])
        .map_err(err)?;
    Ok(db.last_insert_rowid())
}
pub fn finish(db: &Mutex<Connection>, run: i64, state: &Progress) -> Result<()> {
    lock(db)?.execute("UPDATE provider_sync_runs SET status=?1, result=?2, finished_at=CURRENT_TIMESTAMP WHERE id=?3",
        params![state.status, serde_json::to_string(state).expect("progress serialization"), run]).map_err(err)?;
    Ok(())
}
pub fn page(
    db: &Mutex<Connection>,
    run: i64,
    endpoint: &str,
    request: &Value,
    response: &Response,
) -> Result<()> {
    lock(db)?.execute("INSERT INTO provider_catalog_pages(run_id,endpoint,request,raw,source_date) VALUES(?1,?2,?3,?4,?5)",
        params![run,format!("{ROOT}{endpoint}"),request.to_string(),response.value.to_string(),response.source_date]).map_err(err)?;
    Ok(())
}
pub fn failure(db: &Mutex<Connection>, run: i64, id: Option<&str>, error: &Error) -> Result<()> {
    lock(db)?
        .execute(
            "INSERT INTO provider_sync_errors(run_id,product_id,error) VALUES(?1,?2,?3)",
            params![
                run,
                id,
                serde_json::to_string(error).expect("error serialization")
            ],
        )
        .map_err(err)?;
    Ok(())
}
pub fn exists(db: &Mutex<Connection>, id: &str) -> Result<bool> {
    lock(db)?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM provider_products WHERE product_id=?1)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)
}
pub fn fresh(db: &Mutex<Connection>, id: &str) -> Result<bool> {
    lock(db)?.query_row("SELECT EXISTS(SELECT 1 FROM provider_products p JOIN provider_product_snapshots s ON s.id=p.snapshot_id WHERE p.product_id=?1 AND p.last_observed>datetime('now','-24 hours') AND json_extract(s.normalized,'$.odds_parser_version')=?2)",params![id,super::odds::VERSION],|r|r.get(0)).map_err(err)
}
pub fn save(
    db: &Mutex<Connection>,
    run: i64,
    product: &Product,
    response: &Response,
) -> Result<()> {
    let mut db = lock(db)?;
    let tx = db.transaction().map_err(err)?;
    let raw = response.value.to_string();
    let normalized = serde_json::to_string(product).expect("product serialization");
    let previous: Option<(i64,String,String)> = tx.query_row("SELECT s.id,s.raw,s.normalized FROM provider_products p JOIN provider_product_snapshots s ON s.id=p.snapshot_id WHERE p.product_id=?1",[&product.product_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
    tx.execute("INSERT INTO provider_products(product_id,title) VALUES(?1,?2) ON CONFLICT(product_id) DO UPDATE SET title=excluded.title,last_observed=CURRENT_TIMESTAMP",
        params![product.product_id,product.title]).map_err(err)?;
    if previous.is_some_and(|(_, r, n)| r == raw && n == normalized) {
        return tx.commit().map_err(err);
    }
    tx.execute("INSERT INTO provider_product_snapshots(product_id,run_id,endpoint,raw,normalized,source_date) VALUES(?1,?2,?3,?4,?5,?6)",
        params![product.product_id,run,format!("{ROOT}{DETAILS}?productId={}",product.product_id),raw,normalized,response.source_date]).map_err(err)?;
    let snapshot = tx.last_insert_rowid();
    for price in &product.prices {
        let availability = price.availability.to_string();
        let discount = price.discount.to_string();
        let same: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM provider_product_prices WHERE id=(SELECT MAX(id) FROM provider_product_prices WHERE product_id=?1 AND item_id=?2) AND amount=?3 AND currency=?4 AND availability=?5 AND discount=?6 AND item_type=?7 AND currency_source=?8)",
            params![product.product_id,price.item_id,price.amount,price.currency,availability,discount,price.item_type,price.currency_source],|r|r.get(0)).map_err(err)?;
        if !same {
            tx.execute("INSERT INTO provider_product_prices(product_id,item_id,item_type,amount,currency,currency_source,availability,discount,snapshot_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![product.product_id,price.item_id,price.item_type,price.amount,price.currency,price.currency_source,availability,discount,snapshot]).map_err(err)?;
        }
    }
    for odds in &product.odds {
        tx.execute("INSERT INTO provider_product_odds_raw(snapshot_id,raw_content,normalized_text,parser_version,parse_status) VALUES(?1,?2,?3,?4,?5)",
            params![snapshot,odds.raw_content,odds.normalized_text,odds.parser_version,odds.parse_status]).map_err(err)?;
        let raw_id = tx.last_insert_rowid();
        for entry in &odds.entries {
            tx.execute(
                "INSERT INTO provider_product_odds(raw_id,entry) VALUES(?1,?2)",
                params![
                    raw_id,
                    serde_json::to_string(entry).expect("odds serialization")
                ],
            )
            .map_err(err)?;
        }
    }
    tx.execute(
        "UPDATE provider_products SET snapshot_id=?1 WHERE product_id=?2",
        params![snapshot, product.product_id],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}
pub fn catalog(db: &Connection) -> Result<Value> {
    let mut stmt = db.prepare("SELECT p.product_id,p.title,p.last_observed,s.normalized FROM provider_products p JOIN provider_product_snapshots s ON s.id=p.snapshot_id ORDER BY p.title LIMIT 10000").map_err(err)?;
    let products = stmt.query_map([],|r| {
        let normalized: String = r.get(3)?;
        let p: Value = serde_json::from_str(&normalized).unwrap_or(Value::Null);
        Ok(json!({"product_id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"last_observed":r.get::<_,String>(2)?,
            "available":p["available"],"prices":p["prices"],"odds_status": odds_status(&p)}))
    }).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
    let mut stmt = db
        .prepare(
            "SELECT id,started_at,status,result FROM provider_sync_runs ORDER BY id DESC LIMIT 10",
        )
        .map_err(err)?;
    let runs = stmt.query_map([],|r| {
        let result: String = r.get(3)?;
        Ok(json!({"id":r.get::<_,i64>(0)?,"started_at":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,"result":serde_json::from_str::<Value>(&result).unwrap_or(Value::Null)}))
    }).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
    let mut stmt = db.prepare("SELECT run_id,product_id,error FROM provider_sync_errors WHERE run_id IN (SELECT id FROM provider_sync_runs ORDER BY id DESC LIMIT 10) ORDER BY id DESC LIMIT 100").map_err(err)?;
    let errors = stmt.query_map([],|r| {
        let error: String = r.get(2)?;
        Ok(json!({"run_id":r.get::<_,i64>(0)?,"product_id":r.get::<_,Option<String>>(1)?,"error":serde_json::from_str::<Value>(&error).unwrap_or(Value::Null)}))
    }).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?;
    Ok(json!({"products":products,"runs":runs,"errors":errors}))
}
fn odds_status(product: &Value) -> &'static str {
    let Some(items) = product["odds"].as_array().filter(|a| !a.is_empty()) else {
        return "missing";
    };
    if items.iter().all(|o| o["parse_status"] == "no_odds") {
        return "no_odds";
    }
    if items
        .iter()
        .all(|o| o["parse_status"] == "parsed" || o["parse_status"] == "no_odds")
    {
        return "parsed";
    }
    "review"
}
pub fn product_detail(db: &Connection, id: &str) -> Result<Value> {
    super::validate_id(id)?;
    let mut detail: Value = db.query_row("SELECT s.normalized FROM provider_products p JOIN provider_product_snapshots s ON s.id=p.snapshot_id WHERE p.product_id=?1",[id],|r|r.get::<_,String>(0)).map_err(err)
        .and_then(|s|serde_json::from_str(&s).map_err(|_|Error::schema("Stored product data is invalid.")))?;
    let product: Product = serde_json::from_value(detail.clone())
        .map_err(|_| Error::schema("Stored product data is invalid."))?;
    detail["summary"] = super::value::summary(&product);
    detail["last_observed"] = json!(db
        .query_row(
            "SELECT last_observed FROM provider_products WHERE product_id=?1",
            [id],
            |r| r.get::<_, String>(0)
        )
        .map_err(err)?);
    let mut stmt = db.prepare("SELECT item_type,amount,currency,observed_at,snapshot_id FROM provider_product_prices WHERE product_id=?1 ORDER BY id DESC LIMIT 500").map_err(err)?;
    detail["price_history"] = json!(stmt.query_map([id],|r|Ok(json!({"item_type":r.get::<_,String>(0)?,"amount":r.get::<_,i64>(1)?,"currency":r.get::<_,String>(2)?,"observed_at":r.get::<_,String>(3)?,"snapshot_id":r.get::<_,i64>(4)?}))).map_err(err)?.collect::<std::result::Result<Vec<_>,_>>().map_err(err)?);
    Ok(detail)
}
