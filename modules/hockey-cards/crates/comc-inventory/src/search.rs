//! Validated COMC Recently Added searches and product-owned saved profiles.
use crate::{
    activity::{calendar_day, SalesActivityEvidence},
    catalog_index::{is_young_guns, CatalogIndex},
    market::{ListingFormat, MarketCard},
    sales::{has_column, CardReference, PriceDeferralEvidence, PriceDeferralReason, SalesHistory, SavedSalePrice},
    InventoryError,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use url::Url;

const COMC_ORIGIN: &str = "https://www.comc.com";
const HOCKEY_PATH: &str = "/Cards/Hockey/";
const BROWSE_PAGE_SIZE: u32 = 50;
const MAX_RESULT_SALE_AGE_DAYS: u32 = 7;
const INVALID_SEARCH: InventoryError =
    InventoryError::Invalid("Use a supported COMC Hockey search from 2020 onward.");
const INVALID_OPTIONS: InventoryError =
    InventoryError::Invalid("The COMC search has unsupported or conflicting URL options.");
const MISSING_PROFILE: InventoryError = InventoryError::Invalid("COMC search profile not found.");
const MISSING_COLLECTION: InventoryError = InventoryError::Invalid("COMC scan collection not found.");
const EMPTY_COLLECTION: InventoryError = InventoryError::Invalid("Choose at least one saved search for the collection.");

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchCriteria {
    pub year: Option<u16>,
    pub set: Option<String>,
    pub autographed: bool,
    pub rookie_card: bool,
    pub serial_numbered: bool,
    pub match_all: bool,
    pub available: bool,
    pub on_sale: bool,
    pub auction: bool,
    pub buy_now: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchBranch {
    pub key: String,
    pub path: String,
}

impl SearchBranch {
    pub fn validate(&self) -> Result<(), InventoryError> {
        let mut criteria = SearchCriteria::from_url(&format!("{COMC_ORIGIN}{}", self.path))?;
        // A saved provider branch without a format token represents both
        // formats. Imported searches with no selection use the Buy Now default.
        if !criteria.auction && !criteria.buy_now {
            criteria.auction = true;
            criteria.buy_now = true;
        }
        let branches = criteria.branches()?;
        if branches.as_slice() != std::slice::from_ref(self) {
            return Err(INVALID_SEARCH);
        }
        Ok(())
    }
}

impl SearchCriteria {
    pub fn branches(&self) -> Result<Vec<SearchBranch>, InventoryError> {
        let category = match (self.year, self.set.as_deref()) {
            (None, None) => "2020s".to_owned(),
            (Some(year), None) => {
                validate_year(year)?;
                year.to_string()
            }
            (Some(year), Some(set)) => {
                validate_set(year, set)?;
                set.to_owned()
            }
            (None, Some(_)) => return Err(INVALID_SEARCH),
        };
        let attributes = [
            (self.rookie_card, "RC"),
            (self.autographed, "AUTO"),
            (self.serial_numbered, "SN"),
        ]
        .into_iter()
        .filter_map(|(selected, code)| selected.then_some(code))
        .collect::<Vec<_>>();
        // COMC's combined attribute token is an intersection. A union uses
        // independent provider searches, each with its own checkpoint.
        let attribute_tokens = if self.match_all || attributes.is_empty() {
            vec![attributes.join("_")]
        } else {
            attributes.into_iter().map(str::to_owned).collect()
        };
        Ok(attribute_tokens
            .into_iter()
            .map(|attribute| {
                let mut path = format!("{HOCKEY_PATH}{category},sr,vDetails");
                if !attribute.is_empty() {
                    path.push_str(",_");
                    path.push_str(&attribute);
                }
                // Available is the default. On Sale is a subset of Available.
                if self.on_sale && !self.available {
                    path.push_str(",os");
                }
                match (self.auction, self.buy_now) {
                    (true, false) => path.push_str(",fa"),
                    (true, true) => {}
                    (false, _) => path.push_str(",fb"),
                }
                path.push_str(",i100");
                SearchBranch {
                    key: path.clone(),
                    path,
                }
            })
            .collect())
    }

    pub fn from_url(input: &str) -> Result<Self, InventoryError> {
        let input = input.trim();
        if input.len() > 2048 {
            return Err(INVALID_SEARCH);
        }
        let url = Url::parse(input).map_err(|_| INVALID_SEARCH)?;
        if url.scheme() != "https"
            || url.host_str() != Some("www.comc.com")
            || url.port_or_known_default() != Some(443)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(INVALID_SEARCH);
        }
        let mut segments = url.path().split(',');
        let category = segments
            .next()
            .and_then(|path| path.strip_prefix(HOCKEY_PATH))
            .ok_or(INVALID_SEARCH)?;
        let mut criteria = Self::default();
        if category != "2020s" {
            let year = category
                .get(..4)
                .and_then(|value| value.parse::<u16>().ok())
                .ok_or(INVALID_SEARCH)?;
            validate_year(year)?;
            criteria.year = Some(year);
            if category != year.to_string() {
                validate_set(year, category)?;
                criteria.set = Some(category.into());
            }
        }
        let mut sort = false;
        let mut view = false;
        let mut size = false;
        let mut page = false;
        let mut listing = false;
        let mut attributes = false;
        for segment in segments {
            match segment {
                // Imported product searches can use COMC’s set sort. All
                // scan branches use Recently Added for stable checkpoints.
                "sr" | "ss" if !sort => sort = true,
                "vDetails" | "vText" if !view => view = true,
                "i100" if !size => size = true,
                "os" if !criteria.on_sale => criteria.on_sale = true,
                "fa" | "fb" if !listing => {
                    listing = true;
                    criteria.auction = segment == "fa";
                    criteria.buy_now = segment == "fb";
                }
                token if token.starts_with('p') && !page => {
                    let number = &token[1..];
                    if number.is_empty()
                        || !number.bytes().all(|byte| byte.is_ascii_digit())
                        || !number.parse::<u32>().is_ok_and(|value| value > 0)
                    {
                        return Err(INVALID_OPTIONS);
                    }
                    page = true;
                }
                token if token.starts_with('_') && !attributes => {
                    attributes = true;
                    for code in token[1..].split('_') {
                        match code {
                            "RC" if !criteria.rookie_card => criteria.rookie_card = true,
                            "AUTO" if !criteria.autographed => criteria.autographed = true,
                            "SN" if !criteria.serial_numbered => criteria.serial_numbered = true,
                            _ => return Err(INVALID_OPTIONS),
                        }
                    }
                    // Multiple native attributes always mean Match all.
                    criteria.match_all = token[1..].contains('_');
                }
                _ => return Err(INVALID_OPTIONS),
            }
        }
        criteria.branches()?;
        Ok(criteria)
    }
}

fn product_family(season: &str, set: &str) -> String {
    let family = set.split_once("_-_").map_or(set, |(family, _)| family);
    format!("{season}_{family}")
}

/// Confirm a product or exact-set search against the returned catalogue URL.
/// A year/decade search has no product restriction.
pub(crate) fn validate_product_match(key: &str, source: &str) -> Result<(), InventoryError> {
    let category = key.strip_prefix(HOCKEY_PATH)
        .and_then(|path| path.split(',').next()).ok_or(INVALID_SEARCH)?;
    if !category.contains('_') && !category.contains('/') {
        return Ok(());
    }
    let url = Url::parse(source).map_err(|_| INVALID_SEARCH)?;
    let mut parts = url.path_segments().ok_or(INVALID_SEARCH)?;
    let matches = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("Cards"), Some("Hockey"), Some(season), Some(set)) => {
            if category.contains('/') {
                category == format!("{season}/{set}")
            } else {
                category == product_family(season, set)
            }
        }
        _ => false,
    };
    if !matches {
        return Err(InventoryError::Invalid("COMC returned a card outside the requested product or set. The scan was paused to preserve its scope."));
    }
    Ok(())
}

