use super::{Match, Player, Tier, WatchPolicy};
use crate::{
    market::{ListingFormat, MarketCard},
    research::listing_metadata,
    sales::CardReference,
};
use icu_normalizer::DecomposingNormalizer;
use percent_encoding::percent_decode_str;

/// Fold canonical accents and punctuation while preserving full word boundaries.
pub(super) fn normalize(input: &str) -> String {
    let mut key = String::new();
    let mut separate = false;
    for ch in DecomposingNormalizer::new_nfd().normalize_iter(input.chars()) {
        match ch {
            '.' if key.ends_with(|ch: char| ch.is_ascii_digit()) => key.push('.'),
            '\u{0300}'..='\u{036f}' | '\'' | '’' | '.' => continue,
            c if c.is_alphanumeric() => {
                if separate && !key.is_empty() {
                    key.push(' ');
                }
                separate = false;
                key.extend(c.to_lowercase());
            }
            _ => separate = true,
        }
    }
    key
}

pub(super) fn full_name(value: &str) -> bool {
    value
        .split_whitespace()
        .filter(|token| token.chars().any(char::is_alphabetic))
        .count()
        >= 2
}

fn decoded(slug: &str) -> String {
    percent_decode_str(slug)
        .decode_utf8_lossy()
        .replace('_', " ")
}

fn is_serial(token: &str) -> bool {
    token.split_once('/').is_some_and(|(number, run)| {
        number.bytes().all(|b| b.is_ascii_digit()) && run.parse::<u32>().is_ok_and(|n| n > 0)
    })
}

// The title preserves separators between players that the URL slug can lose.
// Never infer a match from a surname or a substring of a longer name.
fn subjects(value: &str) -> Vec<String> {
    let value = value.replace(" and ", ",").replace(" - ", ",");
    let mut subjects = Vec::new();
    for part in value.split([',', '&', '/', '|']) {
        let label = part.split(['[', '(']).next().unwrap_or_default().trim();
        let mut words: Vec<_> = label.split_whitespace().collect();
        while words.last().is_some_and(|last| {
            matches!(
                last.to_ascii_uppercase().as_str(),
                "RC" | "RY" | "AUTO" | "SN" | "AU" | "SP" | "SSP"
            ) || last.bytes().all(|b| b.is_ascii_digit())
        }) {
            words.pop();
        }
        let name = words.join(" ");
        if full_name(&name) && !subjects.contains(&name) {
            subjects.push(name);
        }
    }
    subjects
}

struct Attributes {
    season: String,
    set: String,
    parallel: Option<String>,
    grade: String,
    rookie: bool,
    auto: bool,
    serial: bool,
}

impl Attributes {
    fn accepts(&self, player: &Player) -> bool {
        let matches = |filter: &str, value: &str| {
            filter.trim().is_empty() || (!value.is_empty() && normalize(value) == normalize(filter))
        };
        matches(&player.season, &self.season)
            && matches(&player.set, &self.set)
            && matches(
                &player.parallel,
                self.parallel.as_deref().unwrap_or_default(),
            )
            && matches(&player.grade, &self.grade)
            && (!player.rookie || self.rookie)
            && (!player.auto || self.auto)
            && (!player.serial || self.serial)
    }
}

impl WatchPolicy<'_> {
    pub fn qualify(&self, card: &MarketCard, discovery: bool) -> Result<Vec<Match>, &'static str> {
        if card.format != ListingFormat::FixedPrice {
            return Err("Not Buy Now");
        }
        let ask = card
            .asking_cents
            .filter(|ask| (0..=1_000_000_000).contains(ask))
            .ok_or("Missing ask")?;
        let cost = self.config.buyer_fee_cents.map_or(ask, |extra| ask + extra);
        if discovery {
            if !self.config.discovery_enabled {
                return Err("Discovery disabled");
            }
            if !self.config.lower.accepts(cost) {
                return Err("Outside price band");
            }
        } else if !self.bands.iter().any(|band| band.accepts(cost)) {
            return Err("Outside price band");
        }
        let url = url::Url::parse(&card.source_url).map_err(|_| "Invalid card")?;
        let parts = url
            .path_segments()
            .ok_or("Invalid card")?
            .collect::<Vec<_>>();
        let ["Cards", "Hockey", _, set, _, subject, _, ..] = parts.as_slice() else {
            return Err("Not a hockey card");
        };
        let (left, right) = card.title.split_once(" · ").unwrap_or((&card.title, ""));
        let title =
            if !right.is_empty() && left.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
                right
            } else {
                left
            };
        let explicit = card
            .research
            .as_ref()
            .and_then(|meta| meta.player.as_deref());
        let mut people = subjects(explicit.unwrap_or(title));
        if explicit.is_none() && (people.is_empty() || !title.contains([',', '&', '/', '|'])) {
            let slug = decoded(subject);
            // Some catalog titles start with the set or subset; the validated
            // subject segment can still identify a complete player name.
            if people.is_empty()
                || (!self.names.contains_key(&normalize(&people[0]))
                    && self.names.contains_key(&normalize(&slug)))
            {
                people = subjects(&slug);
            }
        }
        if people.is_empty() {
            return Err("Missing player");
        }
        let mut selected = Vec::new();
        for person in &people {
            if let Some(index) = self.names.get(&normalize(person)) {
                if !selected.contains(index) {
                    selected.push(*index);
                }
            }
        }
        if discovery {
            if !selected.is_empty() {
                return Err("Outside discovery");
            }
            return Ok(people
                .into_iter()
                .map(|player| Match {
                    player,
                    tier: Tier::Discovery,
                })
                .collect());
        }
        if selected.is_empty() {
            return Err("Untracked player");
        }
        let metadata = listing_metadata(card);
        let set_label = metadata.set.unwrap_or_else(|| decoded(set));
        let mut labels = set_label.split(" - ");
        let set = labels.next().unwrap_or_default().to_string();
        let parallel = labels.last().map(str::to_owned);
        let condition = CardReference::from_market_url(&card.source_url)
            .map_err(|_| "Invalid card")?
            .condition();
        let has = |tag: &str| {
            card.title
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.eq_ignore_ascii_case(tag))
        };
        let attributes = Attributes {
            season: metadata.season.unwrap_or_default(),
            set,
            parallel,
            grade: match condition.as_deref() {
                None => "Raw".into(),
                Some(value) => decoded(value.strip_prefix("Graded ").unwrap_or(value)),
            },
            rookie: metadata.rc.unwrap_or_else(|| has("RC")),
            auto: has("AUTO")
                || has("Autograph")
                || has("Autographs")
                || has("Autographed")
                || condition.as_ref().is_some_and(|s| s.starts_with("After")),
            serial: metadata.numbered.unwrap_or_else(|| {
                metadata.print_run.is_some() || title.split_whitespace().any(is_serial) || has("SN")
            }),
        };
        let mut rejected = "Disabled player";
        let mut matches = Vec::new();
        for index in selected {
            let player = &self.config.players[index];
            if !player.enabled {
                continue;
            }
            if !self.config.band(player).accepts(cost) {
                rejected = "Outside price band";
            } else if !attributes.accepts(player) {
                rejected = "Player filters";
            } else {
                matches.push(Match {
                    player: player.name.clone(),
                    tier: player.tier,
                });
            }
        }
        if matches.is_empty() {
            Err(rejected)
        } else {
            Ok(matches)
        }
    }
}
