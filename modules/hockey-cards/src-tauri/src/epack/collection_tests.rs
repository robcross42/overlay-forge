use super::*;
use std::collections::VecDeque;
fn card(id: &str, owned: u64) -> Value {
    json!({"TemplateId":id,"DisplayName":"Synthetic Player","DisplayDetails":"Synthetic Hockey Base","FrontImage":"https://img.comc.com/upperdeck/fixture.jpg","BackImage":"https://img.comc.com/upperdeck-back/fixture.jpg","CardTemplate":{"CardTemplateID":id,"Owned":owned,"PlayerName":"Synthetic Player","InsertName":"Base","CardNumber":"10","Team":"Synthetic Team"}})
}
fn page(number: u32, pages: u32, total: u32, cards: Vec<Value>) -> Value {
    json!({"Page":number,"Pages":pages,"TotalItems":total,"ResultCount":cards.len(),"DisplayCards":cards,"Owner":{"UserName":"fixture"},"Filters":FILTERS})
}
struct Fake(VecDeque<Result<Value>>);
impl Client for Fake {
    fn page(&mut self, _: u32) -> Result<Value> {
        self.0.pop_front().unwrap_or_else(|| Err(schema()))
    }
}
fn fake(pages: Vec<Value>) -> Fake {
    Fake(pages.into_iter().map(Ok).collect())
}
fn db() -> Mutex<Connection> {
    let db = Connection::open_in_memory().unwrap();
    crate::store::initialize(&db).unwrap();
    Mutex::new(db)
}
fn scan(db: &Mutex<Connection>, pages: Vec<Value>) -> Result<Progress> {
    sync(
        db,
        &mut fake(pages),
        &account_key("fixture"),
        &AtomicBool::new(false),
        |_| {},
    )
}
fn count(db: &Mutex<Connection>, table: &str) -> u64 {
    db.lock()
        .unwrap()
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}
#[test]
fn normalizes_images_quantity_and_restricts_raw_evidence() {
    let mut value = card("a", 3);
    value["FrontImage"] = json!("https://img.comc.com/upperdeck/primary.jpg?w=170");
    value["CardTemplate"]["Image"] = json!({"Front":"https://img.comc.com/upperdeck/fallback.jpg","Back":"https://img.comc.com/upperdeck-back/fallback.jpg"});
    value["BackImage"] = Value::Null;
    value["Token"] = json!("synthetic-secret-must-not-persist");
    value["Action"] = json!({"Token":"synthetic-secret-must-not-persist"});
    value["CardTemplate"]["Authorization"] = json!("synthetic-secret-must-not-persist");
    let c = normalize(&value).unwrap();
    assert_eq!(c.owned, 3);
    assert_eq!(
        c.front_image_url.as_deref(),
        Some("https://img.comc.com/upperdeck/primary.jpg")
    );
    assert_eq!(
        c.back_image_url.as_deref(),
        Some("https://img.comc.com/upperdeck-back/fallback.jpg")
    );
    assert!(!serde_json::to_string(&c)
        .unwrap()
        .contains("synthetic-secret"));
    value["FrontImage"] = json!("https://untrusted.invalid/image.jpg?token=secret");
    value["CardTemplate"]["Image"] = Value::Null;
    let c = normalize(&value).unwrap();
    assert!(c.front_image_url.is_none() && c.back_image_url.is_none() && c.image_warning);
    value["CardTemplate"]["Owned"] = json!(-1);
    assert!(normalize(&value).is_err());
}
#[test]
fn full_scan_upserts_history_and_marks_missing_only_after_success() {
    let db = db();
    let pages = vec![
        page(1, 2, 2, vec![card("a", 1)]),
        page(2, 2, 2, vec![card("b", 2)]),
    ];
    assert_eq!(scan(&db, pages.clone()).unwrap().inserted, 2);
    db.lock()
        .unwrap()
        .execute(
            "UPDATE collection_cards SET first_seen_at='2001-01-01' WHERE template_id='a'",
            [],
        )
        .unwrap();
    let first: String = db
        .lock()
        .unwrap()
        .query_row(
            "SELECT first_seen_at FROM collection_cards WHERE template_id='a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(scan(&db, pages).unwrap().updated, 0);
    assert_eq!(count(&db, "collection_card_history"), 2);
    let p = scan(&db, vec![page(1, 1, 1, vec![card("a", 4)])]).unwrap();
    assert_eq!((p.updated, p.removed_or_missing), (1, 1));
    assert_eq!(count(&db, "collection_cards"), 2);
    let snapshot = snapshot(&db.lock().unwrap(), None, "", 0).unwrap();
    assert_eq!(snapshot["cards"][0]["owned"], 4);
    assert_eq!(snapshot["cards"][0]["first_seen_at"], first);
    let mut client = Fake(VecDeque::from([
        Ok(page(1, 2, 2, vec![card("a", 9)])),
        Err(Error::new("rate_limited", "Retry later")),
    ]));
    assert!(sync(
        &db,
        &mut client,
        &account_key("fixture"),
        &AtomicBool::new(false),
        |_| {}
    )
    .is_err());
    assert_eq!(count(&db, "collection_card_history"), 3);
    assert_eq!(
        super::snapshot(&db.lock().unwrap(), None, "", 0).unwrap()["cards"][0]["owned"],
        4
    );
    let cancel = AtomicBool::new(true);
    assert!(sync(
        &db,
        &mut fake(vec![]),
        &account_key("fixture"),
        &cancel,
        |_| {}
    )
    .is_err());
    assert_eq!(count(&db, "collection_cards"), 2);
}
#[test]
fn rejects_missing_payload_repeated_pages_mismatch_and_conflicting_duplicates() {
    let db = db();
    assert!(scan(&db, vec![json!({"Owner":{"UserName":"fixture"}})]).is_err());
    assert!(scan(
        &db,
        vec![
            page(1, 2, 2, vec![card("a", 1)]),
            page(2, 2, 2, vec![card("a", 1)])
        ]
    )
    .is_err());
    assert!(scan(&db, vec![page(2, 2, 1, vec![card("a", 1)])]).is_err());
    let mut wrong = page(1, 1, 1, vec![card("a", 1)]);
    wrong["Owner"]["UserName"] = json!("someone-else");
    assert!(scan(&db, vec![wrong]).is_err());
    assert!(scan(&db, vec![page(1, 1, 1, vec![card("a", 1), card("a", 2)])]).is_err());
    assert_eq!(count(&db, "collection_cards"), 0);
    assert_eq!(
        scan(&db, vec![page(1, 1, 1, vec![card("a", 1), card("a", 1)])])
            .unwrap()
            .templates,
        1
    );
    assert_eq!(
        scan(&db, vec![page(1, 0, 0, vec![])])
            .unwrap()
            .removed_or_missing,
        1
    );
}
#[test]
fn absent_pagination_metadata_uses_partial_or_empty_page_and_retains_account_scope() {
    let db = db();
    let rows = (0..30)
        .map(|i| card(&format!("id-{i}"), 1))
        .collect::<Vec<_>>();
    let first = json!({"Owner":{"UserName":"fixture"},"DisplayCards":rows});
    let empty = json!({"Owner":{"UserName":"fixture"},"DisplayCards":[]});
    assert_eq!(scan(&db, vec![first, empty]).unwrap().templates, 30);
    assert_eq!(
        snapshot(&db.lock().unwrap(), Some(&account_key("another")), "", 0).unwrap()["total"],
        0
    );
    for status in [401, 403, 429, 500, 302] {
        assert!(http_status(status).is_err());
    }
}
#[test]
fn v4_migration_and_backup_restore_keep_existing_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.sqlite3");
    let db = Connection::open(&path).unwrap();
    for sql in [
        include_str!("../../migrations/001.sql"),
        include_str!("../../migrations/002.sql"),
        include_str!("../../migrations/003.sql"),
    ] {
        db.execute_batch(sql).unwrap();
    }
    db.execute(
        "INSERT INTO identities(identity_key,data) VALUES('fixture','{}')",
        [],
    )
    .unwrap();
    crate::store::initialize(&db).unwrap();
    let before = Connection::open(path.with_extension("pre-v4.sqlite3")).unwrap();
    assert_eq!(
        before
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM identities", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        1
    );
    let db = Mutex::new(db);
    scan(&db, vec![page(1, 1, 1, vec![card("a", 2)])]).unwrap();
    let target = dir.path().join("backup.sqlite3");
    db.lock()
        .unwrap()
        .backup(rusqlite::DatabaseName::Main, &target, None)
        .unwrap();
    let restored = Connection::open(target).unwrap();
    assert_eq!(snapshot(&restored, None, "", 0).unwrap()["total"], 1);
    assert_eq!(
        restored
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    crate::store::initialize(&restored).unwrap();
}
#[test]
#[ignore = "Opt-in local capture observation; never replay credentials or write private fixture data"]
fn captured_collection_observation() {
    let path = std::env::var("HCC_EPACK_COLLECTION_HAR").expect("Set the local capture path");
    let bytes = zeroize::Zeroizing::new(std::fs::read(path).unwrap());
    let har: Value = serde_json::from_slice(&bytes).unwrap();
    let mut pages = BTreeMap::new();
    let mut account = None;
    for entry in har["log"]["entries"].as_array().unwrap() {
        let Some(url) = entry["request"]["url"].as_str() else {
            continue;
        };
        let Ok(url) = reqwest::Url::parse(url) else {
            continue;
        };
        if url.path() != "/api/Collection/ViewCards" {
            continue;
        }
        let Some(body) = entry["response"]["content"]["text"].as_str() else {
            continue;
        };
        let value: Value = serde_json::from_str(body).unwrap();
        account = Some(account_key(value["Owner"]["UserName"].as_str().unwrap()));
        pages.insert(value["Page"].as_u64().unwrap(), value);
    }
    let db = db();
    let key = account.unwrap();
    let result = sync(
        &db,
        &mut fake(pages.into_values().collect()),
        &key,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    println!(
        "Captured collection observation: {} pages, {} templates, {} image URLs; in-memory DB only",
        result.pages_fetched, result.templates, result.image_urls_discovered
    );
}

#[test]
#[ignore = "Explicit read-only live-account observation using current saved credentials; never HAR replay or CI"]
fn live_saved_collection_observation() {
    let path = std::env::var("HCC_EPACK_VALIDATION_DB").expect("Provide current app database path");
    let private_db =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let credentials =
        crate::epack::credentials::load(&private_db).expect("Saved credentials unavailable");
    let mut session = crate::epack::auth::Session::new().unwrap();
    session
        .login(&credentials, || {
            Err(Error::new(
                "two_factor",
                "Interactive two-factor validation is required.",
            ))
        })
        .expect("Live login did not complete");
    let key = session.account_key().unwrap().to_owned();
    let db = db();
    let result = sync(&db, &mut session, &key, &AtomicBool::new(false), |_| {})
        .expect("Live collection sync failed");
    let snapshot = snapshot(&db.lock().unwrap(), Some(&key), "", 0).unwrap();
    let mut images = 0;
    if let Some(card) = snapshot["cards"].as_array().unwrap().first() {
        let mut client = crate::epack::images::ImageClient::new().unwrap();
        for side in ["front", "back"] {
            if !card[format!("{side}_image_url")].is_null() {
                crate::epack::images::load(
                    &db,
                    &mut client,
                    &key,
                    card["template_id"].as_str().unwrap(),
                    side,
                    true,
                )
                .expect("Live image fetch failed");
                images += 1;
            }
        }
    }
    println!("Live collection observation: {} pages, {} templates, {} image URLs; {} front/back images fetched; in-memory DB only",result.pages_fetched,result.templates,result.image_urls_discovered,images);
}
