use crate::{pricing, store};
use rusqlite::Connection;
use std::sync::atomic::AtomicBool;
fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    store::initialize(&db).unwrap();
    db
}
fn position() -> store::Position {
    store::Position {
        card: store::Card {
            player: "Test Player".into(),
            season: "2025-26".into(),
            set_name: "Test Set".into(),
            card_number: "1".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
fn count(db: &Connection, table: &str) -> i64 {
    db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
fn observation(db: &Connection, id: i64, amount: i64, currency: &str, kind: &str) {
    let date: String = db
        .query_row("SELECT date('now')", [], |r| r.get(0))
        .unwrap();
    store::observation(
        db,
        id,
        pricing::Observation {
            amount,
            currency: currency.into(),
            kind: kind.into(),
            provider: "ebay".into(),
            reference: "Synthetic test evidence".into(),
            observed_on: date,
            exact_match: true,
        },
    )
    .unwrap();
}
#[test]
#[cfg(windows)]
fn delete_pii_clears_saved_login_and_session_but_keeps_collection() {
    let mut connection = db();
    store::save(&mut connection, &position(), None).unwrap();
    let credentials = crate::epack::auth::Credentials::new(
        "fixture@example.test".into(),
        "fixture-password".into(),
    )
    .unwrap();
    crate::epack::credentials::save(&connection, &credentials).unwrap();
    let state = crate::AppState {
        db: std::sync::Mutex::new(connection),
        cancel: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        epack_busy: AtomicBool::new(false),
        epack_cancel: AtomicBool::new(false),
        collection_busy: AtomicBool::new(false),
        collection_cancel: AtomicBool::new(false),
        image_busy: AtomicBool::new(false),
        image_cancel: AtomicBool::new(false),
        epack_session: std::sync::Mutex::new(Some(crate::epack::auth::Session::new().unwrap())),
    };
    let guard = state.epack_session.lock().unwrap();
    assert!(crate::delete_account_pii(&state).is_err());
    drop(guard);
    let status = crate::delete_account_pii(&state).unwrap();
    assert!(!status.authenticated && !status.saved_credentials);
    assert!(state.epack_session.lock().unwrap().is_none());
    let db = state.db.lock().unwrap();
    assert_eq!(count(&db, "positions"), 1);
    assert_eq!(count(&db, "account_credentials"), 0);
}
#[test]
fn credential_migration_backs_up_v2_and_preserves_inventory() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.sqlite3");
    let mut db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../migrations/001.sql"))
        .unwrap();
    db.execute_batch(include_str!("../migrations/002.sql"))
        .unwrap();
    store::save(&mut db, &position(), None).unwrap();
    store::initialize(&db).unwrap();
    assert_eq!(count(&db, "positions"), 1);
    assert_eq!(count(&db, "account_credentials"), 0);
    let backup_path = path.with_extension("pre-v3.sqlite3");
    let before = std::fs::read(&backup_path).unwrap();
    let backup = Connection::open(&backup_path).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(count(&backup, "positions"), 1);
    store::initialize(&db).unwrap();
    assert_eq!(std::fs::read(&backup_path).unwrap(), before);
    // A pre-existing backup must never be overwritten during a v2 retry.
    db.execute_batch("DROP TABLE account_credentials; PRAGMA user_version=2;")
        .unwrap();
    assert!(store::initialize(&db).is_err());
    assert_eq!(std::fs::read(&backup_path).unwrap(), before);
}
#[test]
fn migrations_are_repeatable_and_future_versions_rejected() {
    let db = db();
    store::initialize(&db).unwrap();
    assert_eq!(count(&db, "positions"), 0);
    db.execute_batch("PRAGMA user_version=99;").unwrap();
    assert!(store::initialize(&db).is_err());
}
#[test]
fn identity_normalization_keeps_positions_separate() {
    let mut db = db();
    let mut p = position();
    store::save(&mut db, &p, None).unwrap();
    p.card.player = "  test   PLAYER ".into();
    store::save(&mut db, &p, None).unwrap();
    assert_eq!(count(&db, "identities"), 1);
    assert_eq!(count(&db, "positions"), 2);
    p.card.parallel = "Gold".into();
    store::save(&mut db, &p, None).unwrap();
    assert_eq!(count(&db, "identities"), 2);
}
#[test]
fn invalid_owned_positions_are_rejected() {
    let mut p = position();
    p.quantity = 0;
    assert!(store::validate(&p).is_err());
    p.quantity = 2;
    p.serial = Some(2);
    p.card.print_run = Some(99);
    assert!(store::validate(&p).is_err());
    p.quantity = 1;
    p.serial = Some(100);
    assert!(store::validate(&p).is_err());
    p.serial = None;
    p.grade = "10".into();
    assert!(store::validate(&p).is_err());
}
const CSV:&str="source_id,player,season,set_name,card_number,quantity,team,parallel\na,Test Player,2025-26,Test Set,1,2,Team,Gold\n";
#[test]
fn imports_are_idempotent_and_preserve_manual_changes() {
    let mut db = db();
    assert_eq!(
        store::preview(&db, CSV, "upper_deck_epack")
            .unwrap()
            .existing,
        0
    );
    store::import(&mut db, CSV, "upper_deck_epack").unwrap();
    let v = store::snapshot(&db, "", "", 0).unwrap();
    let id = v["items"][0]["id"].as_i64().unwrap();
    let mut p: store::Position = serde_json::from_value(v["items"][0]["data"].clone()).unwrap();
    p.location = "comc".into();
    store::save(&mut db, &p, Some(id)).unwrap();
    let result = store::import(&mut db, CSV, "upper_deck_epack").unwrap();
    assert_eq!(result["skipped"], 1);
    assert_eq!(count(&db, "positions"), 1);
    assert_eq!(store::snapshot(&db, "", "comc", 0).unwrap()["total"], 1);
    assert_eq!(count(&db, "ownership_history"), 2);
}
#[test]
fn malformed_batch_does_not_partially_import() {
    let mut db = db();
    let bad = format!("{CSV}b,Other,2025-26,Set,2,0,Team,\n");
    assert!(store::import(&mut db, &bad, "csv").is_err());
    assert_eq!(count(&db, "positions"), 0);
    assert!(store::preview(&db, &format!("{CSV}a,Other,2025-26,Set,2,1,Team,\n"), "csv").is_err());
}
#[test]
fn quoted_csv_and_bom_work() {
    let db = db();
    let csv="\u{feff}source_id,player,season,set_name,card_number,quantity\na,\"Player A, Player B\",2025,Set,1,1\n";
    assert_eq!(
        store::preview(&db, csv, "csv").unwrap().candidates[0]
            .card
            .player,
        "Player A, Player B"
    );
}
#[test]
fn prices_preserve_history_exclude_asks_and_do_not_mix_currencies() {
    let mut db = db();
    let id = store::save(&mut db, &position(), None).unwrap();
    observation(&db, id, 100, "CAD", "sold");
    observation(&db, id, 300, "CAD", "sold");
    observation(&db, id, 99999, "CAD", "asking");
    observation(&db, id, 50000, "USD", "sold");
    let cancel = AtomicBool::new(false);
    pricing::refresh(&mut db, &cancel, |_, _| {}).unwrap();
    pricing::refresh(&mut db, &cancel, |_, _| {}).unwrap();
    assert_eq!(count(&db, "estimates"), 2);
    let data = store::snapshot(&db, "", "", 0).unwrap();
    assert_eq!(data["items"][0]["amount"], 200);
    assert_eq!(data["items"][0]["currency"], "CAD");
    store::override_value(&db, id, 500, "USD").unwrap();
    pricing::refresh(&mut db, &cancel, |_, _| {}).unwrap();
    assert_eq!(
        store::snapshot(&db, "", "", 0).unwrap()["items"][0]["amount"],
        500
    );
}
#[test]
fn exclusion_invalidates_derived_estimates_and_identity_corrections_clear_matches() {
    let mut db = db();
    let mut p = position();
    let id = store::save(&mut db, &p, None).unwrap();
    observation(&db, id, 100, "CAD", "sold");
    pricing::refresh(&mut db, &AtomicBool::new(false), |_, _| {}).unwrap();
    store::invalidate(&mut db, "observation", 1).unwrap();
    assert!(store::snapshot(&db, "", "", 0).unwrap()["items"][0]["amount"].is_null());
    store::override_value(&db, id, 200, "CAD").unwrap();
    p.card.parallel = "Gold".into();
    store::save(&mut db, &p, Some(id)).unwrap();
    assert!(store::snapshot(&db, "", "", 0).unwrap()["items"][0]["amount"].is_null());
}
#[test]
fn cancelled_and_partial_refreshes_are_visible() {
    let mut db = db();
    let id = store::save(&mut db, &position(), None).unwrap();
    store::save(&mut db, &position(), None).unwrap();
    observation(&db, id, 100, "CAD", "sold");
    let result = pricing::refresh(&mut db, &AtomicBool::new(false), |_, _| {}).unwrap();
    assert_eq!(result["updated"], 1);
    assert_eq!(result["missing_evidence"], 1);
    let result = pricing::refresh(&mut db, &AtomicBool::new(true), |_, _| {}).unwrap();
    assert_eq!(result["processed"], 0);
    assert_eq!(result["cancelled"], true);
    assert_eq!(count(&db, "price_runs"), 2);
    assert!(pricing::statuses().iter().all(|p| p["available"] == false));
}
#[test]
fn sold_proceeds_do_not_inflate_inventory() {
    let mut db = db();
    let mut p = position();
    p.quantity = 3;
    let id = store::save(&mut db, &p, None).unwrap();
    store::override_value(&db, id, 100, "CAD").unwrap();
    assert_eq!(
        store::snapshot(&db, "", "", 0).unwrap()["totals"][0]["amount"],
        300
    );
    p.status = "sold".into();
    p.sale_amount = Some(250);
    store::save(&mut db, &p, Some(id)).unwrap();
    let data = store::snapshot(&db, "", "", 0).unwrap();
    assert!(data["totals"].as_array().unwrap().is_empty());
    assert_eq!(data["proceeds"][0]["amount"], 250);
}
#[test]
fn backup_restores_inventory_and_history() {
    let mut db = db();
    store::save(&mut db, &position(), None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = store::backup(&db, dir.path()).unwrap();
    let restored = Connection::open(file).unwrap();
    store::initialize(&restored).unwrap();
    assert_eq!(count(&restored, "positions"), 1);
    assert_eq!(count(&restored, "ownership_history"), 1);
    assert_eq!(
        restored
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
}
#[test]
fn money_and_observation_dates_are_validated() {
    assert!(store::money(-1, "CAD").is_err());
    assert!(store::money(1, "EUR").is_err());
    let mut db = db();
    let id = store::save(&mut db, &position(), None).unwrap();
    for date in ["2026-02-30", "2099-01-01", "yesterday"] {
        assert!(store::observation(
            &db,
            id,
            pricing::Observation {
                amount: 1,
                currency: "CAD".into(),
                provider: "ebay".into(),
                kind: "sold".into(),
                reference: "test".into(),
                observed_on: date.into(),
                exact_match: true
            }
        )
        .is_err());
    }
}
#[test]
fn search_and_pagination_are_bounded() {
    let mut db = db();
    for n in 0..55 {
        let mut p = position();
        p.card.card_number = n.to_string();
        store::save(&mut db, &p, None).unwrap();
    }
    assert_eq!(
        store::snapshot(&db, "Test Player", "physical", 0).unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        50
    );
    assert_eq!(
        store::snapshot(&db, "Test Player", "physical", 50).unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        store::snapshot(&db, "' OR 1=1 --", "", 0).unwrap()["total"],
        0
    );
}

#[test]
fn provider_failure_preserves_inventory_and_previous_value() {
    struct Failing;
    impl pricing::PriceProvider for Failing {
        fn status(&self) -> serde_json::Value {
            serde_json::json!({"name":"fixture","available":true})
        }
        fn evidence(
            &self,
            _db: &Connection,
            _id: i64,
            _cancel: &AtomicBool,
        ) -> Result<Vec<(i64, i64, String)>, String> {
            Err("Synthetic provider timeout".into())
        }
    }
    let mut db = db();
    let id = store::save(&mut db, &position(), None).unwrap();
    store::override_value(&db, id, 400, "CAD").unwrap();
    let result =
        pricing::refresh_with(&mut db, &AtomicBool::new(false), |_, _| {}, &Failing).unwrap();
    assert_eq!(result["failures"].as_array().unwrap().len(), 1);
    assert_eq!(count(&db, "positions"), 1);
    assert_eq!(
        store::snapshot(&db, "", "", 0).unwrap()["items"][0]["amount"],
        400
    );
}
