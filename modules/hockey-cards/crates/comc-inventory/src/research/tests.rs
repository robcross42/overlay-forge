use super::*;
use crate::sales::SalesObservation;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "overlay-forge-comc-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn query(rookie: Rookie, cap: usize) -> ResearchQuery {
    ResearchQuery {
        source: ResearchSource::Fixture,
        rookie,
        numbered_only: true,
        max_copies: Some(99),
        lookup_cap: cap,
        season: String::new(),
        player: String::new(),
        set: String::new(),
        condition: String::new(),
        min_asking: String::new(),
        max_asking: String::new(),
    }
}

#[test]
fn fixture_applies_strict_stacked_filters_before_lookups() {
    let mut scan = ResearchScan::plan(query(Rookie::RcOnly, 1), None).unwrap();
    assert_eq!(scan.page.excluded, 3);
    assert_eq!(scan.page.rows.len(), 2);
    let card = &scan.page.rows[0].card;
    assert_eq!(card.copies_for_sale, Some(12));
    assert_eq!(card.research.as_ref().unwrap().print_run, Some(99));
    assert_eq!(scan.page.rows[1].missing, ["Copies for sale"]);

    let dir = TestDir::new();
    let cache = dir.0.join("fixture.sqlite3");
    assert!(matches!(
        scan.collect(1, None, &cache),
        (SalesResult::NotFetched, false)
    ));
    assert!(!cache.exists());
    let (result, attempted) = scan.collect(0, None, &cache);
    assert!(attempted);
    let SalesResult::SalesReturned {
        observation,
        cached: false,
    } = result
    else {
        panic!("expected the 12-copy RC's completed sale");
    };
    assert_eq!(observation.sales.len(), 1);
    assert_eq!(
        serde_json::to_value(&observation.sales[0]).unwrap(),
        serde_json::json!({"soldOn":"2026-11-20", "priceCents":975, "currency":"USD", "itemUid":null})
    );

    let mut repeat = ResearchScan::plan(query(Rookie::RcOnly, 1), None).unwrap();
    let (result, attempted) = repeat.collect(0, None, &cache);
    assert!(!attempted);
    assert!(
        matches!(result, SalesResult::SalesReturned { observation, cached: true }
        if observation.sales.len() == 1)
    );
    assert_eq!(
        Connection::open(cache)
            .unwrap()
            .query_row::<i64, _, _>("SELECT count(*) FROM fixture_observations", [], |row| row
                .get(0),)
            .unwrap(),
        1
    );
}

#[test]
fn r_y_modes_and_exact_condition_have_distinct_lookup_outcomes() {
    let dir = TestDir::new();
    let cache = dir.0.join("fixture.sqlite3");
    let mut either = ResearchScan::plan(query(Rookie::RcOrRy, 1), None).unwrap();
    assert_eq!(either.page.excluded, 1);
    assert_eq!(either.page.rows.len(), 4);
    assert!(either.page.rows[1]
        .card
        .title
        .ends_with("Example Rookie Year"));
    assert!(matches!(
        either.collect(0, None, &cache),
        (SalesResult::SalesReturned { .. }, true)
    ));
    assert!(matches!(
        either.collect(1, None, &cache),
        (SalesResult::NotFetched, false)
    ));

    let mut ry = ResearchScan::plan(query(Rookie::RyOnly, 2), None).unwrap();
    assert_eq!(ry.page.rows.len(), 2);
    assert_eq!(
        ry.page.rows[0].reference.catalog_id,
        ry.page.rows[1].reference.catalog_id
    );
    assert_ne!(ry.page.rows[0].condition, ry.page.rows[1].condition);
    assert!(matches!(
        ry.collect(0, None, &cache),
        (SalesResult::NoSalesReturned { cached: false, .. }, true)
    ));
    assert!(matches!(
        ry.collect(1, None, &cache),
        (SalesResult::LookupFailed, true)
    ));
    let mut repeat = ResearchScan::plan(query(Rookie::RyOnly, 0), None).unwrap();
    assert!(matches!(
        repeat.collect(0, None, &cache),
        (SalesResult::NoSalesReturned { cached: true, .. }, false)
    ));

    // Simulate an expired cache without looking up a real card or advancing the clock.
    Connection::open(&cache)
        .unwrap()
        .execute(
            "UPDATE fixture_observations SET observed_at = '2000-01-01T00:00:00.000Z'",
            [],
        )
        .unwrap();
    let mut expired = ResearchScan::plan(query(Rookie::RyOnly, 1), None).unwrap();
    assert!(matches!(
        expired.collect(0, None, &cache),
        (SalesResult::NoSalesReturned { cached: false, .. }, true)
    ));
}

