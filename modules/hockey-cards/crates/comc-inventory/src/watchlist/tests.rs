use super::*;
use crate::{
    market::{ListingFormat, MarketCard},
    sales::{SalesHistory, SalesObservation},
};
use rusqlite::Connection;
use serde_json::json;

fn card(name: &str, ask: i64) -> MarketCard {
    MarketCard {
        title: format!("{name} · 2023-24 Upper Deck Allure - [Base] - Sunrise #68"),
        source_url: format!(
            "https://www.comc.com/Cards/Hockey/2023-24/Upper_Deck_Allure_-_Base_-_Sunrise/68/{}/123",
            name.replace(' ', "_").replace(',', "")
        ),
        copies_for_sale: Some(3),
        format: ListingFormat::FixedPrice,
        asking_cents: Some(ask),
        research: None,
    }
}

#[test]
fn inclusive_cost_bands_overrides_and_unknown_fees() {
    let mut config = WatchConfig::default();
    assert_eq!(config.players.len(), 5);
    assert!(config.players.iter().all(|p| p.tier == Tier::Superstar));
    config.players[0].tier = Tier::Lower;
    for (ask, lower, superstar) in [
        (249, false, false),
        (250, true, false),
        (449, true, false),
        (450, true, true),
        (500, true, true),
        (501, false, true),
        (550, false, true),
        (551, false, false),
    ] {
        let policy = config.policy().unwrap();
        assert_eq!(
            policy
                .qualify(&card("Macklin Celebrini", ask), false)
                .is_ok(),
            lower
        );
        assert_eq!(
            policy.qualify(&card("Sidney Crosby", ask), false).is_ok(),
            superstar
        );
    }
    config.buyer_fee_cents = Some(25);
    config.players[0].min_cents = Some(500);
    let policy = config.policy().unwrap();
    for ask in [474, 475, 476] {
        assert_eq!(
            policy
                .qualify(&card("Macklin Celebrini", ask), false)
                .is_ok(),
            ask == 475
        );
    }
    config.players[0].min_cents = Some(501);
    assert!(config.validate().is_err());
    config.players[0].min_cents = Some(-1);
    assert!(config.validate().is_err());
}

#[test]
fn exact_names_aliases_multi_player_and_disjoint_discovery() {
    let mut config = WatchConfig::default();
    config.players[0].name = "Alexis Lafrenière".into();
    config.players[1].enabled = false;
    config.discovery_enabled = true;
    let policy = config.policy().unwrap();
    for name in [
        "Alexis Lafreniere",
        "ALEXIS LAFRENIÈRE",
        "Alexander Ovechkin",
    ] {
        assert!(policy.qualify(&card(name, 500), false).is_ok());
    }
    for name in [
        "Connor McDavid",
        "Bob Crosby",
        "Sidney Crosby Jr",
        "Sidney CrosbyX",
    ] {
        assert!(policy.qualify(&card(name, 500), false).is_err());
    }
    let shared = card("Auston Matthews, Sidney Crosby, Auston Matthews", 500);
    assert_eq!(policy.qualify(&shared, false).unwrap().len(), 2);
    assert!(policy.qualify(&shared, true).is_err());
    assert!(policy.qualify(&card("Connor McDavid", 500), true).is_err());
    assert!(policy.qualify(&card("New Player", 500), true).is_ok());
    let mut reversed = card("Auston Matthews", 500);
    reversed.title = "2023-24 Upper Deck #12 · Auston Matthews, Sidney Crosby".into();
    assert_eq!(policy.qualify(&reversed, false).unwrap().len(), 2);
    config.players[0].aliases.push("Sidney Crosby".into());
    assert!(config.validate().is_err());
}

#[test]
fn season_set_parallel_grade_and_badge_filters_are_optional_and_stack() {
    let mut config = WatchConfig::default();
    let mut listing = card("Connor McDavid", 500);
    listing.source_url.push_str("/Graded/PSA/10");
    assert!(config.policy().unwrap().qualify(&listing, false).is_ok());
    let player = &mut config.players[1];
    player.season = "2023-24".into();
    player.set = "Upper Deck Allure".into();
    player.parallel = "Sunrise".into();
    player.grade = "PSA 10".into();
    player.rookie = true;
    player.auto = true;
    player.serial = true;
    let policy = config.policy().unwrap();
    assert!(policy.qualify(&listing, false).is_err());
    listing.title =
        "Connor McDavid RC AUTO /99 · 2023-24 Upper Deck Allure - [Base] - Sunrise #68".into();
    assert!(policy.qualify(&listing, false).is_ok());
    for suffix in ["", "/Graded/PSA/9", "/Ungraded/EX-NM/6"] {
        let mut changed = listing.clone();
        changed.source_url = changed.source_url.replace("/Graded/PSA/10", suffix);
        assert!(policy.qualify(&changed, false).is_err());
    }
    listing.source_url = listing.source_url.replace("Sunrise", "Gold");
    listing.title = listing.title.replace("Sunrise", "Gold");
    assert!(policy.qualify(&listing, false).is_err());
    listing.format = ListingFormat::Auction;
    assert!(WatchConfig::default()
        .policy()
        .unwrap()
        .qualify(&listing, false)
        .is_err());
}

