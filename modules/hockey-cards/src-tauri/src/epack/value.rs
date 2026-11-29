//! Derived sealed-product comparisons. No owned-card values or provider records are changed.
use super::{
    http::{Error, Result},
    odds, Product,
};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, sync::LazyLock};

#[derive(Deserialize)]
struct Facts {
    title: String,
    cards_per_pack: Option<u32>,
    transferable_per_pack: Option<f64>,
    fractional_per_pack: Option<u32>,
    packs_per_box: Option<u32>,
    boxes_per_case: Option<u32>,
    packs_per_case: Option<u32>,
    source: String,
    observed_on: String,
    note: String,
    #[serde(default)]
    physical_categories: Vec<String>,
}
static FACTS: LazyLock<Vec<Facts>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("product_facts.json")).expect("reviewed product facts")
});
static PACKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d+)\s+packs?\b").unwrap());
static BOXES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d+)\s+boxes\b").unwrap());
static CARDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d+)\s+cards?\s+per\s+pack\b|\bpack\s+of\s+(\d+)\s+cards?\b").unwrap()
});
static PENDING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bphysical(?: cards?| items?| fulfillment)?\s+(?:are |is )?pending\b").unwrap()
});

fn count(product: &Product, kind: &str, pattern: &Regex) -> Option<u32> {
    let values: HashSet<u32> = product
        .prices
        .iter()
        .filter(|p| p.item_type == kind)
        .flat_map(|p| p.metadata.as_array().into_iter().flatten())
        .filter(|m| m["Type"] == "Subtitle")
        .filter_map(|m| pattern.captures(m["Content"].as_str()?))
        .filter_map(|c| c[1].parse::<u32>().ok())
        .filter(|v| *v > 0 && *v <= 10000)
        .collect();
    (values.len() == 1).then(|| *values.iter().next().unwrap())
}
pub fn in_stock(price: &Value) -> bool {
    price["availability"]["IsInStock"] == true
        && price["availability"]["QuantityAvailable"].as_u64() != Some(0)
}

pub fn open_source(url: &str) -> std::result::Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Invalid official source URL.")?;
    if url.len() > 2048
        || parsed.scheme() != "https"
        || parsed.host_str() != Some("www.upperdeckepack.com")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !(parsed.path().starts_with("/News/")
            || parsed.path() == "/Store/api/Store/GetFullProductDetailsById")
    {
        return Err("Invalid official source URL.".into());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let url: Vec<u16> = parsed.as_str().encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("Cannot open the default browser.".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Open the official source in your browser.".into())
    }
}

