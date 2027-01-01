//! Owner-selected COMC player policy. Selection runs before any sales lookup.
use crate::InventoryError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod listings;
mod matching;
mod scoring;
pub use listings::{Listings, PriceLevel};
pub use scoring::{Confidence, Score, Status, WatchRow};
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tier {
    Superstar,
    Lower,
    Discovery,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Match {
    pub player: String,
    pub tier: Tier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Band {
    pub min_cents: i64,
    pub max_cents: i64,
}

impl Band {
    fn validate(self) -> Result<(), InventoryError> {
        if !(0..=1_000_000_000).contains(&self.max_cents)
            || !(0..=self.max_cents).contains(&self.min_cents)
        {
            return Err(InventoryError::Invalid(
                "Enter nonnegative USD bounds with minimum at most maximum.",
            ));
        }
        Ok(())
    }

    fn accepts(self, cents: i64) -> bool {
        (self.min_cents..=self.max_cents).contains(&cents)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Player {
    pub name: String,
    pub aliases: Vec<String>,
    pub tier: Tier,
    pub enabled: bool,
    pub min_cents: Option<i64>,
    pub max_cents: Option<i64>,
    pub season: String,
    pub set: String,
    pub parallel: String,
    pub grade: String,
    pub rookie: bool,
    pub auto: bool,
    pub serial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatchConfig {
    pub players: Vec<Player>,
    pub superstar: Band,
    pub lower: Band,
    /// Additional acquisition charge per card. None means the total is unconfirmed.
    pub buyer_fee_cents: Option<i64>,
    pub selling_fee_bps: u16,
    pub minimum_comps: u16,
    pub minimum_profit_cents: i64,
    pub minimum_roi_bps: u32,
    pub lookback_days: u16,
    pub ttl_hours: u16,
    pub schedule_hours: Option<u16>,
    pub discovery_enabled: bool,
    pub discovery_limit: u16,
    pub discovery_hours: Option<u16>,
}

impl Default for WatchConfig {
    fn default() -> Self {
        let players = [
            "Macklin Celebrini",
            "Connor McDavid",
            "Sidney Crosby",
            "Alex Ovechkin",
            "Auston Matthews",
        ]
        .into_iter()
        .map(|name| Player {
            name: name.into(),
            aliases: if name == "Alex Ovechkin" {
                vec!["Alexander Ovechkin".into()]
            } else {
                vec![]
            },
            tier: Tier::Superstar,
            enabled: true,
            min_cents: None,
            max_cents: None,
            season: String::new(),
            set: String::new(),
            parallel: String::new(),
            grade: String::new(),
            rookie: false,
            auto: false,
            serial: false,
        })
        .collect();
        Self {
            players,
            superstar: Band {
                min_cents: 450,
                max_cents: 550,
            },
            lower: Band {
                min_cents: 250,
                max_cents: 500,
            },
            buyer_fee_cents: None,
            selling_fee_bps: 500,
            minimum_comps: 3,
            minimum_profit_cents: 200,
            minimum_roi_bps: 2500,
            lookback_days: 30,
            ttl_hours: 24,
            schedule_hours: None,
            discovery_enabled: false,
            discovery_limit: 25,
            discovery_hours: None,
        }
    }
}

/// Build the normalized alias map once for a whole batch, including disabled names
/// so they cannot reappear as discovery suggestions.
pub struct WatchPolicy<'a> {
    config: &'a WatchConfig,
    names: HashMap<String, usize>,
    bands: Vec<Band>,
}

impl WatchConfig {
    fn band(&self, player: &Player) -> Band {
        let shared = match player.tier {
            Tier::Superstar => self.superstar,
            Tier::Lower | Tier::Discovery => self.lower,
        };
        Band {
            min_cents: player.min_cents.unwrap_or(shared.min_cents),
            max_cents: player.max_cents.unwrap_or(shared.max_cents),
        }
    }

    pub fn validate(&self) -> Result<(), InventoryError> {
        self.policy().map(|_| ())
    }

    pub fn policy(&self) -> Result<WatchPolicy<'_>, InventoryError> {
        self.superstar.validate()?;
        self.lower.validate()?;
        if self
            .buyer_fee_cents
            .is_some_and(|fee| !(0..=1_000_000_000).contains(&fee))
            || self.selling_fee_bps > 10_000
            || !(1..=1000).contains(&self.minimum_comps)
            || !(0..=1_000_000_000).contains(&self.minimum_profit_cents)
            || self.minimum_roi_bps > 1_000_000
            || !(1..=365).contains(&self.lookback_days)
        {
            return Err(InventoryError::Invalid(
                "Check buyer costs, selling fee, opportunity thresholds and sale window.",
            ));
        }
        if !(1..=720).contains(&self.ttl_hours)
            || self
                .schedule_hours
                .is_some_and(|hours| !(1..=168).contains(&hours))
            || !(1..=100).contains(&self.discovery_limit)
            || self.discovery_hours.is_some_and(|hours| {
                !(24..=8760).contains(&hours) || hours < self.schedule_hours.unwrap_or(0) * 4
            })
        {
            return Err(InventoryError::Invalid("Check refresh intervals and discovery limit. Schedule discovery at least four times less often and at most daily."));
        }
        if self.players.len() > 250 {
            return Err(InventoryError::Invalid("Select at most 250 players."));
        }
        let mut names = HashMap::new();
        let mut bands = Vec::new();
        let valid_text =
            |value: &str| value.chars().count() <= 100 && !value.chars().any(char::is_control);
        for (index, player) in self.players.iter().enumerate() {
            if player.tier == Tier::Discovery
                || player.aliases.len() > 12
                || [&player.season, &player.set, &player.parallel, &player.grade]
                    .iter()
                    .any(|value| !valid_text(value))
            {
                return Err(InventoryError::Invalid("Choose a watchlist tier, up to 12 aliases and filters of at most 100 characters."));
            }
            let band = self.band(player);
            band.validate()?;
            if player.enabled && !bands.contains(&band) {
                bands.push(band);
            }
            for name in std::iter::once(&player.name).chain(&player.aliases) {
                let key = matching::normalize(name);
                if !valid_text(name)
                    || !matching::full_name(name)
                    || name.contains([',', '/', '&', '|'])
                {
                    return Err(InventoryError::Invalid("Use a full player name of at most 100 characters for each entry and alias."));
                }
                if names.insert(key, index).is_some_and(|prior| prior != index) {
                    return Err(InventoryError::Invalid(
                        "Each normalized name or alias may belong to only one player.",
                    ));
                }
            }
        }
        Ok(WatchPolicy {
            config: self,
            names,
            bands,
        })
    }
}
