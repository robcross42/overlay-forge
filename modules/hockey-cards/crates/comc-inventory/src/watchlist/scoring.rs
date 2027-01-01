use super::{Match, PriceLevel, WatchConfig};
use crate::{
    activity::calendar_day,
    market::MarketCard,
    sales::{CardReference, SalesHistory, SavedSalePrice},
    InventoryError,
};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchRow {
    pub observed_at: String,
    pub price_levels: Vec<PriceLevel>,
    pub listings_at: Option<String>,
    pub matches: Vec<Match>,
    pub card: MarketCard,
    pub score: Score,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Candidate,
    Review,
    InsufficientComps,
    MissingCosts,
    Stale,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    Low,
    Medium,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub buyer_cost_cents: Option<i64>,
    pub price_change_cents: Option<i64>,
    pub comps: usize,
    pub median_cents: Option<i64>,
    pub latest_cents: Option<i64>,
    pub latest_max_cents: Option<i64>,
    pub latest_date: Option<String>,
    pub days_since_sale: Option<u32>,
    pub sales_per30_days: f64,
    pub profit_cents: Option<i64>,
    pub roi_bps: Option<i64>,
    pub fresh: bool,
    pub status: Status,
    pub confidence: Confidence,
}

impl WatchConfig {
    pub fn row(
        &self,
        db: &Connection,
        card: MarketCard,
        matches: Vec<Match>,
        today: &str,
        fresh: bool,
        previous_ask: Option<i64>,
    ) -> Result<WatchRow, InventoryError> {
        let reference = CardReference::from_market_url(&card.source_url)?;
        // The Recent Sales rows do not identify individual serials. A print run
        // (/99) is a variant attribute, but a particular copy (12/99) is not.
        let numbered_copy = card.title.split_whitespace().any(|token| {
            token
                .trim_matches(['[', ']', '(', ')', '#'])
                .split_once('/')
                .is_some_and(|(number, run)| {
                    number.parse::<u32>().is_ok() && run.parse::<u32>().is_ok()
                })
        });
        let prices = if numbered_copy {
            vec![]
        } else {
            SalesHistory::exact_prices(db, &reference)?
        };
        let day = calendar_day(today).ok_or(InventoryError::Invalid("Invalid scoring date."))?;
        let ask = card
            .asking_cents
            .ok_or(InventoryError::Invalid("Missing watchlist ask."))?;
        let score = self.score(ask, &prices, day, fresh, previous_ask);
        Ok(WatchRow {
            observed_at: String::new(),
            price_levels: Vec::new(),
            listings_at: None,
            matches,
            card,
            score,
        })
    }

    fn score(
        &self,
        ask: i64,
        sales: &[SavedSalePrice],
        today: u32,
        fresh: bool,
        previous_ask: Option<i64>,
    ) -> Score {
        let mut prices = Vec::new();
        let mut latest = None::<(u32, &str, i64, i64)>;
        for sale in sales {
            let Some(age) = calendar_day(&sale.sold_on).and_then(|sold| today.checked_sub(sold))
            else {
                continue;
            };
            if age < u32::from(self.lookback_days) {
                prices.push(sale.price_cents);
            }
            match &mut latest {
                Some((days, _, low, high)) if age == *days => {
                    *low = (*low).min(sale.price_cents);
                    *high = (*high).max(sale.price_cents);
                }
                Some((days, ..)) if age > *days => (),
                _ => latest = Some((age, &sale.sold_on, sale.price_cents, sale.price_cents)),
            }
        }
        prices.sort_unstable();
        let comps = prices.len();
        let median_cents =
            (comps > 0).then(|| (prices[(comps - 1) / 2] + prices[comps / 2] + 1) / 2);
        let buyer_cost_cents = self.buyer_fee_cents.map(|extra| ask + extra);
        let enough = comps >= usize::from(self.minimum_comps);
        let mut profit_cents = None;
        let mut roi_bps = None;
        let status = if !enough {
            Status::InsufficientComps
        } else if !fresh {
            Status::Stale
        } else if let (Some(median), Some(cost)) = (median_cents, buyer_cost_cents) {
            // COMC credit only. Round the fee to the nearest cent once.
            let fee = (median * i64::from(self.selling_fee_bps) + 5000) / 10000;
            let profit = median - fee - cost;
            profit_cents = Some(profit);
            if cost > 0 {
                roi_bps = Some((profit * 10000 + profit.signum() * (cost / 2)) / cost);
            }
            // Compare the unrounded return, including at a threshold boundary.
            if cost > 0
                && profit >= self.minimum_profit_cents
                && profit * 10000 >= cost * i64::from(self.minimum_roi_bps)
            {
                Status::Candidate
            } else {
                Status::Review
            }
        } else {
            Status::MissingCosts
        };
        Score {
            buyer_cost_cents,
            price_change_cents: previous_ask.map(|prior| ask - prior),
            comps,
            median_cents,
            latest_cents: latest.map(|(_, _, low, _)| low),
            latest_max_cents: latest.map(|(_, _, _, high)| high),
            latest_date: latest.map(|(_, date, ..)| date.to_owned()),
            days_since_sale: latest.map(|(days, ..)| days),
            sales_per30_days: comps as f64 * 30.0 / f64::from(self.lookback_days),
            profit_cents,
            roi_bps,
            fresh,
            status,
            confidence: if fresh && enough && comps >= 3 {
                Confidence::Medium
            } else {
                Confidence::Low
            },
        }
    }
}