pub fn summary(product: &Product) -> Value {
    let facts = FACTS.iter().find(|f| f.title == product.title);
    let cards = facts.and_then(|f| f.cards_per_pack).or_else(|| {
        CARDS
            .captures(&product.description)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .and_then(|c| c.as_str().parse::<u32>().ok())
            .filter(|n| *n > 0 && *n <= 1000)
    });
    let conditional = product.title.to_lowercase().contains("pack wars");
    let packs = count(product, "BOX", &PACKS).or_else(|| facts.and_then(|f| f.packs_per_box));
    let boxes = count(product, "CASE", &BOXES).or_else(|| facts.and_then(|f| f.boxes_per_case));
    let case_packs = count(product, "CASE", &PACKS)
        .or_else(|| packs.zip(boxes).and_then(|(p, b)| p.checked_mul(b)))
        .or_else(|| facts.and_then(|f| f.packs_per_case));
    let pending = product
        .label
        .as_deref()
        .is_some_and(|s| s.to_lowercase().contains("pending"))
        || PENDING.is_match(&product.description)
        || product.metadata.as_array().into_iter().flatten().any(|m| {
            m["Content"]
                .as_str()
                .is_some_and(|s| PENDING.is_match(&odds::text(s)))
        });
    let transferable = facts
        .and_then(|f| f.transferable_per_pack)
        .filter(|_| !pending && !conditional);
    let all_physical = transferable.is_some()
        && facts.is_some_and(|f| f.cards_per_pack.map(f64::from) == transferable);
    let mut pulls = Vec::new();
    for parsed in &product.odds {
        // Reparse preserved source text, so old snapshots also receive current scope handling.
        let parsed = odds::parse(&parsed.raw_content);
        let mut parent = String::new();
        let mut position = 0;
        let mut previous_group = None;
        for entry in parsed.entries {
            if entry.parse_status == "non_odds" {
                continue;
            }
            let category = entry.category.replace(['–', '—'], "-");
            let lower = category.to_lowercase();
            // Comma-separated variants belong to the leading category of their
            // semicolon-delimited source group, including rookie subsets.
            let start = parsed.normalized_text[position..]
                .find(&entry.raw_text)
                .map(|p| position + p);
            let group = start.map(|p| {
                parsed.normalized_text[..p]
                    .chars()
                    .filter(|c| *c == ';' || *c == '\n')
                    .count()
            });
            if let Some(start) = start {
                position = start + entry.raw_text.len();
            }
            let label = if group.is_some()
                && group == previous_group
                && !parent.is_empty()
                && !category.starts_with(&parent)
            {
                format!("{parent} — {category}")
            } else {
                parent = category.clone();
                category.clone()
            };
            previous_group = group;
            let physical = !pending
                && !conditional
                && !lower.contains("redemption")
                && !lower.contains("achievement")
                && !lower.contains("digital")
                && !lower.contains("fractional")
                && (all_physical
                    || facts.is_some_and(|f| {
                        f.physical_categories.iter().any(|s| label.starts_with(s))
                    }));
            let per_pack = match (entry.numerator, entry.denominator) {
                (Some(n), Some(d)) if d > 0 && entry.odds_scope == "pack" => {
                    Some(n as f64 / d as f64)
                }
                (Some(n), Some(d)) if d > 0 && entry.odds_scope == "box" => {
                    packs.map(|p| n as f64 / d as f64 / p as f64)
                }
                (Some(n), Some(d)) if d > 0 && entry.odds_scope == "case" => {
                    case_packs.map(|p| n as f64 / d as f64 / p as f64)
                }
                _ => None,
            };
            let group = if lower.contains("auto") || lower.contains("signature") {
                "Autographs"
            } else if label.to_lowercase().contains("rookie")
                || label.to_lowercase().contains("young guns")
            {
                "Rookies"
            } else {
                "Other chases"
            };
            pulls.push(json!({"label":label,"numerator":entry.numerator,"denominator":entry.denominator,
                "scope":entry.odds_scope,"print_run":entry.print_run,"guaranteed_quantity":entry.guaranteed_quantity,
                "raw_text":entry.raw_text,"scope_source":entry.scope_source,"transferable_confirmed":physical,
                "expected_per_pack":per_pack.filter(|_|physical),"group":group}));
        }
    }
    let mut options = Vec::new();
    for price in &product.prices {
        let kind = if price.item_type == "PACK WARS PACK" {
            "PACK"
        } else {
            &price.item_type
        };
        let units = match kind {
            "PACK" => Some(1u32),
            "BOX" => packs,
            "CASE" => case_packs,
            _ => None,
        };
        let stocked = product.available && in_stock(&serde_json::to_value(price).unwrap());
        let expected = units.zip(transferable).map(|(p, n)| p as f64 * n);
        let per_dollar = expected
            .filter(|_| price.amount > 0)
            .map(|n| n * 100. / price.amount as f64);
        let savings = units.and_then(|n| {
            product
                .prices
                .iter()
                .find(|p| p.item_type == "PACK" && p.currency == price.currency && p.amount > 0)
                .map(|pack| 100. * (1. - price.amount as f64 / (pack.amount as f64 * n as f64)))
        });
        let chase_costs: Vec<Value> = pulls.iter().filter_map(|pull| {
            let rate = pull["expected_per_pack"].as_f64()?;
            let n = units?;
            (rate > 0. && price.amount > 0).then(||json!({"label":pull["label"],"group":pull["group"],
                "expected_count":rate * n as f64,"expected_spend":price.amount as f64 / 100. / (rate * n as f64)}))
        }).collect();
        options.push(json!({"item_id":price.item_id,"kind":kind,"amount":price.amount,"currency":price.currency,
            "available":stocked,"packs":units,"expected_transferable":expected,"transferable_per_dollar":per_dollar,
            "pack_savings_percent":savings,"chases":chase_costs}));
    }
    let mut pros = Vec::new();
    let mut cons = Vec::new();
    if let Some(n) = transferable {
        pros.push(format!(
            "{n} directly transferable cards per pack, based on reviewed pack contents."
        ));
    } else {
        cons.push("Directly transferable pack yield is not sufficiently documented; excluded from yield rankings.".into());
    }
    if facts
        .and_then(|f| f.fractional_per_pack)
        .is_some_and(|n| n > 0)
    {
        cons.push(format!(
            "{} cards per pack are fractional and cannot be transferred directly.",
            facts.unwrap().fractional_per_pack.unwrap()
        ));
    }
    if all_physical {
        pros.push(
            "Reviewed pack contents are entirely physical; no fractional-card filler is counted."
                .into(),
        );
    }
    if pending {
        cons.push("Physical fulfillment is pending; these cards are excluded from immediate transferable yield.".into());
    }
    if conditional {
        cons.push("Pack Wars prize cards depend on winning battles or meeting leaderboard conditions; they are not directly transferable pack contents.".into());
    }
    if facts.is_some_and(|f| f.note.contains("Fractional or digital")) {
        cons.push("Fractional or digital base cards need duplicate combining; the number in a pack is not confirmed.".into());
    }
    for group in ["Rookies", "Autographs"] {
        if let Some(pull) = pulls
            .iter()
            .find(|p| p["group"] == group && p["expected_per_pack"].is_number())
        {
            pros.push(format!(
                "Published {} opportunity: {} ({}:{} per {}).",
                group.to_lowercase(),
                pull["label"].as_str().unwrap(),
                pull["numerator"],
                pull["denominator"],
                pull["scope"].as_str().unwrap()
            ));
        }
    }
    if options.iter().any(|pack| {
        pack["available"] == true
            && pack["kind"] == "PACK"
            && options.iter().any(|bundle| {
                bundle["available"] == true
                    && (bundle["kind"] == "BOX" || bundle["kind"] == "CASE")
                    && bundle["currency"] == pack["currency"]
                    && bundle["amount"].as_i64() > pack["amount"].as_i64()
            })
    }) {
        pros.push("Single packs offer a lower upfront spend than a box or case.".into());
    }
    if options.iter().any(|o| {
        o["available"] == true && o["pack_savings_percent"].as_f64().is_some_and(|v| v > 0.)
    }) {
        pros.push("An available box or case reduces the effective pack price; compare its larger total spend.".into());
    }
    if pulls
        .iter()
        .any(|p| p["expected_per_pack"].as_f64().is_some_and(|v| v < 0.01))
    {
        cons.push(
            "Some confirmed physical chases average fewer than one pull per 100 packs.".into(),
        );
    }
    if pulls
        .iter()
        .any(|p| p["print_run"].is_number() && p["numerator"].is_null())
    {
        cons.push("Some numbered cards have no published pull ratio; scarcity alone cannot establish a chance or cost.".into());
    }
    let bonus: Vec<String> = product
        .metadata
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["Type"] == "Exclusives")
        .filter_map(|m| m["Content"].as_str())
        .map(odds::text)
        .collect();
    json!({"cards_per_pack":cards,"transferable_per_pack":transferable,
        "fractional_per_pack":facts.and_then(|f|f.fractional_per_pack),"packs_per_box":packs,"boxes_per_case":boxes,"packs_per_case":case_packs,
        "pros":pros,"cons":cons,"bonus":bonus,"options":options,"pulls":pulls,
        "official_text":product.odds.iter().map(|p|odds::text(&p.raw_content)).collect::<Vec<_>>(),
        "sources":facts.map(|f| vec![json!({"url":f.source,"observed_on":f.observed_on,"note":f.note})]).unwrap_or_default()})
}

