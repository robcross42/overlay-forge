//! Plans a Recently Added page-one scan before any completed-sales lookups.
use crate::{
    market::{ListingFormat, MarketCard, MarketStore, MarketView, ResearchMetadata},
    sales::{CardReference, SaleRow, SalesHistory},
    InventoryError,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path, time::Duration};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResearchSource {
    Fixture,
    Saved,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Rookie {
    RcOnly,
    RcOrRy,
    RyOnly,
    Any,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResearchQuery {
    pub source: ResearchSource,
    rookie: Rookie,
    numbered_only: bool,
    max_copies: Option<u32>,
    pub lookup_cap: usize,
    season: String,
    player: String,
    set: String,
    condition: String,
    min_asking: String,
    max_asking: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchPage {
    pub source: ResearchSource,
    captured_at: String,
    pub rows: Vec<ResearchRow>,
    pub excluded: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRow {
    pub card: MarketCard,
    #[serde(skip)]
    reference: CardReference,
    condition: Option<String>,
    pub missing: Vec<&'static str>,
    pub result: SalesResult,
}

#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum SalesResult {
    NotFetched,
    LookupFailed,
    NoSalesReturned {
        observation: Observation,
        cached: bool,
    },
    SalesReturned {
        observation: Observation,
        cached: bool,
    },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub(crate) observed_at: String,
    pub(crate) source: String,
    pub(crate) condition: Option<String>,
    pub(crate) sales: Vec<SaleRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    page: MarketView,
    sales: Vec<(String, Vec<SaleRow>)>,
}

pub struct ResearchScan {
    pub page: ResearchPage,
    fixture: Option<Fixture>,
    remaining: usize,
}

impl ResearchScan {
    pub fn plan(
        query: ResearchQuery,
        market: Option<&MarketStore>,
    ) -> Result<Self, InventoryError> {
        let fields = [&query.season, &query.player, &query.set, &query.condition];
        if query.lookup_cap > 500
            || query.max_copies.is_some_and(|copies| copies > 1_000_000)
            || fields
                .iter()
                .any(|field| field.len() > 200 || field.chars().any(char::is_control))
        {
            return Err(InventoryError::Invalid("Enter a copy cap of 0–1,000,000, a lookup cap of 0–500, and filter text up to 200 characters."));
        }
        let min = crate::cents(&query.min_asking)?;
        let max = crate::cents(&query.max_asking)?;
        if min.zip(max).is_some_and(|(min, max)| min > max) {
            return Err(InventoryError::Invalid(
                "Minimum ask must be at most the maximum ask.",
            ));
        }
        let (view, fixture) = match query.source {
            ResearchSource::Fixture => {
                let fixture: Fixture = serde_json::from_str(include_str!("research_fixture.json"))
                    .map_err(|_| InventoryError::Unavailable)?;
                fixture.page.validate()?;
                (fixture.page.clone(), Some(fixture))
            }
            ResearchSource::Saved => {
                let view = market
                    .ok_or(InventoryError::Invalid(
                        "Configure a Recently Added market snapshot to scan saved data.",
                    ))?
                    .recently_added()?;
                (view, None)
            }
        };
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let mut excluded = 0;
        for mut card in view.cards {
            let reference = CardReference::from_market_url(&card.source_url)?;
            if !seen.insert(reference.research_key()) {
                continue;
            }
            let condition = reference.condition();
            let metadata = listing_metadata(&card);
            let rookie = match query.rookie {
                Rookie::Any => Some(true),
                Rookie::RcOnly => metadata.rc,
                Rookie::RyOnly => match (metadata.rc, metadata.ry) {
                    (Some(true), _) | (_, Some(false)) => Some(false),
                    (Some(false), Some(true)) => Some(true),
                    _ => None,
                },
                Rookie::RcOrRy => match (metadata.rc, metadata.ry) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
            };
            let ask = (card.format == ListingFormat::FixedPrice)
                .then_some(card.asking_cents)
                .flatten();
            let filters = [
                ("Rookie status", rookie),
                (
                    "Serial numbered",
                    if query.numbered_only {
                        metadata.numbered.or(metadata.print_run.map(|_| true))
                    } else {
                        Some(true)
                    },
                ),
                (
                    "Copies for sale",
                    compare(query.max_copies, card.copies_for_sale, |cap, copies| {
                        copies <= cap
                    }),
                ),
                (
                    "Season",
                    text_filter(&query.season, metadata.season.as_deref()),
                ),
                (
                    "Player",
                    text_filter(&query.player, metadata.player.as_deref()),
                ),
                ("Set", text_filter(&query.set, metadata.set.as_deref())),
                (
                    "Condition",
                    text_filter(&query.condition, condition.as_deref()),
                ),
                (
                    "Minimum ask",
                    compare(min, ask, |bound, value| value >= bound),
                ),
                (
                    "Maximum ask",
                    compare(max, ask, |bound, value| value <= bound),
                ),
            ];
            if filters.iter().any(|(_, matched)| *matched == Some(false)) {
                excluded += 1;
                continue;
            }
            let missing = filters
                .into_iter()
                .filter_map(|(field, matched)| matched.is_none().then_some(field))
                .collect();
            card.research = Some(metadata);
            rows.push(ResearchRow {
                card,
                reference,
                condition,
                missing,
                result: SalesResult::NotFetched,
            });
        }
        Ok(Self {
            page: ResearchPage {
                source: query.source,
                captured_at: view.captured_at,
                rows,
                excluded,
            },
            fixture,
            remaining: query.lookup_cap,
        })
    }

    /// The caller advances only matched rows. A fresh cached observation
    /// (including an explicit empty result) consumes none of the lookup cap.
    pub fn collect(
        &mut self,
        index: usize,
        history: Option<&SalesHistory>,
        fixture_cache: &Path,
    ) -> (SalesResult, bool) {
        let row = &self.page.rows[index];
        if !row.missing.is_empty() {
            return (SalesResult::NotFetched, false);
        }
        let (result, attempted) = match &self.fixture {
            Some(fixture) => {
                let before = self.remaining;
                let result =
                    fixture_lookup(fixture, fixture_cache, &row.reference, &mut self.remaining);
                (result, before != self.remaining)
            }
            None => (
                history
                    .map(|history| history.research_observation(&row.reference))
                    .transpose()
                    .map(Option::flatten)
                    .map(|saved| saved.map(|o| (o, true))),
                false,
            ),
        };
        let result = match result {
            Ok(Some((observation, cached))) if observation.sales.is_empty() => {
                SalesResult::NoSalesReturned {
                    observation,
                    cached,
                }
            }
            Ok(Some((observation, cached))) => SalesResult::SalesReturned {
                observation,
                cached,
            },
            Ok(None) => SalesResult::NotFetched,
            Err(_) => SalesResult::LookupFailed,
        };
        (result, attempted)
    }
}

fn compare<T>(
    bound: Option<T>,
    value: Option<T>,
    matches: impl FnOnce(T, T) -> bool,
) -> Option<bool> {
    match bound {
        Some(bound) => value.map(|value| matches(bound, value)),
        None => Some(true),
    }
}

fn text_filter(filter: &str, value: Option<&str>) -> Option<bool> {
    let filter = filter.trim();
    compare(
        (!filter.is_empty()).then_some(filter),
        value,
        |filter, value| value.to_lowercase().contains(&filter.to_lowercase()),
    )
}

pub(crate) fn listing_metadata(card: &MarketCard) -> ResearchMetadata {
    let mut metadata = card.research.clone().unwrap_or_default();
    let (title, description) = card.title.split_once(" · ").unwrap_or((&card.title, ""));
    if let Ok(url) = url::Url::parse(&card.source_url) {
        if let Some(mut parts) = url.path_segments().map(|parts| parts.skip(2)) {
            let season = parts.next();
            let set = parts.next();
            let player = parts.nth(1);
            if metadata.season.is_none() {
                metadata.season = season
                    .filter(|value| season_label(value))
                    .map(str::to_owned);
            }
            if metadata.player.is_none() {
                metadata.player = player.and_then(|slug| confirmed_label(slug, title));
            }
            if metadata.set.is_none() {
                metadata.set = set.and_then(|slug| confirmed_label(slug, description));
            }
        }
    }
    if metadata.print_run.is_none() && metadata.numbered != Some(false) {
        metadata.print_run = title.split_whitespace().find_map(|token| {
            let run = token.strip_prefix('/')?;
            if !run.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            run.parse::<u32>().ok().filter(|run| *run > 0)
        });
    }
    metadata
}

fn confirmed_label(slug: &str, visible: &str) -> Option<String> {
    // Only use a URL label corroborated by the corresponding display text.
    let readable = slug.replace('_', " ");
    let normalized = |text: &str| {
        text.chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .map(|ch| ch.to_ascii_lowercase())
            .collect::<String>()
    };
    let needle = normalized(&readable);
    (!needle.is_empty() && !slug.contains('%') && normalized(visible).contains(&needle))
        .then_some(readable)
}

fn season_label(value: &str) -> bool {
    let (year, next) = value.split_once('-').unwrap_or((value, ""));
    year.len() == 4
        && year.bytes().all(|byte| byte.is_ascii_digit())
        && (next.is_empty()
            || ((next.len() == 2 || next.len() == 4)
                && next.bytes().all(|byte| byte.is_ascii_digit())))
}

fn fixture_lookup(
    fixture: &Fixture,
    path: &Path,
    card: &CardReference,
    remaining: &mut usize,
) -> Result<Option<(Observation, bool)>, InventoryError> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
         CREATE TABLE IF NOT EXISTS fixture_observations (
             catalog_id TEXT NOT NULL,
             condition TEXT NOT NULL,
             observed_at TEXT NOT NULL,
             observation TEXT NOT NULL,
             PRIMARY KEY (catalog_id, condition)
         );",
    )?;
    let (id, condition) = card.research_key();
    let key = condition.as_deref().unwrap_or("");
    let cached: Option<String> = db.query_row(
        "SELECT observation FROM fixture_observations
         WHERE catalog_id = ?1 AND condition = ?2 AND observed_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 day')",
        params![id, key],
        |row| row.get(0),
    ).optional()?;
    if let Some(cached) = cached {
        let observed = serde_json::from_str(&cached).map_err(|_| InventoryError::Unavailable)?;
        return Ok(Some((observed, true)));
    }
    if *remaining == 0 {
        return Ok(None);
    }
    *remaining -= 1;
    let (_, sales) = fixture
        .sales
        .iter()
        .find(|(source, _)| {
            CardReference::from_market_url(source)
                .is_ok_and(|source| source.research_key() == (id.clone(), condition.clone()))
        })
        .ok_or(InventoryError::Unavailable)?;
    if !sales.iter().all(SaleRow::valid) {
        return Err(InventoryError::Unavailable);
    }
    let observed_at = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    let observation = Observation {
        observed_at,
        condition: condition.clone(),
        source: "COMC scanner fixture".into(),
        sales: sales.clone(),
    };
    let data = serde_json::to_string(&observation).map_err(|_| InventoryError::Unavailable)?;
    db.execute(
        "INSERT INTO fixture_observations (catalog_id, condition, observed_at, observation) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(catalog_id, condition) DO UPDATE SET observed_at = excluded.observed_at, observation = excluded.observation",
        params![id, key, observation.observed_at, data],
    )?;
    Ok(Some((observation, false)))
}

#[cfg(test)]
mod tests;
