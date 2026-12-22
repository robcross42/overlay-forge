//! Filters owner-provided public market snapshots without connecting to COMC.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::RwLock,
};

use crate::{sales::CardReference, InventoryError};

/// A live auction result may need a paced catalogue lookup.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuctionListing {
    pub catalog_id: String,
    pub listing_url: String,
    pub title: String,
    pub bid_cents: Option<i64>,
    pub captured_at: String,
}

pub fn valid_auction_url(input: &str) -> bool {
    if input.len() > 2048 {
        return false;
    }
    let Ok(url) = url::Url::parse(input) else { return false };
    if url.origin().ascii_serialization() != "https://www.comc.com"
        || !url.username().is_empty() || url.password().is_some()
        || url.query().is_some() || url.fragment().is_some()
    {
        return false;
    }
    let parts: Vec<_> = url.path_segments().into_iter().flatten().collect();
    matches!(parts.as_slice(), ["Promotions", "eBay_Auction", seller, "eBay_Auction", id]
        if !seller.is_empty() && !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit()))
}

impl AuctionListing {
    pub(crate) fn validate(&self) -> Result<(), InventoryError> {
        if !valid_auction_url(&self.listing_url)
            || self.catalog_id.is_empty() || self.catalog_id.len() > 32
            || !self.catalog_id.bytes().all(|b| b.is_ascii_digit())
            || self.title.trim().is_empty() || self.title.len() > 450
            || self.title.chars().any(char::is_control)
            || self.bid_cents.is_some_and(|price| !(0..=1_000_000_000).contains(&price))
            || self.captured_at.is_empty() || self.captured_at.len() > 35
            || !self.captured_at.bytes().all(|b| b.is_ascii_digit() || b"-T:+.Z".contains(&b))
        {
            return Err(InventoryError::Invalid("Invalid COMC auction listing."));
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketCard {
    pub(crate) title: String,
    pub(crate) source_url: String,
    pub(crate) copies_for_sale: Option<u32>,
    pub(crate) format: ListingFormat,
    pub(crate) asking_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) research: Option<ResearchMetadata>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ListingFormat {
    FixedPrice,
    Auction,
    Unknown,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ResearchMetadata {
    pub rc: Option<bool>,
    pub ry: Option<bool>,
    pub numbered: Option<bool>,
    pub print_run: Option<u32>,
    pub season: Option<String>,
    pub player: Option<String>,
    pub set: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketView {
    pub(crate) captured_at: String,
    pub(crate) cards: Vec<MarketCard>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketSnapshot {
    hockey: MarketView,
    recently_added: MarketView,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarketSort {
    Hockey,
    RecentlyAdded,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketQuery {
    sort: MarketSort,
    hide_at: Option<u32>,
    hide_auctions: bool,
    min_asking: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketPage {
    captured_at: String,
    cards: Vec<MarketCard>,
    hidden_count: usize,
    unknown_count: usize,
}

impl MarketSnapshot {
    pub fn open(path: &Path) -> Result<Self, InventoryError> {
        let snapshot: Self = read_snapshot(path)?;
        snapshot.hockey.validate()?;
        snapshot.recently_added.validate()?;
        Ok(snapshot)
    }

    pub fn query(&self, query: MarketQuery) -> Result<MarketPage, InventoryError> {
        if query
            .hide_at
            .is_some_and(|limit| !(1..=1_000_000).contains(&limit))
        {
            return Err(InventoryError::Invalid(
                "Enter a copy threshold from 1 to 1,000,000.",
            ));
        }
        let min_asking = crate::cents(&query.min_asking)?;
        let view = match query.sort {
            MarketSort::Hockey => &self.hockey,
            MarketSort::RecentlyAdded => &self.recently_added,
        };
        let cards = view
            .cards
            .iter()
            .filter(|card| {
                if query.hide_auctions && card.format != ListingFormat::FixedPrice {
                    return false;
                }
                if min_asking
                    .zip(card.asking_cents)
                    .is_some_and(|(minimum, price)| price < minimum)
                {
                    return false;
                }
                query
                    .hide_at
                    .zip(card.copies_for_sale)
                    .is_none_or(|(limit, copies)| copies < limit)
            })
            .cloned()
            .collect::<Vec<_>>();
        Ok(MarketPage {
            captured_at: view.captured_at.clone(),
            hidden_count: view.cards.len() - cards.len(),
            unknown_count: cards
                .iter()
                .filter(|card| card.copies_for_sale.is_none())
                .count(),
            cards,
        })
    }
}

impl MarketView {
    pub fn card_count(&self) -> usize {
        self.cards.len()
    }

    pub(crate) fn validate(&self) -> Result<(), InventoryError> {
        if self.captured_at.is_empty()
            || self.captured_at.len() > 35
            || !self
                .captured_at
                .bytes()
                .all(|byte| byte.is_ascii_digit() || b"-T:+.Z".contains(&byte))
            || self.cards.is_empty()
            || self.cards.len() > 500
        {
            return Err(InventoryError::Invalid("Invalid COMC market snapshot."));
        }
        let mut ids = HashSet::new();
        for card in &self.cards {
            CardReference::from_market_url(&card.source_url)?;
            if card.research.as_ref().is_some_and(|metadata| {
                metadata.print_run.is_some_and(|run| run == 0)
                    || (metadata.numbered == Some(false) && metadata.print_run.is_some())
                    || [&metadata.season, &metadata.player, &metadata.set]
                        .into_iter()
                        .flatten()
                        .any(|value| {
                            value.trim().is_empty()
                                || value.len() > 200
                                || value.chars().any(char::is_control)
                        })
            }) || !ids.insert(&card.source_url)
                || card.title.trim().is_empty()
                || card.title.len() > 450
                || card.title.chars().any(char::is_control)
                || card
                    .asking_cents
                    .is_some_and(|price| !(0..=1_000_000_000).contains(&price))
                || card
                    .copies_for_sale
                    .is_some_and(|quantity| quantity == 0 || quantity > 1_000_000)
            {
                return Err(InventoryError::Invalid("Invalid COMC market snapshot."));
            }
        }
        Ok(())
    }
}

fn read_snapshot<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, InventoryError> {
    let meta = fs::metadata(path).map_err(|_| InventoryError::Unavailable)?;
    if !meta.is_file() || meta.len() > 1_048_576 {
        return Err(InventoryError::Unavailable);
    }
    let bytes = fs::read(path).map_err(|_| InventoryError::Unavailable)?;
    serde_json::from_slice(&bytes).map_err(|_| InventoryError::Unavailable)
}

pub struct MarketStore {
    snapshot: RwLock<MarketSnapshot>,
    recent_path: PathBuf,
}

impl MarketStore {
    pub fn new(mut seed: MarketSnapshot, recent_path: PathBuf) -> Self {
        if let Ok(recent) = read_snapshot::<MarketView>(&recent_path) {
            if recent.validate().is_ok() {
                seed.recently_added = recent;
            }
        }
        Self {
            snapshot: RwLock::new(seed),
            recent_path,
        }
    }

    pub fn query(&self, query: MarketQuery) -> Result<MarketPage, InventoryError> {
        self.snapshot
            .read()
            .map_err(|_| InventoryError::Unavailable)?
            .query(query)
    }

    pub(crate) fn recently_added(&self) -> Result<MarketView, InventoryError> {
        self.snapshot
            .read()
            .map(|snapshot| snapshot.recently_added.clone())
            .map_err(|_| InventoryError::Unavailable)
    }

    pub fn save_recently_added(&self, view: MarketView) -> Result<usize, InventoryError> {
        view.validate()?;
        let mut snapshot = self
            .snapshot
            .write()
            .map_err(|_| InventoryError::Unavailable)?;
        let data = serde_json::to_vec(&view).map_err(|_| InventoryError::Unavailable)?;
        let pending = self
            .recent_path
            .with_extension(format!("pending-{}", std::process::id()));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&pending)
            .map_err(|_| InventoryError::Unavailable)?;
        let written = file.write_all(&data).and_then(|()| file.sync_all());
        drop(file);
        if written
            .and_then(|()| fs::rename(&pending, &self.recent_path))
            .is_err()
        {
            let _ = fs::remove_file(&pending);
            return Err(InventoryError::Unavailable);
        }
        let count = view.cards.len();
        snapshot.recently_added = view;
        Ok(count)
    }
}
