use super::*;
use crate::market::MarketView;
use serde_json::json;

fn listing(id: u32, player: &str, cents: i64, condition: &str) -> Value {
    json!({
        "title":format!("{player} · 2015-16 Upper Deck - [Base] #1"),
        "sourceUrl":format!("https://www.comc.com/Cards/Hockey/2015-16/Upper_Deck_-_Base/1/{}/{id}{condition}", player.replace(' ',"_").replace(',',"")),
        "askingCents":cents,"format":"fixedPrice"
    })
}

fn page(sync: &ComcSync, cards: Vec<Value>) -> MarketView {
    let now: String = sync
        .0
        .connection()
        .unwrap()
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |r| {
            r.get(0)
        })
        .unwrap();
    serde_json::from_value(json!({"capturedAt":now,"cards":cards})).unwrap()
}

fn empty() -> SalesCheck {
    SalesCheck {
        observation: None,
        head: None,
        unchanged: false,
        incremental: false,
        no_sales: true,
        limited: false,
        latest_sale: None,
        price_deferral_reason: None,
        sales_activity: None,
        activity_deferral_reason: None,
    }
}

#[test]
fn only_eligible_conditions_are_queued_and_resume_independently() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    let store = WatchStore(&index);
    let players = "Connor McDavid, Sidney Crosby";
    let raw = listing(123, players, 500, "");
    let graded = listing(123, players, 500, "/Graded/PSA/10");
    sync.start_or_resume(SalesScope::Watchlist).unwrap();
    sync.save_market_page(
        1,
        Some(page(
            &sync,
            vec![
                raw.clone(),
                graded.clone(),
                listing(124, "Other Player", 500, ""),
                listing(125, "Connor McDavid", 551, ""),
            ],
        )),
        true,
    )
    .unwrap();
    sync.save_market_page(2, Some(page(&sync, vec![raw.clone()])), false)
        .unwrap();
    assert!(matches!(sync.next().unwrap(),SyncStep::Sales{url,..} if url==raw["sourceUrl"]));
    assert_eq!(sync.progress().unwrap().sales_pending, 2);
    sync.save_sales("123", raw["sourceUrl"].as_str().unwrap(), empty())
        .unwrap();
    sync.initialize().unwrap();
    sync.save_sales("123", raw["sourceUrl"].as_str().unwrap(), empty())
        .unwrap();
    assert!(matches!(sync.next().unwrap(),SyncStep::Sales{url,..} if url==graded["sourceUrl"]));
    sync.skip_unavailable_sales(
        "123",
        graded["sourceUrl"].as_str().unwrap(),
        SalesSkipReason::NotFound,
    )
    .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    let results = store
        .execute(Request::Results { discovery: false })
        .unwrap();
    assert_eq!(results["summary"]["queried"], 4);
    assert_eq!(results["summary"]["eligible"], 2);
    assert_eq!(results["summary"]["checked"], 1);
    assert_eq!(results["summary"]["skipped"], 1);
    assert_eq!(results["rows"][0]["matches"].as_array().unwrap().len(), 2);
    assert_eq!(results["rows"][0]["score"]["fresh"], true);
    assert_eq!(results["rows"][1]["score"]["fresh"], false);
    for (price, reused) in [(500, true), (475, false), (475, true)] {
        sync.start_or_resume(SalesScope::Watchlist).unwrap();
        sync.save_market_page(
            1,
            Some(page(&sync, vec![listing(123, players, price, "")])),
            false,
        )
        .unwrap();
        if !reused {
            assert!(
                matches!(sync.next().unwrap(),SyncStep::Sales{url,..} if url==raw["sourceUrl"])
            );
            sync.save_sales("123", raw["sourceUrl"].as_str().unwrap(), empty())
                .unwrap();
        }
        assert!(matches!(sync.next().unwrap(),SyncStep::Sales{url,..} if url==graded["sourceUrl"]));
        sync.save_sales("123", graded["sourceUrl"].as_str().unwrap(), empty())
            .unwrap();
        assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
        let results = store
            .execute(Request::Results { discovery: false })
            .unwrap();
        assert_eq!(results["summary"]["reused"], usize::from(reused));
        if !reused {
            assert_eq!(results["rows"][0]["score"]["priceChangeCents"], -25);
        }
        // Expire just the graded read for the following scan.
        index.connection().unwrap().execute("UPDATE comc_player_reads SET checked_at=datetime('now','-25 hours') WHERE source_url LIKE '%/Graded/%'",[]).unwrap();
    }
}