fn validate_year(year: u16) -> Result<(), InventoryError> {
    if (2020..=2099).contains(&year) {
        Ok(())
    } else {
        Err(INVALID_SEARCH)
    }
}

fn valid_season(year: u16, season: &str) -> bool {
    season == year.to_string() || season == format!("{year}-{:02}", (year + 1) % 100)
}

fn validate_set(year: u16, path: &str) -> Result<(), InventoryError> {
    validate_year(year)?;
    let (season, set) = path
        .split_once('/')
        .or_else(|| path.split_once('_'))
        .ok_or(INVALID_SEARCH)?;
    if path.len() > 512
        || !valid_season(year, season)
        || !set
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        || !set.bytes().any(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(INVALID_SEARCH);
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProfile {
    pub id: i64,
    pub name: String,
    pub criteria: SearchCriteria,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchCollection {
    pub id: i64,
    pub name: String,
    pub profile_ids: Vec<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseSet {
    pub path: String,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseCard {
    pub catalog_id: String,
    pub title: String,
    pub source_url: String,
    pub asking_cents: Option<i64>,
    pub copies_for_sale: Option<u32>,
    pub observed_at: Option<String>,
    pub listing_format: Option<String>,
    pub listing_url: Option<String>,
    pub price_deferral: Option<PriceDeferralEvidence>,
    pub sales_activity: Option<SalesActivityEvidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_comparison: Option<ListingPriceComparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan_details: Option<ScanCardDetails>,
}

/// The order of the displayed opportunities, from strongest discount to unknown.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ListingPriceComparison {
    Rainbow,
    Lower,
    Similar,
    Unknown,
    Higher,
}

impl ListingPriceComparison {
    fn from_prices(listing: Option<i64>, latest: Option<i64>) -> Self {
        let (Some(listing), Some(latest)) = (listing, latest) else {
            return Self::Unknown;
        };
        let difference = latest - listing;
        if latest > 0 && difference * 4 > latest {
            Self::Rainbow
        } else if difference.abs() <= 100 {
            Self::Similar
        } else if difference > 0 {
            Self::Lower
        } else {
            Self::Higher
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanCardDetails {
    pub owned_copies: u32,
    pub sale_prices: Vec<SavedSalePrice>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseCardPage {
    pub includes_saved_cards: bool,
    pub total: usize,
    pub offset: u32,
    pub page_size: u32,
    pub rows: Vec<BrowseCard>,
}

pub struct SearchStore<'a>(pub &'a CatalogIndex);

impl SearchStore<'_> {
    pub fn initialize(&self) -> Result<(), InventoryError> {
        let mut db = self.0.connection()?;
        if table_exists(&db, "comc_search_profiles")?
            && table_exists(&db, "comc_search_collections")?
            && table_exists(&db, "comc_search_collection_profiles")?
            && SalesHistory::condition_storage_ready(&db)?
        {
            return Ok(());
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS comc_search_profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                criteria TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS comc_search_collections (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL COLLATE NOCASE UNIQUE
             );
             CREATE TABLE IF NOT EXISTS comc_search_collection_profiles (
                collection_id INTEGER NOT NULL REFERENCES comc_search_collections(id) ON DELETE CASCADE,
                profile_id INTEGER NOT NULL REFERENCES comc_search_profiles(id) ON DELETE CASCADE,
                PRIMARY KEY (collection_id, profile_id)
             );
             CREATE INDEX IF NOT EXISTS comc_search_collection_profile
                ON comc_search_collection_profiles(profile_id);",
        )?;
        SalesHistory::initialize_condition_storage(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn profiles(&self) -> Result<Vec<SearchProfile>, InventoryError> {
        let db = self.0.connection()?;
        let mut statement = db.prepare(
            "SELECT id, name, criteria FROM comc_search_profiles ORDER BY name COLLATE NOCASE, id",
        )?;
        let profiles = statement.query_map([], read_profile_row)?;
        profiles.map(|row| decode_profile(row?)).collect()
    }

    pub fn profile(&self, id: i64) -> Result<SearchProfile, InventoryError> {
        read_profile(&self.0.connection()?, id)
    }

    pub fn save(
        &self,
        id: Option<i64>,
        name: &str,
        criteria: SearchCriteria,
    ) -> Result<SearchProfile, InventoryError> {
        criteria.branches()?;
        let name = validated_name(name)?;
        let data = serde_json::to_string(&criteria).map_err(|_| InventoryError::Unavailable)?;
        let db = self.0.connection()?;
        let id = if let Some(id) = id {
            if db.execute(
                "UPDATE comc_search_profiles SET name = ?2, criteria = ?3 WHERE id = ?1",
                params![id, name, data],
            )? == 0
            {
                return Err(MISSING_PROFILE);
            }
            id
        } else {
            db.execute(
                "INSERT INTO comc_search_profiles(name, criteria) VALUES(?1, ?2)",
                params![name, data],
            )?;
            db.last_insert_rowid()
        };
        Ok(SearchProfile {
            id,
            name: name.to_owned(),
            criteria,
        })
    }

    pub fn collections(&self) -> Result<Vec<SearchCollection>, InventoryError> {
        read_collections(&self.0.connection()?)
    }

    pub fn save_collection(
        &self,
        id: Option<i64>,
        name: &str,
        profile_ids: Vec<i64>,
    ) -> Result<SearchCollection, InventoryError> {
        let name = validated_name(name)?;
        let profile_ids: Vec<_> = profile_ids.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
        if profile_ids.is_empty() {
            return Err(EMPTY_COLLECTION);
        }
        let mut db = self.0.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for &profile_id in &profile_ids {
            read_profile(&tx, profile_id)?;
        }
        let duplicate: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM comc_search_collections WHERE name = ?1 AND (?2 IS NULL OR id != ?2))",
            params![name, id], |row| row.get(0),
        )?;
        if duplicate {
            return Err(InventoryError::Invalid("A scan collection already has that name."));
        }
        let id = if let Some(id) = id {
            if tx.execute("UPDATE comc_search_collections SET name = ?2 WHERE id = ?1", params![id, name])? == 0 {
                return Err(MISSING_COLLECTION);
            }
            tx.execute("DELETE FROM comc_search_collection_profiles WHERE collection_id = ?1", [id])?;
            id
        } else {
            tx.execute("INSERT INTO comc_search_collections(name) VALUES (?1)", [name])?;
            tx.last_insert_rowid()
        };
        {
            let mut insert = tx.prepare("INSERT INTO comc_search_collection_profiles(collection_id, profile_id) VALUES (?1, ?2)")?;
            for &profile_id in &profile_ids {
                insert.execute(params![id, profile_id])?;
            }
        }
        tx.commit()?;
        Ok(SearchCollection { id, name: name.to_owned(), profile_ids })
    }

    pub fn delete_collection(&self, id: i64) -> Result<(), InventoryError> {
        if self.0.connection()?.execute("DELETE FROM comc_search_collections WHERE id = ?1", [id])? == 0 {
            return Err(MISSING_COLLECTION);
        }
        Ok(())
    }

    /// Resolve memberships and profiles from one read snapshot before a new sync plan is saved.
    pub(crate) fn selected_profiles(
        &self,
        mut profile_ids: Vec<i64>,
        collection_ids: Vec<i64>,
    ) -> Result<Vec<SearchProfile>, InventoryError> {
        let db = self.0.connection()?;
        let tx = db.unchecked_transaction()?;
        if !collection_ids.is_empty() {
            let collections = read_collections(&tx)?;
            for id in collection_ids {
                let collection = collections.iter().find(|item| item.id == id).ok_or(MISSING_COLLECTION)?;
                if collection.profile_ids.is_empty() {
                    return Err(EMPTY_COLLECTION);
                }
                profile_ids.extend(&collection.profile_ids);
            }
        }
        let mut seen = HashSet::new();
        let profiles = profile_ids.into_iter().filter(|id| seen.insert(*id))
            .map(|id| read_profile(&tx, id)).collect::<Result<Vec<_>, _>>()?;
        tx.commit()?;
        Ok(profiles)
    }

    pub fn delete(&self, id: i64) -> Result<(), InventoryError> {
        if self
            .0
            .connection()?
            .execute("DELETE FROM comc_search_profiles WHERE id = ?1", [id])?
            == 0
        {
            return Err(MISSING_PROFILE);
        }
        Ok(())
    }
}

fn validated_name(name: &str) -> Result<&str, InventoryError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(InventoryError::Invalid("Enter a name of up to 120 characters."));
    }
    Ok(name)
}

fn read_profile(db: &Connection, id: i64) -> Result<SearchProfile, InventoryError> {
    let row = db.query_row(
        "SELECT id, name, criteria FROM comc_search_profiles WHERE id = ?1",
        [id], read_profile_row,
    ).optional()?.ok_or(MISSING_PROFILE)?;
    decode_profile(row)
}

fn read_collections(db: &Connection) -> Result<Vec<SearchCollection>, InventoryError> {
    let mut statement = db.prepare(
        "SELECT c.id, c.name, m.profile_id FROM comc_search_collections c
         LEFT JOIN comc_search_collection_profiles m ON m.collection_id = c.id
         ORDER BY c.name COLLATE NOCASE, c.id, m.profile_id",
    )?;
    let mut rows = statement.query([])?;
    let mut collections: Vec<SearchCollection> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        if collections.last().is_none_or(|collection| collection.id != id) {
            collections.push(SearchCollection { id, name: row.get(1)?, profile_ids: Vec::new() });
        }
        if let Some(profile_id) = row.get::<_, Option<i64>>(2)? {
            if let Some(collection) = collections.last_mut() {
                collection.profile_ids.push(profile_id);
            }
        }
    }
    Ok(collections)
}

fn read_profile_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, String, String)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

fn decode_profile(
    (id, name, criteria): (i64, String, String),
) -> Result<SearchProfile, InventoryError> {
    let criteria: SearchCriteria =
        serde_json::from_str(&criteria).map_err(|_| InventoryError::Unavailable)?;
    criteria.branches()?;
    Ok(SearchProfile { id, name, criteria })
}

impl SearchStore<'_> {
    pub fn browse_sets(&self, year: u16) -> Result<Vec<BrowseSet>, InventoryError> {
        let mut sets = BTreeMap::<String, usize>::new();
        for record in self.browse_year(year)?.into_values() {
            *sets.entry(record.family).or_default() += 1;
        }
        Ok(sets
            .into_iter()
            .map(|(path, count)| BrowseSet {
                name: display_slug(&path),
                path,
                count,
            })
            .collect())
    }

    pub fn browse_cards(
        &self,
        year: u16,
        set: &str,
        offset: u32,
    ) -> Result<BrowseCardPage, InventoryError> {
        validate_set(year, set)?;
        let rows = self
            .browse_year(year)?
            .into_values()
            .filter(|record| record.family == set || record.set == set)
            .map(|record| record.card)
            .collect();
        let mut result = page(rows, offset);
        let db = self.0.connection()?;
        enrich_price_deferrals(&db, &mut result.rows)?;
        enrich_sales_activity(&db, &mut result.rows)?;
        Ok(result)
    }

    pub fn results(
        &self,
        criteria: &SearchCriteria,
        offset: u32,
    ) -> Result<BrowseCardPage, InventoryError> {
        self.results_for_criteria(&[criteria], *criteria != SearchCriteria::default(), offset)
    }

    pub fn collection_results(
        &self,
        id: i64,
        offset: u32,
    ) -> Result<BrowseCardPage, InventoryError> {
        let profiles = self.selected_profiles(Vec::new(), vec![id])?;
        let criteria = profiles.iter().map(|profile| &profile.criteria).collect::<Vec<_>>();
        self.results_for_criteria(&criteria, true, offset)
    }

    /// Combine all canonical branches before filtering, ranking, and paginating.
    fn results_for_criteria(
        &self,
        criteria: &[&SearchCriteria],
        include_saved: bool,
        offset: u32,
    ) -> Result<BrowseCardPage, InventoryError> {
        let mut branches = BTreeMap::<String, bool>::new();
        for search in criteria {
            for branch in search.branches()? {
                branches.entry(branch.key).and_modify(|auction| *auction |= search.auction).or_insert(search.auction);
            }
        }
        let db = self.0.connection()?;
        let has_market = table_exists(&db, "comc_sync_search_results")?;
        let has_auctions = table_exists(&db, "comc_sync_search_auction_results")?;
        let mut cards = BTreeMap::new();
        for (key, auction) in branches {
            if has_market {
                for record in market_records(
                    &db,
                    "SELECT catalog_id, source_url, card, observed_at FROM comc_sync_search_results
                     WHERE search_key = ?1 ORDER BY observed_at, source_url",
                    &key,
                )? {
                    if (auction || record.card.listing_format.as_deref() != Some("auction"))
                        && standard_raw_listing(&record.card.source_url)
                    {
                        merge_result(&mut cards, record.card);
                    }
                }
            }
            if auction && has_auctions {
                for card in auction_cards(
                    &db,
                    "SELECT catalog_id, listing_url, source_url, title, bid_cents, observed_at
                     FROM comc_sync_search_auction_results WHERE search_key = ?1
                     ORDER BY observed_at, listing_url",
                    &key,
                )? {
                    if standard_raw_listing(&card.source_url) {
                        merge_result(&mut cards, card);
                    }
                }
            }
        }
        if include_saved {
            add_saved_search_cards(&db, criteria, &mut cards)?;
        }
        let mut rows = cards.into_values().collect::<Vec<_>>();
        let known_sources = rows
            .iter()
            .filter(|card| !card.source_url.is_empty())
            .map(|card| (card.catalog_id.clone(), card.source_url.clone()))
            .collect::<BTreeMap<_, _>>();
        for row in &mut rows {
            if row.source_url.is_empty() {
                if let Some(source_url) = known_sources.get(&row.catalog_id) {
                    row.source_url = source_url.clone();
                }
            }
        }
        if !include_saved {
            enrich_price_deferrals(&db, &mut rows)?;
            rows.retain(|card| card.price_deferral.is_none());
        }
        // Compare recent sale prices before pagination. Include all matching
        // catalogue cards in targeted results, even without recent price evidence.
        let mut result = {
            let tx = db.unchecked_transaction()?;
            let as_of: String = tx.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?;
            let today = calendar_day(&as_of).ok_or(InventoryError::Unavailable)?;
            let ids = rows.iter().filter(|card| !include_saved || card.asking_cents.is_some())
                .map(|card| card.catalog_id.as_str()).collect::<BTreeSet<_>>();
            let latest = SalesHistory::latest_saved_prices(&tx, ids.into_iter())?;
            rows.retain_mut(|card| {
                let recent_price = latest.get(&card.catalog_id).and_then(|sale| {
                    let age = today.checked_sub(calendar_day(&sale.sold_on)?)?;
                    (age <= MAX_RESULT_SALE_AGE_DAYS).then_some(sale.price_cents)
                });
                let comparison = ListingPriceComparison::from_prices(card.asking_cents, recent_price);
                card.price_comparison = Some(comparison);
                include_saved || recent_price.is_some()
            });
            let mut result = page(rows, offset);
            result.includes_saved_cards = include_saved;
            enrich_scan_details(&tx, &mut result.rows)?;
            result
        };
        if include_saved {
            enrich_price_deferrals(&db, &mut result.rows)?;
        }
        enrich_sales_activity(&db, &mut result.rows)?;
        Ok(result)
    }

    fn browse_year(&self, year: u16) -> Result<BTreeMap<String, BrowseRecord>, InventoryError> {
        validate_year(year)?;
        saved_catalogue(&self.0.connection()?, Some(year), false)
    }
}

fn saved_catalogue(
    db: &Connection, year: Option<u16>, raw_only: bool,
) -> Result<BTreeMap<String, BrowseRecord>, InventoryError> {
    let prefix = match year {
        Some(year) => format!("{COMC_ORIGIN}{HOCKEY_PATH}{year}%"),
        None => format!("{COMC_ORIGIN}{HOCKEY_PATH}20%"),
    };
    let mut cards = BTreeMap::new();
    // Older sales databases may have captures but no card lookup table yet.
    if table_exists(db, "comc_sales_cards")? {
        collect_saved_cards(db, &mut cards, year, raw_only, &prefix,
            "SELECT catalog_id, source_url, NULL FROM comc_sales_cards WHERE source_url LIKE ?1")?;
    } else if table_exists(db, "comc_sales_observations")?
        && table_exists(db, "comc_sales_captures")?
    {
        collect_saved_cards(
            db,
            &mut cards,
            year,
            raw_only,
            &prefix,
            "SELECT o.catalog_id, max(c.source_url), NULL FROM comc_sales_observations o
             JOIN comc_sales_captures c USING(capture_sha256)
             WHERE c.source_url LIKE ?1 GROUP BY o.catalog_id",
        )?;
    }
    if table_exists(db, "comc_index_cards")? {
        collect_saved_cards(
            db,
            &mut cards,
            year,
            raw_only,
            &prefix,
            "SELECT catalog_id, source_url, title FROM comc_index_cards
             WHERE sport = 'Hockey' AND source_url LIKE ?1",
        )?;
    }
    if raw_only && table_exists(db, "comc_sync_owned")? {
        collect_saved_cards(db, &mut cards, year, raw_only, &prefix,
            "SELECT DISTINCT catalog_id, source_url, NULL FROM comc_sync_owned
             WHERE catalog_id IS NOT NULL AND source_url LIKE ?1")?;
    }
    if table_exists(db, "comc_sync_market")? {
        for record in market_records(
            db,
            "SELECT catalog_id, source_url, card, observed_at FROM comc_sync_market
             WHERE source_url LIKE ?1 ORDER BY observed_at, source_url",
            &prefix,
        )? {
            if record.card.listing_format.as_deref() != Some("auction") {
                merge_browse_record(&mut cards, year, raw_only, record);
            }
        }
    }
    Ok(cards)
}

fn table_exists(db: &Connection, name: &str) -> Result<bool, InventoryError> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
        [name],
        |r| r.get(0),
    )?)
}

