use super::*;
use rusqlite::Connection;

fn row(id: &str, price: &str, status: &str) -> RawItem {
    RawItem {
        item_id: id.into(),
        title: "Synthetic same-title card #6/10".into(),
        status: status.into(),
        asking: price.into(),
        list: price.into(),
    }
}
fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../../migrations/010.sql"))
        .unwrap();
    db
}
fn scan(db: &mut Connection, id: &str, account: &str, rows: Vec<Item>, state: &str) {
    storage::start(db, id).unwrap();
    storage::session(
        db,
        id,
        &account_key(account).unwrap(),
        account,
        rows.len() as u32,
    )
    .unwrap();
    storage::page(db, id, 1, &rows).unwrap();
    storage::finish(db, id, state, "Synthetic fixture").unwrap();
}
#[test]
fn usd_prices_are_exact_and_blank_zero_and_other_currencies_are_distinct() {
    assert_eq!(amount("$1,234.56").unwrap(), Some(123456));
    assert_eq!(amount("USD 1.2").unwrap(), Some(120));
    assert_eq!(amount("$0.00").unwrap(), Some(0));
    assert_eq!(amount("").unwrap(), None);
    for invalid in [
        "CAD 10.00",
        "C$10.00",
        "1.234",
        "1,23.00",
        "-1",
        "NaN",
        "100000000000000000000000",
    ] {
        assert!(amount(invalid).is_err(), "{invalid}");
    }
    let item = normalize(row("1", "$0.00", "Ready to Ship"), "UTC").unwrap();
    assert_eq!(item.asking_cents, None);
    assert_eq!(item.raw_asking, "$0.00");
    let item = normalize(row("2", "$14.50", " For\u{a0}Sale "), "UTC").unwrap();
    assert_eq!(item.status, "For Sale");
    assert_eq!(item.asking_cents, Some(1450));
    assert_eq!(
        normalize(row("3", "N/A", "Not For Sale"), "UTC")
            .unwrap()
            .asking_cents,
        None
    );
}
#[test]
fn owned_item_ids_and_prices_do_not_collapse_duplicate_titles() {
    let mut db = db();
    let a = normalize(row("1", "2.00", "For Sale"), "UTC").unwrap();
    let b = normalize(row("2", "3.00", "For Sale"), "UTC").unwrap();
    scan(
        &mut db,
        "1",
        "synthetic",
        vec![a.clone(), b.clone()],
        "complete",
    );
    assert_eq!(
        storage::snapshot(&db, Some("1"), "changed", 0).unwrap()["total"],
        0
    );
    let changed = normalize(row("2", "2.25", "For Sale"), "UTC").unwrap();
    scan(
        &mut db,
        "2",
        "synthetic",
        vec![a.clone(), changed.clone()],
        "complete",
    );
    let result = storage::snapshot(&db, Some("2"), "changed", 0).unwrap();
    assert_eq!(result["total"], 1);
    assert_eq!(result["rows"][0]["item"]["item_id"], "2");
    assert_eq!(result["rows"][0]["delta_cents"], -75);
    assert_eq!(
        storage::snapshot(&db, Some("2"), "unchanged", 0).unwrap()["total"],
        1
    );
    scan(&mut db, "3", "synthetic", vec![a, changed], "complete");
    assert_eq!(
        storage::snapshot(&db, Some("3"), "changed", 0).unwrap()["total"],
        0
    );
    assert_eq!(
        storage::snapshot(&db, Some("2"), "changed", 0).unwrap()["total"],
        1
    );
}
#[test]
fn partial_missing_items_do_not_replace_a_complete_baseline_or_mean_sales() {
    let mut db = db();
    let a = normalize(row("1", "2", "For Sale"), "UTC").unwrap();
    let b = normalize(row("2", "3", "For Sale"), "UTC").unwrap();
    scan(&mut db, "1", "synthetic", vec![a.clone(), b], "complete");
    scan(&mut db, "2", "synthetic", vec![a.clone()], "partial");
    assert_eq!(
        storage::snapshot(&db, Some("2"), "no_longer_observed", 0).unwrap()["total"],
        0
    );
    assert_eq!(
        storage::snapshot(&db, Some("2"), "all", 0).unwrap()["last_complete"],
        "1"
    );
    scan(&mut db, "3", "synthetic", vec![a], "complete");
    let result = storage::snapshot(&db, Some("3"), "no_longer_observed", 0).unwrap();
    assert_eq!(result["total"], 1);
    assert_eq!(result["selected"]["baseline_id"], "1");
    assert!(!result["rows"][0].to_string().contains("sold"));
}
#[test]
fn incompatible_accounts_parser_and_coverage_create_new_baselines() {
    let mut db = db();
    let a = normalize(row("1", "2", "For Sale"), "UTC").unwrap();
    scan(&mut db, "1", "account_a", vec![a.clone()], "complete");
    scan(&mut db, "2", "account_b", vec![a.clone()], "complete");
    assert!(
        storage::snapshot(&db, Some("2"), "all", 0).unwrap()["selected"]["baseline_id"].is_null()
    );
    db.execute(
        "UPDATE comc_collection_scans SET parser_version=99,coverage='other' WHERE id='1'",
        [],
    )
    .unwrap();
    scan(&mut db, "3", "account_a", vec![a], "complete");
    assert!(
        storage::snapshot(&db, Some("3"), "all", 0).unwrap()["selected"]["baseline_id"].is_null()
    );
}
#[test]
fn status_changes_and_new_items_are_separate_from_price_changes() {
    let mut db = db();
    let a = normalize(row("1", "2", "For Sale"), "UTC").unwrap();
    scan(&mut db, "1", "synthetic", vec![a], "complete");
    let b = normalize(row("1", "2", "Not For Sale"), "UTC").unwrap();
    let c = normalize(row("2", "5", "For Sale"), "UTC").unwrap();
    scan(&mut db, "2", "synthetic", vec![b, c], "complete");
    let result = storage::snapshot(&db, Some("2"), "changed", 0).unwrap();
    assert_eq!(result["rows"][0]["status_changed"], true);
    assert_eq!(result["rows"][0]["price_changed"], false);
    assert_eq!(
        storage::snapshot(&db, Some("2"), "newly_observed", 0).unwrap()["total"],
        1
    );
}
#[test]
fn duplicate_page_insert_rolls_back_and_restart_marks_jobs_interrupted() {
    let mut db = db();
    storage::start(&db, "1").unwrap();
    let a = normalize(row("1", "2", "For Sale"), "UTC").unwrap();
    assert!(storage::page(&mut db, "1", 1, &[a.clone(), a]).is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM comc_collection_items", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    storage::interrupted(&db).unwrap();
    assert_eq!(
        storage::snapshot(&db, Some("1"), "all", 0).unwrap()["selected"]["state"],
        "interrupted"
    );
}
#[test]
fn bridge_models_and_destinations_reject_unknown_and_unexpected_inputs() {
    assert!(
        serde_json::from_value::<Page>(json!({"currency_conflict":false,"command":"shell"}))
            .is_err()
    );
    assert!(normalize(row("1<script>", "2", "For Sale"), "UTC").is_err());
    assert!(account_key("synthetic@example.test").is_err());
    for url in [
        "http://www.comc.com/Manage/Inventory",
        "https://evil.test/Manage/Inventory",
        "https://www.comc.com/Manage/Inventory?filter=for_sale",
        "https://www.comc.com/Manage/Inventory#x",
    ] {
        assert!(!inventory_url(&url.parse().unwrap()));
    }
    assert!(inventory_url(&INVENTORY.parse().unwrap()));
}

#[test]
fn migration_backup_and_restore_preserve_existing_data_and_legacy_currency() {
    let legacy = Connection::open_in_memory().unwrap();
    crate::store::initialize(&legacy).unwrap();
    legacy.execute_batch("DROP TABLE comc_collection_changes; DROP TABLE comc_collection_items; DROP TABLE comc_collection_scans; CREATE TABLE owner_fixture(value TEXT); INSERT INTO owner_fixture VALUES('synthetic-preserved'); INSERT INTO comc_products(product_id,condition,title,url,currency,amount) VALUES('1','1','Synthetic','https://www.comc.com/item/1','CAD',123); INSERT INTO comc_snapshots(product_id,condition,amount,currency) VALUES('1','1',123,'CAD'); PRAGMA user_version=9;").unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("collection.sqlite3");
    legacy
        .backup(rusqlite::DatabaseName::Main, &path, None)
        .unwrap();
    let migrated = Connection::open(&path).unwrap();
    crate::store::initialize(&migrated).unwrap();
    let backup = path.with_extension("pre-v10.sqlite3");
    let original = std::fs::read(&backup).unwrap();
    crate::store::initialize(&migrated).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    assert_eq!(
        migrated
            .query_row("SELECT currency FROM comc_snapshots", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "CAD"
    );
    let restored_path = root.path().join("restored.sqlite3");
    std::fs::copy(&backup, &restored_path).unwrap();
    let restored = Connection::open(restored_path).unwrap();
    assert_eq!(
        restored
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        9
    );
    assert_eq!(
        restored
            .query_row("SELECT value FROM owner_fixture", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "synthetic-preserved"
    );
}