fn save(db: &mut Connection, card: &MarketCard, rows: &[(i64, &str, &str)]) -> usize {
    let sales:Vec<_> = rows.iter().map(|(price,notes,uid)| json!({
        "soldOn":"2026-12-30", "priceCents":price, "currency":"USD", "itemUid":uid,"gradeNotes":notes
    })).collect();
    let observation: SalesObservation = serde_json::from_value(json!({
        "sourceUrl":card.source_url,"sales":sales
    }))
    .unwrap();
    let tx = db.transaction().unwrap();
    let added = SalesHistory::save_in_transaction(&tx, observation, "123")
        .unwrap()
        .added;
    tx.commit().unwrap();
    added
}

#[test]
fn local_scoring_preserves_multiplicity_and_never_pools_unverified_conditions() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE comc_sales_captures (
            capture_sha256 TEXT PRIMARY KEY, source_file TEXT, source_url TEXT, captured_at TEXT, currency_basis TEXT
        );
        CREATE TABLE comc_sales_observations (
            capture_sha256 TEXT, row_number INTEGER, catalog_id TEXT, item_uid TEXT,
            sold_on TEXT, price_cents INTEGER, currency TEXT, grade_notes TEXT
        );"
    ).unwrap();
    let mut config = WatchConfig::default();
    let listing = card("Connor McDavid", 500);
    let score = |config: &WatchConfig, db: &Connection, card: &MarketCard, date, fresh| {
        config
            .row(db, card.clone(), vec![], date, fresh, Some(525))
            .unwrap()
            .score
    };
    let today = "2027-01-01";
    let none = score(&config, &db, &listing, today, true);
    assert_eq!(none.status, Status::InsufficientComps);
    assert_eq!(none.profit_cents, None);
    let rows = [
        (750, "", "1"),
        (750, "", "2"),
        (900, "", "3"),
        (2000, "PSA 10", "4"),
    ];
    assert_eq!(save(&mut db, &listing, &rows), 4);
    assert_eq!(save(&mut db, &listing, &rows), 0);
    assert_eq!(save(&mut db, &listing, &rows[..2]), 0);
    let unknown = score(&config, &db, &listing, today, true);
    assert_eq!(unknown.status, Status::MissingCosts);
    assert_eq!(unknown.profit_cents, None);
    config.buyer_fee_cents = Some(10);
    let current = score(&config, &db, &listing, today, true);
    assert_eq!(current.comps, 3);
    assert_eq!(current.median_cents, Some(750));
    assert_eq!(current.latest_max_cents, Some(900));
    assert_eq!(current.days_since_sale, Some(2));
    assert_eq!(current.price_change_cents, Some(-25));
    assert_eq!(current.buyer_cost_cents, Some(510));
    assert_eq!(current.profit_cents, Some(202));
    assert_eq!(current.roi_bps, Some(3961));
    assert_eq!(current.status, Status::Candidate);
    let stale = score(&config, &db, &listing, today, false);
    assert_eq!(stale.status, Status::Stale);
    assert_eq!(stale.profit_cents, None);
    assert_eq!(score(&config, &db, &listing, "2027-02-01", true).comps, 0);
    let mut graded = listing.clone();
    graded.source_url.push_str("/Graded/PSA/10");
    save(
        &mut db,
        &graded,
        &[(1600, "PSA 10", "5"), (1100, "PSA 9", "6"), (500, "", "7")],
    );
    assert_eq!(score(&config, &db, &graded, today, true).comps, 1);
    assert_eq!(score(&config, &db, &listing, today, true).comps, 3);
    let mut other = listing.clone();
    other.source_url = other.source_url.replace("Sunrise", "Gold");
    assert_eq!(score(&config, &db, &other, today, true).comps, 0);
    other = listing.clone();
    other.title.push_str(" 12/99");
    assert_eq!(score(&config, &db, &other, today, true).comps, 0);
}