#[derive(Clone, Copy, Default)]
struct SavedAttributes {
    rookie_card: bool,
    autographed: bool,
    serial_numbered: bool,
}

impl SavedAttributes {
    fn merge(&mut self, other: Self) {
        self.rookie_card |= other.rookie_card;
        self.autographed |= other.autographed;
        self.serial_numbered |= other.serial_numbered;
    }

    fn matches(self, criteria: &SearchCriteria) -> bool {
        let selected = [
            (criteria.rookie_card, self.rookie_card),
            (criteria.autographed, self.autographed),
            (criteria.serial_numbered, self.serial_numbered),
        ];
        if criteria.match_all {
            selected.into_iter().all(|(required, known)| !required || known)
        } else {
            !selected.iter().any(|(required, _)| *required)
                || selected.into_iter().any(|(required, known)| required && known)
        }
    }
}

fn saved_search_attributes(db: &Connection) -> Result<BTreeMap<String, SavedAttributes>, InventoryError> {
    let mut result = BTreeMap::<String, SavedAttributes>::new();
    for table in ["comc_sync_search_results", "comc_sync_search_auction_results"] {
        if !table_exists(db, table)? {
            continue;
        }
        let sql = format!("SELECT DISTINCT catalog_id, search_key FROM {table}");
        let mut statement = db.prepare(&sql)?;
        let mut by_branch = BTreeMap::<String, SavedAttributes>::new();
        for row in statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
            let (id, branch) = row?;
            let known = by_branch.entry(branch).or_insert_with_key(|branch| {
                SearchCriteria::from_url(&format!("{COMC_ORIGIN}{branch}")).map_or_else(
                    |_| SavedAttributes::default(),
                    |criteria| SavedAttributes {
                        rookie_card: criteria.rookie_card,
                        autographed: criteria.autographed,
                        serial_numbered: criteria.serial_numbered,
                    },
                )
            });
            result.entry(id).or_default().merge(*known);
        }
    }
    if table_exists(db, "comc_index_scope_cards")? && table_exists(db, "comc_index_scopes")? {
        let mut statement = db.prepare(
            "SELECT catalog_id, filter FROM comc_index_scope_cards JOIN comc_index_scopes USING(scope_key)
             WHERE sport = 'Hockey' AND filter IN ('rookie', 'numbered')",
        )?;
        for row in statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
            let (id, filter) = row?;
            let known = result.entry(id).or_default();
            known.rookie_card |= filter == "rookie";
            known.serial_numbered |= filter == "numbered";
        }
    }
    Ok(result)
}

