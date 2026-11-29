pub mod auth;
pub mod collection;
pub mod credentials;
pub mod http;
pub mod images;
pub mod odds;
mod persistence;
#[cfg(test)]
mod tests;
pub mod value;

use http::{CatalogClient, Error, Result, BROWSE, DETAILS, PRODUCTS};
pub use persistence::{catalog, product_detail};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    sync::{atomic::AtomicBool, Mutex},
};

pub fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 80 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(Error::schema("Invalid provider product/item ID."));
    }
    Ok(())
}
pub fn browse_body(page: u32, page_size: u32) -> Value {
    json!({"SelectedFilters":{"genre":"Hockey"},"Sort":"rdd","SearchTerms":[],"PageSize":page_size,"Page":page,"Wishlist":false})
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Browse {
    page: u32,
    pages: u32,
    total_items: usize,
    product_ids: Vec<String>,
}
impl Browse {
    fn read(value: &Value, expected: u32, page_size: u32) -> Result<Self> {
        let page: Self = serde_json::from_value(value.clone())
            .map_err(|_| Error::schema("Browse pagination fields changed."))?;
        if page.page != expected
            || page.pages > 200
            || page.total_items > 10000
            || page.product_ids.len() > page_size as usize
            || (page.total_items > 0
                && (page.pages == 0 || page.product_ids.is_empty() || expected > page.pages))
            || (page.total_items == 0 && (!page.product_ids.is_empty() || page.pages > 1))
        {
            return Err(Error::schema("Malformed or excessive catalog pagination."));
        }
        for id in &page.product_ids {
            validate_id(id)?;
        }
        Ok(page)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Price {
    pub item_id: String,
    pub item_type: String,
    pub amount: i64,
    pub currency: String,
    pub currency_source: String,
    pub availability: Value,
    pub discount: Value,
    pub metadata: Value,
    pub bundles: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Product {
    #[serde(default)]
    pub odds_parser_version: u32,
    pub product_id: String,
    pub title: String,
    pub release_date: Option<String>,
    pub label: Option<String>,
    pub available: bool,
    pub description: String,
    pub metadata: Value,
    pub prices: Vec<Price>,
    pub odds: Vec<odds::Parsed>,
}
fn required_string<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::schema(format!("Missing or invalid {field}.")))
}
fn amount(value: &Value) -> Result<i64> {
    let s = value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string());
    let parts: Vec<_> = s.split('.').collect();
    if parts.len() > 2 || parts[0].is_empty() || !parts[0].bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::schema("Price must be a nonnegative decimal amount."));
    }
    let fraction = parts.get(1).copied().unwrap_or("");
    if fraction.len() > 2 || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::schema("Unsupported price precision."));
    }
    let whole: i64 = parts[0]
        .parse()
        .map_err(|_| Error::schema("Price overflow."))?;
    let fraction: i64 = format!("{fraction:0<2}")
        .parse()
        .map_err(|_| Error::schema("Invalid price."))?;
    whole
        .checked_mul(100)
        .and_then(|n| n.checked_add(fraction))
        .filter(|n| *n <= 1_000_000_000)
        .ok_or_else(|| Error::schema("Price outside supported range."))
}
pub fn parse_product(raw: &Value, expected_id: &str) -> Result<Product> {
    if !raw["failure"].is_null() {
        return Err(Error::schema("Provider reported a product-detail failure."));
    }
    let value = raw.get("success").unwrap_or(raw);
    let product_id = required_string(value, "ProductId")?;
    validate_id(product_id)?;
    if product_id != expected_id {
        return Err(Error::schema(
            "Response product ID does not match the request.",
        ));
    }
    let title = required_string(value, "Title")?.to_owned();
    let available = value["IsCurrentlyAvailable"]
        .as_bool()
        .ok_or_else(|| Error::schema("Product availability field changed."))?;
    let metadata = value["Metadata"]
        .as_array()
        .ok_or_else(|| Error::schema("Product metadata field changed."))?;
    let items = value["StoreItems"]
        .as_array()
        .ok_or_else(|| Error::schema("Product store items field changed."))?;
    if metadata.len() > 2000 || items.len() > 2000 {
        return Err(Error::schema("Product exceeds supported item limits."));
    }
    let mut prices = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let item_id = required_string(item, "ItemId")?;
        validate_id(item_id)?;
        if !seen.insert(item_id) {
            return Err(Error::schema("Duplicate store item ID."));
        }
        let item_type = required_string(item, "Title")?.to_owned();
        let explicit = item.get("Currency").or_else(|| value.get("Currency"));
        let (currency, currency_source) = match explicit {
            Some(Value::String(s)) if s.len() == 3 && s.bytes().all(|c| c.is_ascii_uppercase()) => {
                (s.clone(), "response.Currency".into())
            }
            None => (
                "USD".into(),
                format!(
                    "{}/Store — All prices listed in USD; verified 2026-09-07",
                    http::ROOT
                ),
            ),
            _ => {
                return Err(Error::schema(
                    "Currency field changed; price was not imported.",
                ))
            }
        };
        prices.push(Price { item_id: item_id.into(), item_type, amount: amount(&item["Price"] )?, currency, currency_source,
            availability: json!({"Availability":item["Availability"],"IsInStock":item["IsInStock"],"QuantityAvailable":item["QuantityAvailable"]}),
            discount: item["DiscountDescription"].clone(), metadata: item["Metadata"].clone(), bundles: item["BundledStoreItems"].clone() });
    }
    let mut parsed_odds = Vec::new();
    let mut description = Vec::new();
    for metadata in metadata {
        match metadata["Type"].as_str() {
            Some("Odds") => {
                let content = metadata["Content"]
                    .as_str()
                    .ok_or_else(|| Error::schema("Odds content is not text."))?;
                parsed_odds.push(odds::parse(content));
            }
            Some("Description") => {
                if let Some(s) = metadata["Content"].as_str() {
                    description.push(odds::text(s));
                }
            }
            _ => (),
        }
    }
    Ok(Product {
        odds_parser_version: odds::VERSION,
        product_id: product_id.into(),
        title,
        available,
        release_date: value["ReleaseDate"].as_str().map(str::to_owned),
        label: value["Label"].as_str().map(str::to_owned),
        description: description.join("\n"),
        metadata: value["Metadata"].clone(),
        prices,
        odds: parsed_odds,
    })
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Progress {
    pub discovered: usize,
    pub processed: usize,
    pub fetched: usize,
    pub cached: usize,
    pub odds_parsed: usize,
    pub odds_review: usize,
    #[serde(default)]
    pub odds_text: usize,
    pub missing_odds: usize,
    pub errors: usize,
    pub status: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refresh {
    Stale,
    Full,
    Individual,
}
pub fn sync(
    db: &Mutex<Connection>,
    client: &mut impl CatalogClient,
    mode: Refresh,
    id: Option<String>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&Progress),
) -> Result<Progress> {
    if matches!(mode, Refresh::Individual) {
        validate_id(
            id.as_deref()
                .ok_or_else(|| Error::new("request", "Select a product to refresh."))?,
        )?;
    } else if id.is_some() {
        return Err(Error::new(
            "request",
            "Product ID is only valid for individual refresh.",
        ));
    }
    let run = persistence::start(db)?;
    let mut state = Progress {
        status: "discovering".into(),
        ..Default::default()
    };
    progress(&state);
    let outcome = (|| -> Result<()> {
        let ids = if let Refresh::Individual = mode {
            let id = id.expect("validated product ID");
            if !persistence::exists(db, &id)? {
                return Err(Error::new(
                    "request",
                    "Select an existing hockey catalog product.",
                ));
            }
            vec![id]
        } else {
            let mut ids = Vec::new();
            let mut seen = HashSet::new();
            let mut pages = 1;
            let mut total = 0;
            for page in 1..=200 {
                let request = browse_body(page, 50);
                let response = client.request(BROWSE, Some(&request), None, cancel)?;
                persistence::page(db, run, BROWSE, &request, &response)?;
                let result = Browse::read(&response.value, page, 50)?;
                if page == 1 {
                    pages = result.pages;
                    total = result.total_items;
                } else if pages != result.pages || total != result.total_items {
                    return Err(Error::schema(
                        "Catalog changed while paging; retry for a consistent catalog.",
                    ));
                }
                let before = ids.len();
                for id in result.product_ids {
                    if seen.insert(id.clone()) {
                        ids.push(id);
                    }
                }
                if page > 1 && ids.len() == before {
                    return Err(Error::schema("Catalog pagination made no progress."));
                }
                state.discovered = ids.len();
                progress(&state);
                if page >= pages {
                    break;
                }
            }
            if ids.len() != total {
                return Err(Error::schema(
                    "Unique catalog IDs do not match TotalItems; retry sync.",
                ));
            }
            ids
        };
        state.discovered = ids.len();
        state.status = "syncing".into();
        progress(&state);
        let mut pending = Vec::new();
        for id in ids {
            http::check_cancel(cancel)?;
            if matches!(mode, Refresh::Stale) && persistence::fresh(db, &id)? {
                state.cached += 1;
                state.processed += 1;
                progress(&state);
            } else {
                pending.push(id);
            }
        }
        // Summaries use the observed array-of-IDs request. Details remain the
        // authoritative snapshot; summary failure does not discard good details.
        for chunk in pending.chunks(20) {
            http::check_cancel(cancel)?;
            let request = json!(chunk);
            let summaries = client
                .request(PRODUCTS, Some(&request), None, cancel)
                .and_then(|response| {
                    let rows = response
                        .value
                        .as_array()
                        .ok_or_else(|| Error::schema("Products response is not an array."))?;
                    let mut seen = HashSet::new();
                    for row in rows {
                        let id = required_string(row, "ProductId")?;
                        if !chunk.iter().any(|i| i == id) || !seen.insert(id) {
                            return Err(Error::schema(
                                "Products returned unexpected/duplicate IDs.",
                            ));
                        }
                    }
                    if seen.len() != chunk.len() {
                        return Err(Error::schema("Products omitted requested IDs."));
                    }
                    persistence::page(db, run, PRODUCTS, &request, &response)
                });
            if let Err(error) = summaries {
                if matches!(
                    error.code,
                    "cancelled" | "rate_limited" | "access_denied" | "session_expired" | "database"
                ) {
                    return Err(error);
                }
                persistence::failure(db, run, None, &error)?;
                state.errors += 1;
            }
            for id in chunk {
                http::check_cancel(cancel)?;
                let result = client
                    .request(DETAILS, None, Some(id), cancel)
                    .and_then(|response| {
                        let product = parse_product(&response.value, id)?;
                        persistence::save(db, run, &product, &response)?;
                        Ok(product)
                    });
                match result {
                    Ok(product) => {
                        state.fetched += 1;
                        if product.odds.is_empty() {
                            state.missing_odds += 1;
                        }
                        for odds in product.odds {
                            for entry in odds.entries {
                                match entry.parse_status.as_str() {
                                    "parsed" => state.odds_parsed += 1,
                                    "non_odds" => state.odds_text += 1,
                                    _ => state.odds_review += 1,
                                }
                            }
                        }
                    }
                    Err(error) => {
                        if matches!(
                            error.code,
                            "cancelled"
                                | "rate_limited"
                                | "access_denied"
                                | "session_expired"
                                | "database"
                        ) {
                            return Err(error);
                        }
                        persistence::failure(db, run, Some(id), &error)?;
                        state.errors += 1;
                    }
                }
                state.processed += 1;
                progress(&state);
            }
        }
        Ok(())
    })();
    state.status = match &outcome {
        Ok(()) if state.errors == 0 => "complete",
        Ok(()) => "partial",
        Err(e) if e.code == "cancelled" => "cancelled",
        Err(_) => "failed",
    }
    .into();
    if let Err(error) = &outcome {
        if error.code != "cancelled" {
            persistence::failure(db, run, None, error)?;
            state.errors += 1;
        }
    }
    persistence::finish(db, run, &state)?;
    progress(&state);
    // Run status + persisted error records are returned even for partial/fatal
    // failures so callers can refresh the saved catalog and review diagnostics.
    Ok(state)
}
