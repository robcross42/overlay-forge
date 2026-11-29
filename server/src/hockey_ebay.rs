use axum::{
    extract::{FromRequest, Request, State},
    http::StatusCode,
    Json,
};
use reqwest::{blocking::Client, Url};
use serde::{Deserialize, Serialize};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

use crate::{error::ApiError, routes, Shared};

const SEARCH_URL: &str = "https://api.ebay.com/buy/browse/v1/item_summary/search";
const TOKEN_URL: &str = "https://api.ebay.com/identity/v1/oauth2/token";

pub struct EbayAuctions {
    client_id: String,
    client_secret: Zeroizing<String>,
    token: Mutex<Option<CachedToken>>,
}

struct CachedToken {
    value: Zeroizing<String>,
    refresh_at: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct SearchInput {
    keywords: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchResponse {
    #[serde(default)]
    item_summaries: Vec<ItemSummary>,
}

#[derive(Deserialize, Serialize)]
struct Money {
    value: String,
    currency: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShippingOption {
    shipping_cost: Option<Money>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemSummary {
    item_id: String,
    title: String,
    item_web_url: String,
    item_end_date: Option<String>,
    current_bid_price: Option<Money>,
    bid_count: Option<u32>,
    condition: Option<String>,
    #[serde(default)]
    shipping_options: Vec<ShippingOption>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Auction {
    item_id: String,
    title: String,
    url: String,
    ends_at: Option<String>,
    current_bid: Option<Money>,
    bid_count: Option<u32>,
    condition: Option<String>,
    shipping: Option<Money>,
}

impl ItemSummary {
    fn into_auction(self) -> Option<Auction> {
        let url = Url::parse(&self.item_web_url).ok()?;
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some("www.ebay.com" | "ebay.com"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !url.path().starts_with("/itm/")
        {
            return None;
        }
        Some(Auction {
            item_id: self.item_id,
            title: self.title,
            url: url.into(),
            ends_at: self.item_end_date,
            current_bid: self.current_bid_price,
            bid_count: self.bid_count,
            condition: self.condition,
            shipping: self
                .shipping_options
                .into_iter()
                .find_map(|option| option.shipping_cost),
        })
    }
}

impl EbayAuctions {
    pub fn from_environment() -> Option<Self> {
        let client_id = std::env::var("OVERLAY_FORGE_EBAY_CLIENT_ID").ok()?;
        let client_secret = Zeroizing::new(std::env::var("OVERLAY_FORGE_EBAY_CLIENT_SECRET").ok()?);
        if client_id.trim().is_empty() || client_secret.trim().is_empty() {
            return None;
        }
        Some(Self {
            client_id,
            client_secret,
            token: Mutex::new(None),
        })
    }

    fn access_token(&self, http: &Client) -> Result<Zeroizing<String>, ApiError> {
        let mut cached = self.token.lock().map_err(|_| ApiError::unavailable())?;
        if let Some(token) = cached
            .as_ref()
            .filter(|token| Instant::now() < token.refresh_at)
        {
            return Ok(token.value.clone());
        }

        let requested_at = Instant::now();
        let response = http
            .post(TOKEN_URL)
            .basic_auth(&self.client_id, Some(self.client_secret.as_str()))
            .form(&[
                ("grant_type", "client_credentials"),
                ("scope", "https://api.ebay.com/oauth/api_scope"),
            ])
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::json::<TokenResponse>)
            .map_err(|_| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    "Could not authenticate with eBay. Check the server's application credentials.",
                )
            })?;
        let value = Zeroizing::new(response.access_token);
        let refresh_at =
            requested_at + Duration::from_secs(response.expires_in.min(86_400).saturating_sub(60));
        *cached = Some(CachedToken {
            value: value.clone(),
            refresh_at,
        });
        Ok(value)
    }

    fn search(&self, http: &Client, keywords: &str) -> Result<Vec<Auction>, ApiError> {
        let token = self.access_token(http)?;
        let response = http
            .get(SEARCH_URL)
            .bearer_auth(token.as_str())
            .header("X-EBAY-C-MARKETPLACE-ID", "EBAY_US")
            .header(
                "X-EBAY-C-ENDUSERCTX",
                "contextualLocation=country%3DUS%2Czip%3D98001",
            )
            .query(&[
                ("q", keywords),
                ("category_ids", "261328"),
                (
                    "filter",
                    "buyingOptions:{AUCTION},deliveryCountry:US,deliveryPostalCode:98001",
                ),
                ("sort", "endingSoonest"),
                ("limit", "25"),
            ])
            .send()
            .map_err(|_| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    "Could not reach eBay auction search.",
                )
            })?;

        match response.status() {
            reqwest::StatusCode::UNAUTHORIZED => {
                let mut cached = self.token.lock().map_err(|_| ApiError::unavailable())?;
                if cached
                    .as_ref()
                    .is_some_and(|cached| cached.value.as_str() == token.as_str())
                {
                    *cached = None;
                }
                return Err(ApiError(
                    StatusCode::BAD_GATEWAY,
                    "eBay rejected the search token. Try again.",
                ));
            }
            reqwest::StatusCode::FORBIDDEN => {
                return Err(ApiError(
                    StatusCode::BAD_GATEWAY,
                    "eBay denied Browse API access. Check production approval.",
                ));
            }
            reqwest::StatusCode::TOO_MANY_REQUESTS => {
                return Err(ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "eBay's request limit was reached. Try again later.",
                ));
            }
            _ => {}
        }

        let results = response
            .error_for_status()
            .and_then(reqwest::blocking::Response::json::<SearchResponse>)
            .map_err(|_| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    "eBay could not complete the auction search.",
                )
            })?;
        Ok(results
            .item_summaries
            .into_iter()
            .filter_map(ItemSummary::into_auction)
            .collect())
    }
}

pub async fn search(
    State(state): State<Shared>,
    request: Request,
) -> Result<Json<Vec<Auction>>, ApiError> {
    let (_, session) = routes::authorize_write(&state, request.headers())?;
    if !routes::hockey_inventory_allowed(&state, &session) {
        return Err(ApiError::forbidden());
    }
    if state.hockey_ebay.is_none() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "eBay auction search is unavailable until the server is configured.",
        ));
    }
    let Json(input) = Json::<SearchInput>::from_request(request, &state)
        .await
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid auction search request."))?;
    let keywords = input.keywords.trim();
    if keywords.is_empty()
        || keywords.chars().count() > 100
        || keywords.chars().any(char::is_control)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enter 1 to 100 characters for the card search.",
        ));
    }
    let keywords = keywords.to_owned();
    let permit = state
        .workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let provider = state
            .hockey_ebay
            .as_ref()
            .ok_or_else(ApiError::unavailable)?;
        provider.search(&state.http, &keywords).map(Json)
    })
    .await
    .map_err(|_| ApiError::unavailable())?
}