fn add_saved_search_cards(
    db: &Connection,
    criteria: &[&SearchCriteria],
    cards: &mut BTreeMap<(String, String), BrowseCard>,
) -> Result<(), InventoryError> {
    // A catalogue match alone cannot establish a sale promotion or auction.
    let eligible = criteria.iter().copied().filter(|search| {
        (search.buy_now || !search.auction) && (search.available || !search.on_sale)
    }).collect::<Vec<_>>();
    if eligible.is_empty() {
        return Ok(());
    }
    let years = if eligible.iter().any(|search| search.year.is_none()) {
        BTreeSet::from([None])
    } else {
        eligible.iter().map(|search| search.year).collect()
    };
    let attributes = if eligible.iter().any(|search| search.rookie_card || search.autographed || search.serial_numbered) {
        saved_search_attributes(db)?
    } else {
        BTreeMap::new()
    };
    // An auction is not evidence that the fixed-price copy is already present.
    let mut included = cards.values()
        .filter(|card| card.listing_format.as_deref() != Some("auction"))
        .map(|card| card.catalog_id.clone()).collect::<HashSet<_>>();
    for year in years {
        for (id, mut record) in saved_catalogue(db, year, true)? {
            if let Some(known) = attributes.get(&id) {
                record.attributes.merge(*known);
            }
            if eligible.iter().any(|search| {
                search.year.is_none_or(|year| year == record.year)
                    && search.set.as_ref().is_none_or(|set| *set == record.family || *set == record.set)
                    && record.attributes.matches(search)
            }) && included.insert(id) {
                merge_result(cards, record.card);
            }
        }
    }
    Ok(())
}

