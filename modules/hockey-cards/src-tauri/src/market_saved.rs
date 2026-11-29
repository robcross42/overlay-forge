use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listing {
    query: String,
    title: String,
    price: String,
    currency: String,
    shipping: String,
    url: String,
    captured_on: String,
    buying_format: String,
}
pub fn import_saved(db: &mut Connection, account: &str, text: &str) -> Result<Value> {
    if text.len() > 2 * 1024 * 1024 {
        return Err("Saved listings exceed 2 MB.".into());
    }
    let owned = cards(db, account, "")?;
    let mut identities: BTreeMap<String, Vec<&Card>> = BTreeMap::new();
    let key = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    for card in &owned {
        identities.entry(key(&phrase(card))).or_default().push(card);
    }
    let mut grouped: BTreeMap<String, (String, BTreeMap<String, Value>)> = BTreeMap::new();
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    for (index, row) in reader.deserialize::<Listing>().enumerate() {
        if index >= 5000 {
            return Err("Saved listings exceed 5000 rows.".into());
        }
        let row = row.map_err(|_| {
            format!(
                "Invalid saved-listing CSV at row {}. Use the documented columns.",
                index + 2
            )
        })?;
        let matches = identities.get(&key(&row.query)).ok_or_else(|| {
            format!(
                "Row {} does not match an owned card's exported search phrase.",
                index + 2
            )
        })?;
        if matches.len() != 1 {
            return Err(format!(
                "Row {} matches multiple cards; use a uniquely identified card before importing.",
                index + 2
            ));
        }
        if row.buying_format != "buy_it_now" {
            return Err(format!(
                "Row {} must be explicitly labeled buy_it_now.",
                index + 2
            ));
        }
        let valid_date:bool=db.query_row("SELECT length(?1)=10 AND ?1 GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' AND coalesce(date(?1,'+0 days')=?1,0) AND ?1<=date('now')",[&row.captured_on],|r|r.get(0)).map_err(|_|"Cannot validate capture date.")?;
        if !valid_date {
            return Err(format!(
                "Row {} needs a real capture date, no later than today.",
                index + 2
            ));
        }
        let shipping = if row.shipping.is_empty() {
            None
        } else if ["0", "0.0", "0.00"].contains(&row.shipping.as_str()) {
            Some(0)
        } else {
            Some(
                cents(&row.shipping)
                    .ok_or("Shipping must be a non-negative decimal in the listing currency.")?,
            )
        };
        let url = Url::parse(&row.url).map_err(|_| "Invalid eBay listing URL.")?;
        let id = url
            .path()
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("Use a direct eBay item URL ending in the listing number.")?;
        let value = json!({"total":1,"itemSummaries":[{"itemId":id,"title":row.title,"price":{"value":row.price,"currency":row.currency},"itemWebUrl":row.url}]});
        let card = matches[0];
        let mut normalized = normalize(&value, &phrase(card))?;
        let offers = normalized["offers"]
            .as_array_mut()
            .ok_or("Invalid listing.")?;
        if offers.len() != 1 {
            return Err(format!(
                "Row {} has an invalid price, currency, title or eBay URL.",
                index + 2
            ));
        }
        let mut offer = offers.remove(0);
        offer["captured_on"] = json!(row.captured_on);
        offer["shipping"] = json!(shipping);
        offer["buying_format"] = json!("buy_it_now");
        let group = grouped
            .entry(card.template_id.clone())
            .or_insert_with(|| (phrase(card), BTreeMap::new()));
        let id = offer["id"]
            .as_str()
            .ok_or("Missing listing identity.")?
            .to_owned();
        if group.1.get(&id).is_some_and(|previous| previous != &offer) {
            return Err(
                "Conflicting duplicate listing in saved file; keep one capture per listing.".into(),
            );
        }
        group.1.insert(id, offer);
        if group.1.len() > 50 {
            return Err("Limit saved imports to 50 listings per card per file.".into());
        }
    }
    if grouped.is_empty() {
        return Err("No saved listings found.".into());
    }
    let transaction = db
        .transaction()
        .map_err(|_| "Cannot start listing import.")?;
    let mut updated = 0;
    let mut skipped = 0;
    for (template, (query, offers)) in grouped {
        let result=json!({"source":"ebay_saved_listings","query":query,"total":offers.len(),"sample_limit":50,"offers":offers.into_values().collect::<Vec<_>>(),"market_estimate":null,"estimate_reason":"User-captured Buy It Now asking prices, not verified sold evidence."}).to_string();
        // Exact repeated captures are idempotent, including after another scan.
        let exists:bool=transaction.query_row("SELECT EXISTS(SELECT 1 FROM market_scans WHERE account_key=?1 AND template_id=?2 AND result_json=?3)",params![account,template,result],|r|r.get(0)).map_err(|_|"Cannot check listing history.")?;
        if exists {
            skipped += 1;
            continue;
        }
        transaction
            .execute(
                "INSERT INTO market_scans(account_key,template_id,result_json) VALUES(?1,?2,?3)",
                params![account, template, result],
            )
            .map_err(|_| "Cannot save listing history.")?;
        updated += 1;
    }
    transaction
        .commit()
        .map_err(|_| "Cannot finish listing import.")?;
    Ok(json!({"updated":updated,"skipped":skipped,"source":"saved_file"}))
}