#[test]
fn saved_capture_reuse_requires_exact_source_and_preserves_unknown_transaction_grade() {
    let dir = TestDir::new();
    let path = dir.0.join("history.sqlite3");
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TABLE comc_sales_captures (
            capture_sha256 TEXT PRIMARY KEY, source_file TEXT, source_url TEXT,
            captured_at TEXT, currency_basis TEXT
        );
        CREATE TABLE comc_sales_observations (
            capture_sha256 TEXT, row_number INTEGER, catalog_id TEXT, item_uid TEXT,
            sold_on TEXT, price_cents INTEGER, currency TEXT
        );",
        )
        .unwrap();
    let fixture: Fixture = serde_json::from_str(include_str!("../research_fixture.json")).unwrap();
    let (url, rows) = &fixture.sales[0];
    let input: SalesObservation = serde_json::from_value(serde_json::json!({
        "sourceUrl": url, "sales": rows
    }))
    .unwrap();
    let history = SalesHistory::new(path);
    assert_eq!(history.save(input).unwrap().added, 1);
    let exact = CardReference::from_market_url(url).unwrap();
    let other =
        CardReference::from_market_url(&url.replace("Ungraded/EX-NM/6", "Graded/PSA/9")).unwrap();
    let reused = history.research_observation(&exact).unwrap().unwrap();
    assert_eq!(reused.source, *url);
    assert_eq!(reused.sales.len(), 1);
    assert_eq!(reused.condition, None);
    assert!(history.research_observation(&other).unwrap().is_none());
}

#[test]
fn legacy_page_retains_verified_fields_and_flags_missing_rookie_badges() {
    let card = serde_json::json!({
        "title": "Example Skater /99 · 2025-26 Example Set #4",
        "sourceUrl": "https://www.comc.com/Cards/Hockey/2025-26/Example_Set/4/Example_Skater/99000011/Graded/PSA/9",
        "copiesForSale": 12,
        "format": "fixedPrice",
        "askingCents": 1200
    });
    let dir = TestDir::new();
    let seed_path = dir.0.join("seed.json");
    let page = serde_json::json!({"capturedAt":"2026-11-30T18:00:00Z", "cards": [card]});
    fs::write(
        &seed_path,
        serde_json::to_vec(&serde_json::json!({
            "hockey": page, "recentlyAdded": page
        }))
        .unwrap(),
    )
    .unwrap();
    let store = MarketStore::new(
        crate::market::MarketSnapshot::open(&seed_path).unwrap(),
        dir.0.join("capture.json"),
    );
    let mut filters = query(Rookie::RcOnly, 1);
    filters.source = ResearchSource::Saved;
    filters.season = "2025-26".into();
    filters.player = "Example Skater".into();
    filters.set = "example set".into();
    filters.condition = "PSA 9".into();
    filters.min_asking = "12.00".into();
    filters.max_asking = "12.00".into();
    let rc_only = ResearchScan::plan(filters, Some(&store)).unwrap();
    assert_eq!(rc_only.page.rows[0].missing, ["Rookie status"]);
    let metadata = rc_only.page.rows[0].card.research.as_ref().unwrap();
    assert_eq!(metadata.print_run, Some(99));
    assert_eq!(metadata.rc, None);
    assert_eq!(metadata.ry, None);

    let mut any = query(Rookie::Any, 1);
    any.source = ResearchSource::Saved;
    any.max_asking = "11.99".into();
    let too_expensive = ResearchScan::plan(any, Some(&store)).unwrap();
    assert!(too_expensive.page.rows.is_empty());
    assert_eq!(too_expensive.page.excluded, 1);
}