struct BrowseRecord {
    year: u16,
    family: String,
    set: String,
    attributes: SavedAttributes,
    card: BrowseCard,
}

impl BrowseRecord {
    fn from_source(id: &str, source: &str, title: Option<String>) -> Option<Self> {
        let reference = CardReference::from_market_url(source).ok()?;
        if reference.catalog_id != id {
            return None;
        }
        let source_url = reference.source_url?;
        let url = Url::parse(&source_url).ok()?;
        let parts = url.path_segments()?.collect::<Vec<_>>();
        let ["Cards", "Hockey", season, set, number, subject, _, ..] = parts.as_slice() else {
            return None;
        };
        let year = season.get(..4)?.parse::<u16>().ok()?;
        let family = product_family(season, set);
        let rookie_card = is_young_guns(set, subject);
        let set = format!("{season}/{set}");
        validate_set(year, &family).ok()?;
        validate_set(year, &set).ok()?;
        let title = title
            .filter(|value| useful_title(value))
            .unwrap_or_else(|| {
                format!(
                    "{} #{} {}",
                    display_slug(&family),
                    display_slug(number),
                    display_slug(subject)
                )
            });
        Some(Self {
            year,
            family,
            set,
            attributes: SavedAttributes { rookie_card, ..SavedAttributes::default() },
            card: BrowseCard {
                catalog_id: id.to_owned(),
                title,
                source_url,
                asking_cents: None,
                copies_for_sale: None,
                observed_at: None,
                listing_format: None,
                listing_url: None,
                price_deferral: None,
                sales_activity: None,
                price_comparison: None,
                scan_details: None,
            },
        })
    }
}

