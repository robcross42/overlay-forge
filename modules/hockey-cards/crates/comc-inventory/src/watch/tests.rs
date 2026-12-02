use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDirectory(PathBuf);

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store() -> (TestDirectory, WatchStore) {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("of-comc-watch-{}-{unique}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let watch = WatchStore::new(dir.join("watch.sqlite3"));
    (TestDirectory(dir), watch)
}

fn card(id: usize, condition: &str, price: i64, copies: Option<u32>) -> MarketCard {
    MarketCard {
        title: format!("Rookie #{id}"),
        source_url: format!(
            "https://www.comc.com/Cards/Hockey/2025-26/Set/1/Rookie/{id}{condition}"
        ),
        asking_cents: Some(price),
        format: ListingFormat::FixedPrice,
        copies_for_sale: copies,
        research: None,
    }
}

fn scan(hour: usize, cards: Vec<MarketCard>) -> WatchScan {
    let captured_at = format!("2026-12-01T{hour:02}:00:00.000Z");
    let mut pages = vec![MarketView {
        captured_at: captured_at.clone(),
        cards,
    }];
    pages.extend((2..=10).map(|page| MarketView {
        captured_at: captured_at.clone(),
        cards: vec![card(100 + page, "", 100, Some(5))],
    }));
    WatchScan { pages }
}

#[test]
fn first_seen_and_scarce_drops_stay_unread_until_acknowledged() {
    let (_directory, watch) = store();
    watch
        .observe(scan(
            1,
            vec![
                card(1, "", 500, Some(12)),
                card(2, "", 500, Some(250)),
                card(3, "", 500, None),
            ],
        ))
        .unwrap();
    assert!(watch.digest().unwrap().alerts.is_empty());

    let update = || {
        scan(
            2,
            vec![
                card(1, "", 300, Some(12)),
                card(1, "/Graded/PSA/10", 1_000, Some(1)),
                card(2, "", 200, Some(250)),
                card(3, "", 100, None),
                card(4, "", 900, Some(1)),
            ],
        )
    };
    watch.observe(update()).unwrap();
    watch.observe(update()).unwrap();
    assert_eq!(watch.digest().unwrap().alerts.len(), 3);

    let digest = watch.digest().unwrap();
    let drop = digest
        .alerts
        .iter()
        .find(|alert| alert.kind == "price_drop")
        .unwrap();
    assert_eq!(
        (drop.prior_asking_cents, drop.asking_cents),
        (Some(500), Some(300))
    );
    assert_eq!(drop.available_copies, Some(12));
    assert!(digest
        .alerts
        .iter()
        .any(|alert| alert.kind == "first_seen" && alert.listing_url.ends_with("/Graded/PSA/10")));
    watch
        .acknowledge(Acknowledgement {
            ids: digest.alerts.iter().map(|alert| alert.id).collect(),
        })
        .unwrap();
    watch.observe(update()).unwrap();
    assert!(watch.digest().unwrap().alerts.is_empty());
}

#[test]
fn incomplete_scans_do_not_advance_the_watch() {
    let (_directory, watch) = store();
    let mut incomplete = scan(1, vec![card(1, "", 100, Some(1))]);
    incomplete.pages.pop();
    assert!(matches!(
        watch.observe(incomplete),
        Err(InventoryError::Invalid(_))
    ));
    let digest = watch.digest().unwrap();
    assert!(digest.last_scan_at.is_none());
    assert!(digest.alerts.is_empty());
}

#[test]
fn native_schedule_persists_and_repeated_pages_do_not_advance_the_watch() {
    let (_directory, watch) = store();
    assert!(!watch.native_enabled().unwrap());
    watch.set_native_enabled(true).unwrap();
    let restarted = WatchStore::new(watch.0.clone());
    assert!(restarted.native_enabled().unwrap());
    let mut duplicated = scan(1, vec![card(1, "", 100, Some(1))]);
    duplicated.pages[2] = duplicated.pages[1].clone();
    assert!(matches!(
        restarted.observe(duplicated),
        Err(InventoryError::Invalid(_))
    ));
    assert!(restarted.last_scan_at().unwrap().is_none());
    restarted.set_native_enabled(false).unwrap();
    assert!(!watch.native_enabled().unwrap());
}
