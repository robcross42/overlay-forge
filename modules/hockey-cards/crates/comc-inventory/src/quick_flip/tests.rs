use super::*;

const BASE: &str = "https://www.comc.com/Cards/Hockey/2024-25/Upper_Deck_Series_1_-_Base/227/Young_Guns_-_Frank_Nazar/26785385";

fn listing() -> MarketCard {
    MarketCard {
        title: "Frank Nazar".into(),
        source_url: BASE.into(),
        copies_for_sale: None,
        format: ListingFormat::FixedPrice,
        asking_cents: Some(600),
        research: None,
    }
}

fn sale(day: &str, price: i64) -> ComparableSale {
    ComparableSale {
        sold_on: day.into(),
        price_cents: price,
        grade_notes: String::new(),
        transaction: "Fixed Price".into(),
        basis: Some(PriceBasis::SellerAsk),
    }
}

fn copy(id: &str, ask: i64, own: bool) -> CopyForSale {
    CopyForSale {
        item_id: id.into(),
        displayed_cents: ask,
        acquisition_cents: Some(ask),
        basis: Some(PriceBasis::SellerAsk),
        own,
        listed_at: None,
    }
}

fn input() -> TrialInput {
    TrialInput {
        day: "2026-12-05".into(),
        minimum_cents: 300,
        maximum_cents: 1_000,
        selected_urls: vec![BASE.into()],
    }
}

fn sales() -> CardEvidence {
    CardEvidence {
        sales: vec![
            sale("2026-12-05", 1_000),
            sale("2026-11-22", 950),
            sale("2026-11-06", 900),
        ],
        sales_complete: true,
        copies: vec![
            copy("1", 600, false),
            copy("2", 950, false),
            copy("3", 800, true),
        ],
        copies_complete: true,
    }
}

#[test]
fn exact_scope_excludes_other_variants_conditions_and_checklists() {
    let base = YoungGun::from_url(BASE).unwrap();
    for name in ["Series_2", "Extended_Series"] {
        let comparable = BASE.replace("Series_1", name);
        assert_ne!(YoungGun::from_url(&comparable), Some(base.clone()));
        assert!(YoungGun::from_url(&comparable).is_some());
    }
    for source in [
        BASE.replace("2024-25", "2024-24"),
        BASE.replace("Series_1_-_Base", "Series_1_-_Base_-_Outburst"),
        BASE.replace("Series_1_-_Base", "Series_1_-_UD_Canvas"),
        BASE.replace("Frank_Nazar", "Checklist_Frank_Nazar"),
        format!("{BASE}/Graded/PSA/10"),
        BASE.replace("/227/", "/227-Lot/"),
    ] {
        assert!(YoungGun::from_url(&source).is_none(), "{source}");
    }
    for source in [
        BASE.replace("/227/", "/228/"),
        BASE.replace("2024-25", "2025-26"),
        BASE.replace("/26785385", "/12345"),
    ] {
        assert_ne!(YoungGun::from_url(&source), Some(base.clone()));
    }
}

#[test]
fn window_includes_boundaries_and_rejects_graded_auction_lot_and_offer() {
    let window = input().validate().unwrap();
    let mut evidence = sales();
    assert_eq!(window.since, "2026-11-06");
    let mut graded = sale("2026-12-04", 100_000);
    graded.grade_notes = "PSA 10".into();
    let mut auction = sale("2026-12-03", 100_000);
    auction.transaction = "Auction".into();
    let mut offer = sale("2026-12-03", 100_000);
    offer.transaction = "Offer".into();
    let mut lot = sale("2026-12-03", 100_000);
    lot.grade_notes = "Lot of 2".into();
    evidence.sales.extend([
        graded,
        auction,
        offer,
        lot,
        sale("2026-11-05", 100_000),
        sale("2026-12-06", 100_000),
    ]);
    let target = evidence.target(&window).unwrap();
    assert_eq!(
        (
            target.sales_count,
            target.last_sale.as_str(),
            target.resale_ask_cents
        ),
        (3, "2026-12-05", 950)
    );
    evidence.sales[0].sold_on = "2026-11-21".into();
    assert!(evidence.activity(&window).is_ok()); // November 22 is the 14th day.
    evidence.sales[1].sold_on = "2026-11-21".into();
    assert!(matches!(evidence.target(&window), Err(Reason::Activity)));
    evidence.sales_complete = false;
    assert!(matches!(evidence.target(&window), Err(Reason::Coverage)));
}