fn useful_title(title: &str) -> bool {
    !title.trim().is_empty() && title.len() <= 512 && !title.chars().any(char::is_control)
}

fn display_slug(slug: &str) -> String {
    slug.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn collect_saved_cards(
    db: &Connection,
    cards: &mut BTreeMap<String, BrowseRecord>,
    year: Option<u16>,
    raw_only: bool,
    prefix: &str,
    sql: &str,
) -> Result<(), InventoryError> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([prefix], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in rows {
        let (id, source, title) = row?;
        if let Some(record) = BrowseRecord::from_source(&id, &source, title) {
            if year.is_none_or(|year| record.year == year)
                && (!raw_only || standard_raw_listing(&record.card.source_url))
            {
                cards.insert(id, record);
            }
        }
    }
    Ok(())
}

fn market_records(
    db: &Connection,
    sql: &str,
    argument: &str,
) -> Result<Vec<BrowseRecord>, InventoryError> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([argument], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut records = Vec::new();
    for row in rows {
        let (id, source, data, observed_at) = row?;
        let Some(mut record) = BrowseRecord::from_source(&id, &source, None) else {
            continue;
        };
        if let Ok(card) = serde_json::from_str::<MarketCard>(&data) {
            if card.source_url == source {
                if useful_title(&card.title) {
                    record.card.title = card.title;
                }
                if let Some(research) = &card.research {
                    record.attributes.rookie_card |= research.rc == Some(true);
                    record.attributes.serial_numbered |= research.numbered == Some(true);
                }
                record.card.asking_cents = card
                    .asking_cents
                    .filter(|value| (0..=1_000_000_000).contains(value));
                record.card.copies_for_sale = card
                    .copies_for_sale
                    .filter(|value| (1..=1_000_000).contains(value));
                record.card.observed_at = Some(observed_at);
                record.card.listing_format = Some(
                    match card.format {
                        ListingFormat::FixedPrice => "fixedPrice",
                        ListingFormat::Auction => "auction",
                        ListingFormat::Unknown => "unknown",
                    }
                    .to_owned(),
                );
            }
        }
        records.push(record);
    }
    Ok(records)
}

fn auction_cards(
    db: &Connection,
    sql: &str,
    argument: &str,
) -> Result<Vec<BrowseCard>, InventoryError> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([argument], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<i64>>(4)?,
            row.get::<_, String>(5)?,
        ))
    })?;
    let mut cards = Vec::new();
    for row in rows {
        let (id, listing_url, source, title, bid_cents, observed_at) = row?;
        if id.is_empty()
            || id.len() > 32
            || !id.bytes().all(|byte| byte.is_ascii_digit())
            || !crate::market::valid_auction_url(&listing_url)
        {
            continue;
        }
        let source_url = source
            .as_deref()
            .and_then(|value| BrowseRecord::from_source(&id, value, None))
            .map_or_else(String::new, |record| record.card.source_url);
        let title = if useful_title(&title) {
            title
        } else {
            format!("COMC card {id}")
        };
        cards.push(BrowseCard {
            catalog_id: id,
            title,
            source_url,
            asking_cents: bid_cents.filter(|value| (0..=1_000_000_000).contains(value)),
            copies_for_sale: None,
            observed_at: Some(observed_at),
            listing_format: Some("auction".to_owned()),
            listing_url: Some(listing_url),
            price_deferral: None,
            sales_activity: None,
            price_comparison: None,
            scan_details: None,
        });
    }
    Ok(cards)
}

