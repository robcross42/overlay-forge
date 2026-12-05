//! Decision rules for the owner-run, read-only COMC trial.
use crate::{
    market::{ListingFormat, MarketCard, MarketView},
    sales::CardReference,
    InventoryError,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use url::Url;

pub const MAX_WATCHLIST: usize = 25;
pub const MAX_PAGES: u8 = 5;
pub const PAPER_LIMIT: usize = 10;
const MIN_PROFIT: i64 = 200;
const SELLING_FEE_PERCENT: i64 = 5;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct YoungGun {
    source_url: String,
    season: String,
    set: String,
    number: String,
    subject: String,
    catalog_id: String,
}

impl YoungGun {
    pub fn from_url(source: &str) -> Option<Self> {
        let reference = CardReference::from_market_url(source).ok()?;
        let source_url = reference.source_url?;
        let url = Url::parse(&source_url).ok()?;
        let parts = url.path_segments()?.collect::<Vec<_>>();
        let ["Cards", "Hockey", season, set, number, subject, _] = parts.as_slice() else {
            return None;
        };
        let (start, end) = season.split_once('-')?;
        let year: u16 = start.parse().ok()?;
        let next: u16 = end.parse().ok()?;
        if start.len() != 4
            || end.len() != 2
            || !(1990..=2100).contains(&year)
            || (year + 1) % 100 != next
            || !matches!(
                *set,
                "Upper_Deck_Series_1_-_Base"
                    | "Upper_Deck_Series_2_-_Base"
                    | "Upper_Deck_Extended_Series_-_Base"
            )
            || number.is_empty()
            || !number.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let player = subject.strip_prefix("Young_Guns_-_")?;
        if player.is_empty()
            || player.to_ascii_lowercase().contains("checklist")
            || player.contains("_/_")
            || player.contains("%2F")
            || player.contains("%2f")
        {
            return None;
        }
        Some(Self {
            source_url,
            season: (*season).into(),
            set: (*set).into(),
            number: (*number).into(),
            subject: (*subject).into(),
            catalog_id: reference.catalog_id,
        })
    }

    pub fn url(&self) -> &str {
        &self.source_url
    }

    pub fn label(&self) -> String {
        let set = self.set.trim_end_matches("_-_Base").replace('_', " ");
        let subject = self
            .subject
            .trim_start_matches("Young_Guns_-_")
            .replace('_', " ");
        format!("{} {} #{} · {}", self.season, set, self.number, subject)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrialInput {
    pub day: String,
    pub minimum_cents: i64,
    pub maximum_cents: i64,
    pub selected_urls: Vec<String>,
}

impl TrialInput {
    pub fn validate(&self) -> Result<TrialWindow, InventoryError> {
        if !(300..=1_000).contains(&self.minimum_cents)
            || !(self.minimum_cents..=1_000).contains(&self.maximum_cents)
            || self.selected_urls.len() > MAX_WATCHLIST
            || self
                .selected_urls
                .iter()
                .any(|url| YoungGun::from_url(url).is_none())
        {
            return Err(InventoryError::Invalid("Select up to 25 exact base Young Guns and a USD acquisition range between $3 and $10."));
        }
        TrialWindow::new(&self.day)
    }
}

pub struct TrialWindow {
    pub day: String,
    pub since: String,
    recent_since: String,
}

impl TrialWindow {
    pub fn new(day: &str) -> Result<Self, InventoryError> {
        let db = Connection::open_in_memory()?;
        let dates = db.query_row(
            "SELECT date(?1, '+0 days'), date(?1, '-29 days'), date(?1, '-13 days')",
            [day],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let (Some(normalized), Some(since), Some(recent_since)) = dates else {
            return Err(InventoryError::Invalid(
                "Invalid Quick Flip observation date.",
            ));
        };
        if normalized != day || !("2000-01-01"..="2100-12-31").contains(&day) {
            return Err(InventoryError::Invalid(
                "Invalid Quick Flip observation date.",
            ));
        }
        Ok(Self {
            day: normalized,
            since,
            recent_since,
        })
    }
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PriceBasis {
    SellerAsk,
    BuyerFacing {
        #[serde(rename = "handlingCents")]
        handling_cents: i64,
    },
}

impl PriceBasis {
    fn seller_ask(&self, displayed: i64) -> Option<i64> {
        let included = match self {
            Self::SellerAsk => 0,
            Self::BuyerFacing { handling_cents } if *handling_cents > 0 => *handling_cents,
            Self::BuyerFacing { .. } => return None,
        };
        if !(1..=1_000_000_000).contains(&displayed) {
            return None;
        }
        displayed.checked_sub(included).filter(|amount| *amount > 0)
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparableSale {
    pub sold_on: String,
    pub price_cents: i64,
    pub grade_notes: String,
    pub transaction: String,
    pub basis: Option<PriceBasis>,
}

impl ComparableSale {
    fn fixed_raw(&self) -> bool {
        self.grade_notes.is_empty()
            && matches!(self.transaction.as_str(), "Fixed Price" | "On Sale")
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyForSale {
    item_id: String,
    displayed_cents: i64,
    acquisition_cents: Option<i64>,
    basis: Option<PriceBasis>,
    own: bool,
    listed_at: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardEvidence {
    pub sales: Vec<ComparableSale>,
    pub sales_complete: bool,
    pub copies: Vec<CopyForSale>,
    pub copies_complete: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleTarget {
    pub sales_count: usize,
    pub last_sale: String,
    pub resale_ask_cents: i64,
    pub raw_median_cents: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Reason {
    #[serde(rename = "Outside base Young Guns scope")]
    OutOfScope,
    #[serde(rename = "Outside the verified watchlist")]
    OutsideWatchlist,
    #[serde(rename = "Auction or unverified listing format")]
    Format,
    #[serde(rename = "Insufficient data · 30-day sales coverage")]
    Coverage,
    #[serde(rename = "Fewer than three comparable sales or none in the last 14 days")]
    Activity,
    #[serde(rename = "Insufficient data · Recent Sales price basis")]
    SalesBasis,
    #[serde(rename = "Insufficient data · acquisition price or copy identity")]
    BuyBasis,
    #[serde(rename = "Outside acquisition range")]
    AcquisitionRange,
    #[serde(rename = "Estimated profit below $2")]
    Profit,
    #[serde(rename = "Insufficient data · comparable competing copies")]
    CompetitionUnknown,
    #[serde(rename = "More than two competing copies")]
    Competition,
    #[serde(rename = "Your own listing")]
    Own,
}

fn median(mut cents: Vec<i64>) -> i64 {
    cents.sort_unstable();
    (cents[(cents.len() - 1) / 2] + cents[cents.len() / 2]) / 2
}

impl CardEvidence {
    fn comparables(&self, window: &TrialWindow) -> Result<Vec<&ComparableSale>, Reason> {
        if !self.sales_complete {
            return Err(Reason::Coverage);
        }
        let sales = self
            .sales
            .iter()
            .filter(|sale| {
                sale.fixed_raw() && sale.sold_on >= window.since && sale.sold_on <= window.day
            })
            .collect::<Vec<_>>();
        if sales.len() < 3 || !sales.iter().any(|sale| sale.sold_on >= window.recent_since) {
            return Err(Reason::Activity);
        }
        Ok(sales)
    }

    pub fn activity(&self, window: &TrialWindow) -> Result<(usize, String), Reason> {
        let sales = self.comparables(window)?;
        let latest = sales
            .iter()
            .map(|sale| sale.sold_on.as_str())
            .max()
            .ok_or(Reason::Activity)?;
        Ok((sales.len(), latest.into()))
    }

    pub fn target(&self, window: &TrialWindow) -> Result<SaleTarget, Reason> {
        let sales = self.comparables(window)?;
        let last_sale = sales
            .iter()
            .map(|sale| sale.sold_on.as_str())
            .max()
            .ok_or(Reason::Activity)?;
        let asks = sales
            .iter()
            .map(|sale| sale.basis.as_ref()?.seller_ask(sale.price_cents))
            .collect::<Option<Vec<_>>>()
            .ok_or(Reason::SalesBasis)?;
        Ok(SaleTarget {
            last_sale: last_sale.into(),
            sales_count: sales.len(),
            resale_ask_cents: median(asks),
            raw_median_cents: median(sales.iter().map(|sale| sale.price_cents).collect()),
        })
    }

    /// Evaluate a specific observable copy. A catalog tile can report a minimum without
    /// identifying the underlying copy, so a tied minimum is not a verified candidate.
    fn decide(
        &self,
        listed: &MarketCard,
        target: &SaleTarget,
        input: &TrialInput,
    ) -> Result<QualifiedCopy, Reason> {
        let mut matches = self
            .copies
            .iter()
            .filter(|copy| Some(copy.displayed_cents) == listed.asking_cents);
        let candidate = matches
            .next()
            .filter(|_| matches.next().is_none())
            .ok_or(Reason::BuyBasis)?;
        if candidate.own {
            return Err(Reason::Own);
        }
        let cost = candidate
            .acquisition_cents
            .filter(|cost| *cost == candidate.displayed_cents)
            .ok_or(Reason::BuyBasis)?;
        if !(input.minimum_cents..=input.maximum_cents).contains(&cost) {
            return Err(Reason::AcquisitionRange);
        }
        // Round the estimated credit down to the nearest cent.
        let net = target.resale_ask_cents * (100 - SELLING_FEE_PERCENT) / 100;
        let profit = net - cost;
        if profit < MIN_PROFIT {
            return Err(Reason::Profit);
        }
        let mut competitors = 0;
        let mut unknown = false;
        let mut seen = HashSet::new();
        for copy in &self.copies {
            if !seen.insert(copy.item_id.as_str()) {
                unknown = true;
            }
            if copy.item_id == candidate.item_id || copy.own {
                continue;
            }
            match copy
                .basis
                .as_ref()
                .and_then(|basis| basis.seller_ask(copy.displayed_cents))
            {
                Some(ask) if ask <= target.resale_ask_cents => competitors += 1,
                Some(_) => {}
                None => unknown = true,
            }
        }
        if competitors > 2 {
            return Err(Reason::Competition);
        }
        if unknown
            || !(self.copies_complete
                || listed.copies_for_sale == u32::try_from(self.copies.len()).ok())
        {
            return Err(Reason::CompetitionUnknown);
        }
        Ok(QualifiedCopy {
            item_id: candidate.item_id.clone(),
            listed_at: candidate.listed_at.clone(),
            cost_cents: cost,
            profit_cents: profit,
            max_buy_cents: net - MIN_PROFIT,
            competitors,
        })
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct QualifiedCopy {
    pub item_id: String,
    listed_at: Option<String>,
    cost_cents: i64,
    profit_cents: i64,
    max_buy_cents: i64,
    competitors: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub title: String,
    pub source_url: String,
    pub displayed_cents: Option<i64>,
    pub reason: Option<Reason>,
    pub target: Option<SaleTarget>,
    pub copy: Option<QualifiedCopy>,
}

pub fn decisions(
    pages: &[MarketView],
    evidence: &BTreeMap<String, CardEvidence>,
    window: &TrialWindow,
    input: &TrialInput,
) -> Vec<Decision> {
    let mut seen = HashSet::new();
    pages
        .iter()
        .flat_map(|page| &page.cards)
        .filter_map(|listing| {
            if !seen.insert(&listing.source_url) {
                return None;
            }
            let analysis = if YoungGun::from_url(&listing.source_url).is_none() {
                Err(Reason::OutOfScope)
            } else if listing.format != ListingFormat::FixedPrice {
                Err(Reason::Format)
            } else {
                evidence
                    .get(&listing.source_url)
                    .ok_or(Reason::OutsideWatchlist)
                    .and_then(|data| data.target(window).map(|target| (data, target)))
            };
            let (target, outcome) = match analysis {
                Ok((data, target)) => {
                    let outcome = data.decide(listing, &target, input);
                    (Some(target), outcome)
                }
                Err(reason) => (None, Err(reason)),
            };
            let (reason, copy) = match outcome {
                Ok(copy) => (None, Some(copy)),
                Err(reason) => (Some(reason), None),
            };
            Some(Decision {
                title: listing.title.clone(),
                source_url: listing.source_url.clone(),
                displayed_cents: listing.asking_cents,
                reason,
                target,
                copy,
            })
        })
        .collect()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperCopy {
    pub day: String,
    pub title: String,
    pub source_url: String,
    pub item_id: String,
    pub resale_ask_cents: i64,
}

impl PaperCopy {
    pub fn from_decision(decision: &Decision, day: &str) -> Option<Self> {
        Some(Self {
            day: day.into(),
            title: decision.title.clone(),
            source_url: decision.source_url.clone(),
            item_id: decision.copy.as_ref()?.item_id.clone(),
            resale_ask_cents: decision.target.as_ref()?.resale_ask_cents,
        })
    }

    pub fn review(
        &self,
        day: &str,
        evidence: Option<&CardEvidence>,
    ) -> Result<PaperReview, InventoryError> {
        let db = Connection::open_in_memory()?;
        let (week, fortnight): (String, String) = db.query_row(
            "SELECT date(?1, '+7 days'), date(?1, '+14 days')",
            [&self.day],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let check = |due: &str| {
            if day < due {
                return "Pending";
            }
            let Some(evidence) = evidence else {
                return "Insufficient data";
            };
            let end = due.min(day);
            let sales = evidence.sales.iter().filter(|sale| {
                sale.fixed_raw()
                    && sale.sold_on.as_str() > self.day.as_str()
                    && sale.sold_on.as_str() <= end
            });
            let mut unknown = !evidence.sales_complete;
            for sale in sales {
                match sale
                    .basis
                    .as_ref()
                    .and_then(|basis| basis.seller_ask(sale.price_cents))
                {
                    Some(price) if price >= self.resale_ask_cents => return "Demand observed",
                    Some(_) => {}
                    None => unknown = true,
                }
            }
            if unknown {
                "Insufficient data"
            } else {
                "No sale at target observed"
            }
        };
        Ok(PaperReview {
            week_one: check(&week),
            week_two: check(&fortnight),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperReview {
    week_one: &'static str,
    week_two: &'static str,
}

#[cfg(test)]
mod tests;
