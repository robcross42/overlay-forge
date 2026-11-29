use super::*;
use http::{Response, MAX_BODY};
use std::{collections::VecDeque, sync::atomic::Ordering};
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/product.json")).unwrap()
}
fn db() -> Mutex<Connection> {
    let db = Connection::open_in_memory().unwrap();
    crate::store::initialize(&db).unwrap();
    Mutex::new(db)
}
fn response(value: Value) -> Result<Response> {
    Ok(Response {
        value,
        source_date: Some("Mon, 07 Sep 2026 12:00:00 GMT".into()),
    })
}
struct Fake {
    replies: VecDeque<Result<Response>>,
    calls: Vec<String>,
}
impl CatalogClient for Fake {
    fn request(
        &mut self,
        path: &str,
        _: Option<&Value>,
        _: Option<&str>,
        cancel: &AtomicBool,
    ) -> Result<Response> {
        http::check_cancel(cancel)?;
        self.calls.push(path.into());
        self.replies.pop_front().expect("unexpected request")
    }
}
fn fake(detail: Value) -> Fake {
    Fake {
        replies: VecDeque::from([
            response(json!({"Page":1,"Pages":1,"TotalItems":1,"ProductIds":["fixture-product"]})),
            response(json!([{"ProductId":"fixture-product"}])),
            response(detail),
        ]),
        calls: vec![],
    }
}
fn count(db: &Mutex<Connection>, table: &str) -> i64 {
    db.lock()
        .unwrap()
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
#[test]
fn browse_serialization_and_defensive_pagination() {
    assert_eq!(
        browse_body(2, 25),
        json!({"SelectedFilters":{"genre":"Hockey"},"Sort":"rdd","SearchTerms":[],"PageSize":25,"Page":2,"Wishlist":false})
    );
    for value in [
        json!({}),
        json!({"Page":2,"Pages":1,"TotalItems":1,"ProductIds":["a"]}),
        json!({"Page":1,"Pages":999,"TotalItems":1,"ProductIds":["a"]}),
        json!({"Page":1,"Pages":1,"TotalItems":1,"ProductIds":["../bad"]}),
    ] {
        assert!(Browse::read(&value, 1, 50).is_err());
    }
}
#[test]
fn detail_fields_currency_and_schema_drift() {
    let mut raw = fixture();
    let p = parse_product(&raw, "fixture-product").unwrap();
    assert_eq!(p.prices[0].amount, 1499);
    assert_eq!(p.prices[0].currency, "USD");
    assert_eq!(p.prices[1].currency, "CAD");
    assert!(p.prices[0].currency_source.contains("/Store"));
    assert_eq!(p.odds[0].entries.len(), 4);
    assert!(p.description.contains("Synthetic"));
    assert!(parse_product(&raw, "wrong-id").is_err());
    raw["success"]["StoreItems"][0]["Price"] = json!("1.999");
    assert!(parse_product(&raw, "fixture-product").is_err());
    for v in [
        json!(null),
        json!(-1),
        json!("NaN"),
        json!("1e3"),
        json!("900000000000000000000000"),
    ] {
        assert!(amount(&v).is_err());
    }
    assert_eq!(amount(&json!("0.01")).unwrap(), 1);
    raw = fixture();
    raw["success"]["Metadata"] = Value::Null;
    assert!(parse_product(&raw, "fixture-product").is_err());
}
#[test]
fn sync_idempotency_price_history_and_stale_cache() {
    let db = db();
    let cancel = AtomicBool::new(false);
    assert_eq!(
        sync(
            &db,
            &mut fake(fixture()),
            Refresh::Full,
            None,
            &cancel,
            |_| {}
        )
        .unwrap()
        .status,
        "complete"
    );
    sync(
        &db,
        &mut fake(fixture()),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!(count(&db, "provider_products"), 1);
    assert_eq!(count(&db, "provider_product_snapshots"), 1);
    assert_eq!(count(&db, "provider_product_prices"), 2);
    let mut changed = fixture();
    changed["success"]["StoreItems"][0]["Price"] = json!(12.99);
    sync(
        &db,
        &mut fake(changed),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!(count(&db, "provider_product_prices"), 3);
    assert_eq!(count(&db, "provider_product_snapshots"), 2);
    let mut cached = fake(fixture());
    let p = sync(&db, &mut cached, Refresh::Stale, None, &cancel, |_| {}).unwrap();
    assert_eq!(p.cached, 1);
    assert_eq!(cached.calls, vec![BROWSE]);
    let db = db.lock().unwrap();
    let detail = product_detail(&db, "fixture-product").unwrap();
    assert_eq!(detail["price_history"].as_array().unwrap().len(), 3);
    let raw: String = db
        .query_row(
            "SELECT raw FROM provider_product_snapshots LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(raw.contains("UnknownFutureField"));
}
#[test]
fn partial_failure_keeps_previous_product_and_records_errors() {
    let db = db();
    let cancel = AtomicBool::new(false);
    sync(
        &db,
        &mut fake(fixture()),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    let p = sync(
        &db,
        &mut fake(json!({"success":null,"failure":"synthetic"})),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!(p.status, "partial");
    assert_eq!(count(&db, "provider_product_snapshots"), 1);
    assert_eq!(count(&db, "provider_sync_errors"), 1);
}
#[test]
fn pagination_deduplicates_and_rejects_inconsistent_totals() {
    let db = db();
    let mut client = Fake {
        calls: vec![],
        replies: VecDeque::from([
            response(json!({"Page":1,"Pages":2,"TotalItems":2,"ProductIds":["fixture-product"]})),
            response(
                json!({"Page":2,"Pages":2,"TotalItems":2,"ProductIds":["fixture-product","second-product"]}),
            ),
            response(json!([{"ProductId":"fixture-product"},{"ProductId":"second-product"}])),
            response(fixture()),
            response(json!({"failure":"synthetic missing product"})),
        ]),
    };
    let p = sync(
        &db,
        &mut client,
        Refresh::Full,
        None,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(p.discovered, 2);
    assert_eq!(p.fetched, 1);
    assert_eq!(p.errors, 1);
    let mut client = fake(fixture());
    client.replies[0] =
        response(json!({"Page":1,"Pages":1,"TotalItems":2,"ProductIds":["fixture-product"]}));
    assert_eq!(
        sync(
            &db,
            &mut client,
            Refresh::Full,
            None,
            &AtomicBool::new(false),
            |_| {}
        )
        .unwrap()
        .status,
        "failed"
    );
}
#[test]
fn cancellation_preserves_completed_products_and_individual_refresh_is_bounded() {
    let db = db();
    let cancel = AtomicBool::new(false);
    sync(
        &db,
        &mut fake(fixture()),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    let mut client = Fake {
        calls: vec![],
        replies: VecDeque::from([
            response(json!([{"ProductId":"fixture-product"}])),
            response(fixture()),
        ]),
    };
    let p = sync(
        &db,
        &mut client,
        Refresh::Individual,
        Some("fixture-product".into()),
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!(p.fetched, 1);
    assert!(!client.calls.contains(&BROWSE.into()));
    let p = sync(
        &db,
        &mut fake(fixture()),
        Refresh::Full,
        None,
        &cancel,
        |p| {
            if p.status == "syncing" {
                cancel.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert_eq!(p.status, "cancelled");
    assert_eq!(count(&db, "provider_products"), 1);
}
#[test]
fn schema_upgrade_and_backups_preserve_inventory_and_provider_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("collection.sqlite3");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(include_str!("../../migrations/001.sql"))
        .unwrap();
    connection
        .execute(
            "INSERT INTO identities(identity_key,data) VALUES('fixture','{}')",
            [],
        )
        .unwrap();
    crate::store::initialize(&connection).unwrap();
    let previous = Connection::open(path.with_extension("pre-v2.sqlite3")).unwrap();
    assert_eq!(
        previous
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM identities", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    let db = Mutex::new(connection);
    sync(
        &db,
        &mut fake(fixture()),
        Refresh::Full,
        None,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let backup = crate::store::backup(&db.lock().unwrap(), dir.path()).unwrap();
    let restored = Connection::open(backup).unwrap();
    crate::store::initialize(&restored).unwrap();
    assert_eq!(
        restored
            .query_row("SELECT count(*) FROM provider_product_odds", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        restored
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
}
#[test]
fn fixture_is_small_public_structure_with_no_authentication_data() {
    let raw = include_str!("fixtures/product.json");
    assert!(raw.len() < MAX_BODY);
    for forbidden in [
        "password",
        "cookie",
        "authorization",
        "token",
        "email",
        "username",
    ] {
        assert!(!raw.to_lowercase().contains(forbidden));
    }
}
#[test]
fn old_parser_cache_refreshes_without_duplicate_prices_or_lost_evidence() {
    let db = db();
    let cancel = AtomicBool::new(false);
    let mut source = fixture();
    source["success"]["Metadata"][1]["Content"] = json!("<p>© Example. All rights reserved.</p><p>Odds per pack: Base (1:1), Mystery parallel (Varied #’ing)</p>");
    let run = sync(
        &db,
        &mut fake(source.clone()),
        Refresh::Full,
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!((run.odds_parsed, run.odds_review, run.odds_text), (1, 1, 2));
    {
        let db = db.lock().unwrap();
        db.execute("UPDATE provider_product_snapshots SET normalized=json_remove(normalized,'$.odds_parser_version')",[]).unwrap();
    }
    let mut client = fake(source);
    let run = sync(&db, &mut client, Refresh::Stale, None, &cancel, |_| {}).unwrap();
    assert_eq!(run.cached, 0);
    assert_eq!(run.fetched, 1);
    assert_eq!(count(&db, "provider_product_snapshots"), 2);
    assert_eq!(count(&db, "provider_product_prices"), 2);
    assert_eq!(count(&db, "provider_product_odds_raw"), 2);
    assert!(persistence::fresh(&db, "fixture-product").unwrap());
    let mut client = fake(fixture());
    let run = sync(&db, &mut client, Refresh::Stale, None, &cancel, |_| {}).unwrap();
    assert_eq!(run.cached, 1);
    assert_eq!(client.calls, vec![BROWSE]);
}
#[test]
#[ignore = "Explicit manual public HTTP observation; never run in CI"]
fn live_public_catalog_observation() {
    let mut client = http::PublicStoreClient::new("HockeyCardCompanion/validation").unwrap();
    let db = db();
    let result = sync(
        &db,
        &mut client,
        Refresh::Full,
        None,
        &AtomicBool::new(false),
        |p| {
            if p.processed % 10 == 0 {
                println!(
                    "Public catalog: {} discovered, {} fetched, {} errors",
                    p.discovered, p.fetched, p.errors
                );
            }
        },
    )
    .unwrap();
    println!(
        "Public catalog result: {}",
        serde_json::to_string(&result).unwrap()
    );
    if result.errors > 0 {
        println!(
            "Errors: {}",
            catalog(&db.lock().unwrap()).unwrap()["errors"]
        );
    }
    assert_eq!(result.status, "complete");
    assert!(result.fetched > 0);
}