#[test]
fn verified_basis_normalizes_median_and_fee_uses_acquisition_cost() {
    let window = input().validate().unwrap();
    let mut evidence = sales();
    evidence.sales[1].price_cents = 1_000;
    evidence.sales[1].basis = Some(PriceBasis::BuyerFacing { handling_cents: 50 });
    evidence.copies[0].basis = Some(PriceBasis::BuyerFacing { handling_cents: 50 });
    let target = evidence.target(&window).unwrap();
    assert_eq!(
        (target.raw_median_cents, target.resale_ask_cents),
        (1_000, 950)
    );
    let result = evidence.decide(&listing(), &target, &input()).ok().unwrap();
    assert_eq!(
        (result.cost_cents, result.profit_cents, result.max_buy_cents),
        (600, 302, 702)
    );
    assert_eq!(result.competitors, 1);
    let mut card = listing();
    card.asking_cents = Some(703);
    evidence.copies[0] = copy("1", 703, false);
    assert!(matches!(
        evidence.decide(&card, &target, &input()),
        Err(Reason::Profit)
    ));
    evidence.sales[1].basis = None;
    assert!(matches!(evidence.target(&window), Err(Reason::SalesBasis)));
}

#[test]
fn verifies_specific_copy_and_competition_at_or_below_target() {
    let input = input();
    let window = input.validate().unwrap();
    let mut evidence = sales();
    let target = evidence.target(&window).unwrap();
    evidence.copies.push(copy("4", 700, false));
    evidence.copies.push(copy("5", 951, false));
    assert!(evidence.decide(&listing(), &target, &input).is_ok()); // Exactly two at or below.
    evidence.copies.push(copy("6", 800, false));
    assert!(matches!(
        evidence.decide(&listing(), &target, &input),
        Err(Reason::Competition)
    ));
    evidence.copies.pop();
    evidence.copies_complete = false;
    assert!(matches!(
        evidence.decide(&listing(), &target, &input),
        Err(Reason::CompetitionUnknown)
    ));
    evidence.copies_complete = true;
    evidence.copies[0].acquisition_cents = None;
    assert!(matches!(
        evidence.decide(&listing(), &target, &input),
        Err(Reason::BuyBasis)
    ));
    evidence.copies[0].acquisition_cents = Some(600);
    evidence.copies.push(copy("7", 600, false));
    assert!(matches!(
        evidence.decide(&listing(), &target, &input),
        Err(Reason::BuyBasis)
    ));
}

#[test]
fn paper_windows_record_demand_at_seven_and_fourteen_days() {
    let sample = PaperCopy {
        day: "2026-12-01".into(),
        title: "Frank Nazar".into(),
        source_url: BASE.into(),
        item_id: "1".into(),
        resale_ask_cents: 1_000,
    };
    let evidence = CardEvidence {
        sales: vec![
            sale("2026-12-01", 2_000),
            sale("2026-12-07", 950),
            sale("2026-12-14", 1_000),
        ],
        sales_complete: true,
        ..Default::default()
    };
    let week = sample.review("2026-12-08", Some(&evidence)).unwrap();
    assert_eq!(
        (week.week_one, week.week_two),
        ("No sale at target observed", "Pending")
    );
    let fortnight = sample.review("2026-12-15", Some(&evidence)).unwrap();
    assert_eq!(fortnight.week_two, "Demand observed");
    assert_eq!(
        sample.review("2026-12-15", None).unwrap().week_two,
        "Insufficient data"
    );
}

#[test]
fn rejects_invalid_date_and_acquisition_range() {
    assert!(TrialWindow::new("2026-02-30").is_err());
    let mut input = input();
    input.minimum_cents = 299;
    assert!(input.validate().is_err());
    input.minimum_cents = 500;
    input.maximum_cents = 400;
    assert!(input.validate().is_err());
}
