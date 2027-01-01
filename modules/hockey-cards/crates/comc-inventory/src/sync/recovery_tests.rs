use super::*;
use crate::search::SearchStore;

const URL: &str =
    "https://www.comc.com/Cards/Hockey/2023-24/Upper_Deck_-_Base/1/Connor_McDavid/123";

fn page() -> MarketView {
    serde_json::from_value(serde_json::json!({
        "capturedAt":"2026-12-25T01:00:00Z",
        "cards":[{"title":"Connor McDavid","sourceUrl":URL,"askingCents":500,"format":"fixedPrice"}]
    }))
    .unwrap()
}

fn discover(sync: &ComcSync, market: Option<MarketView>) {
    sync.start_or_resume(SalesScope::MarketOnly).unwrap();
    let SyncStep::Search { branch_id, .. } = sync.next().unwrap() else {
        panic!()
    };
    sync.save_search_page(branch_id, 1, market, false, vec![])
        .unwrap();
}

#[test]
fn exhausted_discovery_gets_only_one_later_broad_check() {
    let db_file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(db_file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    discover(&sync, Some(page()));
    assert!(matches!(sync.next().unwrap(), SyncStep::Sales { .. }));
    sync.skip_unavailable_sales("123", URL, SalesSkipReason::FetchTimedOut)
        .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    sync.initialize().unwrap();
    discover(&sync, None);
    assert!(matches!(sync.next().unwrap(), SyncStep::Sales { id, .. } if id == "123"));
    sync.skip_unavailable_sales("123", URL, SalesSkipReason::FetchTimedOut)
        .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    discover(&sync, None);
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
}

#[test]
fn saved_fixed_copy_survives_matching_auction() {
    let db_file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(db_file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    discover(&sync, Some(page()));
    let criteria = SearchCriteria {
        year: Some(2023),
        auction: true,
        buy_now: true,
        ..Default::default()
    };
    index.connection().unwrap().execute(
        "INSERT INTO comc_sync_search_auction_results(search_key,listing_url,catalog_id,source_url,title,bid_cents,observed_at)
         VALUES(?1,'https://www.comc.com/Promotions/eBay_Auction/seller/eBay_Auction/456','123',?2,'Connor McDavid',250,CURRENT_TIMESTAMP)",
         params![criteria.branches().unwrap()[0].key,URL]).unwrap();
    let rows = SearchStore(&index).results(&criteria, 0).unwrap().rows;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| row.asking_cents == Some(500)));
    assert!(rows.iter().any(|row| row.asking_cents == Some(250)));
}

#[test]
fn backlog_is_bounded_and_only_added_to_broad_scans() {
    let db_file = tempfile::NamedTempFile::new().unwrap();
    let index = CatalogIndex::new(db_file.path().to_owned());
    let sync = ComcSync(&index);
    sync.initialize().unwrap();
    let db = index.connection().unwrap();
    for id in 100..125 {
        db.execute(
            "INSERT INTO comc_sync_timeout_revisit VALUES (?1,?2,0)",
            params![id.to_string(), URL.replace("123", &id.to_string())],
        )
        .unwrap();
    }
    let criteria = SearchCriteria {
        year: Some(2023),
        ..Default::default()
    };
    let search = PlannedSearch {
        branch: criteria.branches().unwrap().remove(0),
        label: "Targeted".into(),
        targeted: true,
    };
    sync.start_job_with_searches(
        SalesScope::MarketOnly,
        vec![search],
        ScanOptions::default(),
        0,
    )
    .unwrap();
    let SyncStep::Search { branch_id, .. } = sync.next().unwrap() else {
        panic!()
    };
    sync.save_search_page(branch_id, 1, None, false, vec![])
        .unwrap();
    assert!(matches!(sync.next().unwrap(), SyncStep::Finished));
    sync.finish_job().unwrap();
    discover(&sync, None);
    assert!(matches!(sync.next().unwrap(), SyncStep::Sales { .. }));
    assert_eq!(sync.progress().unwrap().sales_pending, 20);
}