#[test]
fn schedules_and_discovery_are_opt_in_and_bounded() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    let store = WatchStore(&index);
    assert!(sync.scheduled_scope(u64::MAX).unwrap().is_none());
    assert!(sync.start_or_resume(SalesScope::Discovery).is_err());
    let mut config = WatchConfig::default();
    config.discovery_enabled = true;
    config.discovery_hours = Some(24);
    config.discovery_limit = 1;
    let saved = store.execute(Request::Save { config }).unwrap();
    assert_eq!(store.execute(Request::Load).unwrap(), saved);
    assert!(sync.scheduled_scope(0).unwrap().is_none());
    assert!(matches!(
        sync.scheduled_scope(u64::MAX).unwrap(),
        Some(SalesScope::Discovery)
    ));
    sync.start_or_resume(SalesScope::Discovery).unwrap();
    assert_eq!(sync.progress().unwrap().page_limit, 1);
    sync.save_market_page(
        1,
        Some(page(
            &sync,
            vec![
                listing(111, "New Player", 300, ""),
                listing(222, "Other Player", 300, ""),
            ],
        )),
        true,
    )
    .unwrap();
    assert!(matches!(sync.next().unwrap(),SyncStep::Sales{id,..} if id=="111"));
    sync.save_sales(
        "111",
        listing(111, "New Player", 300, "")["sourceUrl"]
            .as_str()
            .unwrap(),
        empty(),
    )
    .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    assert_eq!(
        store.execute(Request::Results { discovery: true }).unwrap()["summary"]["queried"],
        1
    );
    assert_eq!(
        store
            .execute(Request::Results { discovery: false })
            .unwrap()["summary"]["queried"],
        0
    );
    assert_eq!(store.execute(Request::Load).unwrap(), saved);
}

#[test]
fn older_indexed_cards_use_the_saved_policy_and_newest_exact_evidence() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    let db = index.connection().unwrap();
    let card = listing(789, "Sidney Crosby", 500, "");
    let url = card["sourceUrl"].as_str().unwrap();
    db.execute(
        "INSERT INTO comc_sync_market(source_url,catalog_id,card,observed_at)
        VALUES (?1,'789',?2,datetime('now','-4 days'))",
        params![url, card.to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO comc_player_reads VALUES(?1,500,datetime('now','-2 days'))",
        [url],
    )
    .unwrap();
    db.execute(
        "INSERT INTO comc_sync_sales_activity(source_url,catalog_id,checked_at,evidence,raw_only)
        VALUES (?1,'789',CURRENT_TIMESTAMP,'{}',1)",
        [url],
    )
    .unwrap();
    sync.start_or_resume(SalesScope::Watchlist).unwrap();
    let store = WatchStore(&index);
    let mut config = WatchConfig::default();
    config.players.clear();
    store.execute(Request::Save { config }).unwrap();
    sync.save_market_page(
        1,
        Some(page(&sync, vec![listing(777, "Other Player", 500, "")])),
        false,
    )
    .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    let results = store
        .execute(Request::Results { discovery: false })
        .unwrap();
    assert_eq!(results["summary"]["reused"], 1);
    assert_eq!(results["rows"][0]["card"]["sourceUrl"], url);
    assert_eq!(results["rows"][0]["score"]["fresh"], false);
    assert!(sync.start_or_resume(SalesScope::Watchlist).is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM comc_sync_market", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
}