fn merge_browse_record(
    cards: &mut BTreeMap<String, BrowseRecord>,
    year: Option<u16>,
    raw_only: bool,
    mut record: BrowseRecord,
) {
    if year.is_some_and(|year| record.year != year)
        || (raw_only && !standard_raw_listing(&record.card.source_url))
    {
        return;
    }
    let key = record.card.catalog_id.clone();
    if let Some(existing) = cards.get_mut(&key) {
        if !prefer_listing(&record.card, &existing.card) {
            existing.attributes.merge(record.attributes);
            return;
        }
        record.attributes.merge(existing.attributes);
    }
    cards.insert(key, record);
}

fn prefer_listing(incoming: &BrowseCard, existing: &BrowseCard) -> bool {
    if incoming.observed_at.is_none() {
        return false;
    }
    let priced_fixed = |card: &BrowseCard| {
        card.listing_format.as_deref() == Some("fixedPrice") && card.asking_cents.is_some()
    };
    if priced_fixed(existing)
        && matches!(incoming.listing_format.as_deref(), None | Some("unknown"))
    {
        return false;
    }
    if priced_fixed(incoming)
        && matches!(existing.listing_format.as_deref(), None | Some("unknown"))
    {
        return true;
    }
    if incoming.listing_format == existing.listing_format
        && incoming.listing_format.as_deref() == Some("fixedPrice")
        && incoming.asking_cents.is_some() != existing.asking_cents.is_some()
    {
        return incoming.asking_cents.is_some();
    }
    match incoming.observed_at.cmp(&existing.observed_at) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (incoming.asking_cents, existing.asking_cents) {
            (Some(incoming), Some(existing)) => incoming < existing,
            (Some(_), None) => true,
            _ => false,
        },
    }
}

