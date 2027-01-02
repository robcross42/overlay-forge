//! First-page Buy Now offers for one exact COMC card and condition.
use crate::InventoryError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    id: String,
    cents: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", deny_unknown_fields)]
pub enum Listings {
    Verified { offers: Vec<Offer> },
    SoldOut,
    Unverified,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceLevel {
    pub cents: i64,
    pub copies: u32,
}

impl Listings {
    pub(crate) fn levels(&self) -> Result<Vec<PriceLevel>, InventoryError> {
        let Self::Verified { offers } = self else {
            return Ok(Vec::new());
        };
        let mut seen = HashSet::new();
        let mut levels = BTreeMap::new();
        if !(1..=500).contains(&offers.len()) {
            return Err(InventoryError::Invalid("Invalid COMC offer count."));
        }
        for offer in offers {
            if !(1..=20).contains(&offer.id.len())
                || !offer.id.bytes().all(|b| b.is_ascii_digit())
                || !seen.insert(&offer.id)
                || !(1..=1_000_000_000).contains(&offer.cents)
            {
                return Err(InventoryError::Invalid("Invalid COMC fixed-price listing."));
            }
            *levels.entry(offer.cents).or_default() += 1;
        }
        Ok(levels
            .into_iter()
            .map(|(cents, copies)| PriceLevel { cents, copies })
            .collect())
    }
}