pub fn comparison(db: &Connection) -> Result<Value> {
    let run: Option<(i64,String)> = db.query_row("SELECT r.id,r.finished_at FROM provider_sync_runs r WHERE r.status='complete' AND EXISTS(SELECT 1 FROM provider_catalog_pages p WHERE p.run_id=r.id AND p.endpoint LIKE '%/Store/api/Store/Browse') ORDER BY r.id DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|_|Error::new("database","Cannot read catalog discovery."))?;
    let Some((run, observed)) = run else {
        return Err(Error::new(
            "catalog",
            "Complete a catalog sync before comparing available products.",
        ));
    };
    let mut discovery = db.prepare("SELECT raw FROM provider_catalog_pages WHERE run_id=?1 AND endpoint LIKE '%/Store/api/Store/Browse'").map_err(|_|Error::new("database","Cannot read discovery pages."))?;
    let pages = discovery
        .query_map([run], |r| r.get::<_, String>(0))
        .map_err(|_| Error::new("database", "Cannot read discovery pages."))?;
    let mut ids = HashSet::new();
    for raw in pages {
        let page: Value = serde_json::from_str(
            &raw.map_err(|_| Error::new("database", "Invalid discovery page."))?,
        )
        .map_err(|_| Error::new("catalog", "Invalid saved discovery."))?;
        for id in page["ProductIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            ids.insert(id.to_owned());
        }
    }
    let discovered = ids.len();
    let mut stmt = db.prepare("SELECT p.product_id,p.last_observed,s.normalized FROM provider_products p JOIN provider_product_snapshots s ON s.id=p.snapshot_id ORDER BY p.title").map_err(|_|Error::new("database","Cannot read product snapshots."))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|_| Error::new("database", "Cannot read product snapshots."))?;
    let mut products = Vec::new();
    let mut rankings = Vec::new();
    let mut chase_rankings = Vec::new();
    for row in rows {
        let (id, time, raw) =
            row.map_err(|_| Error::new("database", "Invalid product snapshot."))?;
        if !ids.contains(&id) {
            continue;
        }
        let product: Product = serde_json::from_str(&raw)
            .map_err(|_| Error::new("catalog", "Invalid saved product."))?;
        if !product.available {
            continue;
        }
        let analysis = summary(&product);
        if !product
            .prices
            .iter()
            .any(|p| in_stock(&serde_json::to_value(p).unwrap()))
        {
            continue;
        }
        for option in analysis["options"].as_array().unwrap() {
            if option["available"] == true {
                for chase in option["chases"].as_array().unwrap() {
                    let mut metric = chase.clone();
                    metric["product_id"] = json!(id);
                    metric["title"] = json!(product.title);
                    metric["kind"] = option["kind"].clone();
                    metric["currency"] = option["currency"].clone();
                    chase_rankings.push(metric);
                }
            }
            if option["available"] == true
                && option["transferable_per_dollar"]
                    .as_f64()
                    .is_some_and(|v| v > 0.)
            {
                let mut ranked = option.clone();
                ranked["product_id"] = json!(id);
                ranked["title"] = json!(product.title);
                rankings.push(ranked);
            }
        }
        products.push(
            json!({"product_id":id,"title":product.title,"last_observed":time,"summary":analysis}),
        );
    }
    rankings.sort_by(|a, b| {
        a["currency"]
            .as_str()
            .cmp(&b["currency"].as_str())
            .then_with(|| a["kind"].as_str().cmp(&b["kind"].as_str()))
            .then_with(|| {
                b["transferable_per_dollar"]
                    .as_f64()
                    .unwrap()
                    .total_cmp(&a["transferable_per_dollar"].as_f64().unwrap())
            })
            .then_with(|| a["title"].as_str().cmp(&b["title"].as_str()))
    });
    let ranked_products: HashSet<&str> = rankings
        .iter()
        .filter_map(|r| r["product_id"].as_str())
        .collect();
    chase_rankings.sort_by(|a, b| {
        a["group"]
            .as_str()
            .cmp(&b["group"].as_str())
            .then_with(|| a["currency"].as_str().cmp(&b["currency"].as_str()))
            .then_with(|| a["kind"].as_str().cmp(&b["kind"].as_str()))
            .then_with(|| {
                a["expected_spend"]
                    .as_f64()
                    .unwrap()
                    .total_cmp(&b["expected_spend"].as_f64().unwrap())
            })
            .then_with(|| a["title"].as_str().cmp(&b["title"].as_str()))
            .then_with(|| a["label"].as_str().cmp(&b["label"].as_str()))
    });
    Ok(
        json!({"observed_at":observed,"discovered":discovered,"available":products.len(),"ranked_products":ranked_products.len(),"products":products,"rankings":rankings,"chase_rankings":chase_rankings}),
    )
}