fn standard_raw_listing(source_url: &str) -> bool {
    CardReference::from_market_url(source_url).is_ok_and(|card| card.condition().is_none())
}

fn merge_result(cards: &mut BTreeMap<(String, String), BrowseCard>, mut incoming: BrowseCard) {
    let key = (
        incoming.catalog_id.clone(),
        incoming
            .listing_format
            .as_deref()
            .unwrap_or("unknown")
            .to_owned(),
    );
    let Some(existing) = cards.get_mut(&key) else {
        cards.insert(key, incoming);
        return;
    };
    if prefer_listing(&incoming, existing) {
        if incoming.source_url.is_empty() {
            incoming.source_url = std::mem::take(&mut existing.source_url);
        }
        *existing = incoming;
    } else if existing.source_url.is_empty() {
        existing.source_url = incoming.source_url;
    }
}

fn enrich_price_deferrals(db: &Connection, rows: &mut [BrowseCard]) -> Result<(), InventoryError> {
    if rows.is_empty() || !table_exists(db, "comc_sync_price_deferral")?
        || !has_column(db, "comc_sync_price_deferral", "raw_only")? {
        return Ok(());
    }
    let tx = db.unchecked_transaction()?;
    let mut statement = tx.prepare(
        "SELECT sold_on, price_cents, checked_at, recheck_at, reason FROM comc_sync_price_deferral
         WHERE source_url = ?1 AND catalog_id = ?2 AND raw_only = 1
           AND julianday(recheck_at) > julianday(checked_at)",
    )?;
    // Use the source URL primary key. Preserve verified evidence when the
    // next check is due, until a newer conflicting observation supersedes it.
    for card in rows.iter_mut().filter(|card| !card.source_url.is_empty()) {
        let Some((sold_on, price_cents, checked_at, recheck_at, reason)) = statement
            .query_row(params![card.source_url, card.catalog_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .optional()?
        else {
            continue;
        };
        let Some(reason) = PriceDeferralReason::from_saved(&reason) else {
            continue;
        };
        let evidence = PriceDeferralEvidence {
            sold_on,
            price_cents,
            checked_at,
            recheck_at,
            reason,
        };
        if evidence.valid()
            && !SalesHistory::price_deferral_superseded(
                &tx,
                &card.source_url,
                &card.catalog_id,
                &evidence,
            )?
        {
            card.price_deferral = Some(evidence);
        }
    }
    Ok(())
}

fn enrich_sales_activity(db: &Connection, rows: &mut [BrowseCard]) -> Result<(), InventoryError> {
    if rows.is_empty() || !table_exists(db, "comc_sync_sales_activity")? {
        return Ok(());
    }
    let tx = db.unchecked_transaction()?;
    for card in rows.iter_mut().filter(|card| !card.source_url.is_empty()) {
        if let Some(activity) =
            SalesHistory::stored_activity(&tx, &card.source_url, &card.catalog_id)?
        {
            if !SalesHistory::activity_superseded(
                &tx,
                &card.source_url,
                &card.catalog_id,
                &activity.checked_at,
            )? {
                card.sales_activity = Some(activity);
            }
        }
    }
    Ok(())
}

fn enrich_scan_details(db: &Connection, rows: &mut [BrowseCard]) -> Result<(), InventoryError> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut owned = BTreeMap::new();
    // Market-only searches keep the last completed owned inventory generation.
    if table_exists(db, "comc_sync_owned")? && table_exists(db, "comc_sync_run")? {
        let mut statement = db.prepare(
            "SELECT catalog_id, count(*) FROM comc_sync_owned
             WHERE catalog_id IS NOT NULL
               AND seen_generation = (SELECT latest_owned_generation FROM comc_sync_run WHERE id = 1)
             GROUP BY catalog_id",
        )?;
        owned = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    }
    for card in rows {
        card.scan_details = Some(ScanCardDetails {
            owned_copies: owned.get(&card.catalog_id).copied().unwrap_or(0),
            sale_prices: SalesHistory::saved_prices(db, &card.catalog_id)?,
        });
    }
    Ok(())
}

fn page(mut rows: Vec<BrowseCard>, offset: u32) -> BrowseCardPage {
    rows.sort_by_cached_key(|card| {
        (
            card.price_comparison.unwrap_or(ListingPriceComparison::Unknown),
            card.title.to_lowercase(),
            card.catalog_id.clone(),
            card.listing_format.clone(),
        )
    });
    BrowseCardPage {
        includes_saved_cards: false,
        total: rows.len(),
        offset,
        page_size: BROWSE_PAGE_SIZE,
        rows: rows
            .into_iter()
            .skip(offset as usize)
            .take(BROWSE_PAGE_SIZE as usize)
            .collect(),
    }
}
