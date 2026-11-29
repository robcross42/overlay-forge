use regex::Regex;
use scraper::Html;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const VERSION: u32 = 3;
static HIDDEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(?:script|style)\s*>").unwrap());
static BREAKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</?(?:p|div|li|tr|h[1-6])\b[^>]*>|<br\b[^>]*>").unwrap());
static RATIO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d[\d,]*)\s*:\s*(\d[\d,]*)\b").unwrap());
static PRINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:#['’]?d\s+to\s+|serial[- ]numbered\s*/?|numbered\s*/|\(\s*/)(\d[\d,]*)\b")
        .unwrap()
});
static GUARANTEE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^guaranteed\s+(\d+)\s+(?:cards?\s+)?per\s+(pack|box|case)\b").unwrap()
});
static INTRO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^(?:(?:odds (?:are )?per (?:pack|box|case)|per[- ](?:pack|box|case) odds)\s*:|randomly inserted into (?:these|the) (?:specially marked )?(?:packs|boxes|cases) are [^:]{0,400}:)"
).unwrap()
});
static SCOPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bper (pack|box|case)\b").unwrap());
static MIXED_SCOPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bper (?:pack|box|case)\s*(?:or|and|/)\s*(?:per )?(?:pack|box|case)\b")
        .unwrap()
});
static UNITS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(packs?|box(?:es)?|cases?)\b").unwrap());
static ODDS_CUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\([^)]*(?:#|odds|varied|serial|limited)[^)]*\)|\b(?:parallel|autographs?|base set|print[- ]run|short[- ]print)\b").unwrap()
});

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub category: String,
    pub numerator: Option<u64>,
    pub denominator: Option<u64>,
    pub odds_scope: String,
    #[serde(default)]
    pub scope_source: Option<String>,
    pub guaranteed_quantity: Option<u64>,
    pub print_run: Option<u64>,
    pub raw_text: String,
    pub parser_confidence: String,
    pub parse_status: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Parsed {
    pub raw_content: String,
    pub normalized_text: String,
    pub parser_version: u32,
    pub parse_status: String,
    pub entries: Vec<Entry>,
}
pub fn text(html: &str) -> String {
    let visible = HIDDEN.replace_all(html, "");
    let breaks = BREAKS.replace_all(&visible, "\n");
    Html::parse_fragment(&breaks)
        .root_element()
        .text()
        .collect::<String>()
        .lines()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
fn number(value: &str) -> Option<u64> {
    value.replace(',', "").parse().ok().filter(|n| *n > 0)
}
fn segments(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut depth: u32 = 0;
    let chars: Vec<_> = line.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c == '(' {
            depth += 1;
        }
        if *c == ')' {
            depth = depth.saturating_sub(1);
        }
        let numeric_comma = *c == ','
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        let sentence_end = *c == '.' && chars.get(i + 1).is_some_and(|c| c.is_whitespace());
        if (*c == ';' || (*c == ',' && !numeric_comma) || sentence_end) && depth == 0 {
            if sentence_end {
                current.push(*c);
            }
            if !current.trim().is_empty() {
                result.push(current.trim().into());
            }
            current.clear();
        } else {
            current.push(*c);
        }
    }
    if !current.trim().is_empty() {
        result.push(current.trim().into());
    }
    result
}
fn source_note(raw: &str) -> bool {
    // Only recognizable context is excluded. Unfamiliar statements remain in
    // review, even when no numeric pattern can be extracted from them.
    let lower = raw.to_lowercase();
    let known = [
        "©",
        "copyright",
        "all rights reserved",
        "trademark",
        "officially licensed",
        "printed in",
        "no purchase necessary",
        "sweepstakes",
        "redemptions expire",
        "packs may contain",
        "this pack contains an assortment",
        "stated odds reflect",
        "no ratio is guaranteed",
        "will not honor expired redemptions",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    known
        && !RATIO.is_match(raw)
        && !PRINT.is_match(raw)
        && !GUARANTEE.is_match(raw)
        && !ODDS_CUE.is_match(raw)
}
fn context_entry(raw: String) -> Entry {
    Entry {
        category: String::new(),
        numerator: None,
        denominator: None,
        odds_scope: "unknown".into(),
        scope_source: None,
        guaranteed_quantity: None,
        print_run: None,
        raw_text: raw,
        parser_confidence: "source_context".into(),
        parse_status: "non_odds".into(),
    }
}
fn introduction(raw: &str) -> Option<(String, String, String)> {
    let prefix = INTRO.find(raw)?;
    let source = &raw[..prefix.end()];
    let mut units = UNITS
        .captures_iter(source)
        .map(|c| match c[1].to_ascii_lowercase().as_str() {
            "pack" | "packs" => "pack",
            "box" | "boxes" => "box",
            _ => "case",
        })
        .collect::<Vec<_>>();
    units.sort_unstable();
    units.dedup();
    if units.len() != 1 {
        return None;
    }
    Some((
        units[0].into(),
        source.into(),
        raw[prefix.end()..].trim().into(),
    ))
}
pub fn parse(html: &str) -> Parsed {
    let normalized_text = text(html);
    let mut entries = Vec::new();
    for line in normalized_text.lines() {
        if source_note(line) {
            entries.push(context_entry(line.into()));
            continue;
        }
        let mut paragraph_scope: Option<(String, String)> = None;
        let mut saw_odds = false;
        for mut raw in segments(line) {
            if saw_odds && INTRO.is_match(&raw) {
                // A second list declaration ends the first list's context.
                // Leave subsequent scope unresolved unless stated locally.
                paragraph_scope = None;
            }
            if !saw_odds {
                if let Some((scope, source, rest)) = introduction(&raw) {
                    entries.push(context_entry(source.clone()));
                    paragraph_scope = Some((scope, source));
                    raw = rest;
                    if raw.is_empty() {
                        continue;
                    }
                }
            }
            if source_note(&raw) {
                entries.push(context_entry(raw));
                continue;
            }
            saw_odds = true;
            let lower = raw.to_lowercase();
            let mut scope = SCOPE
                .captures_iter(&raw)
                .map(|c| c[1].to_lowercase())
                .collect::<Vec<_>>();
            scope.sort();
            scope.dedup();
            let ambiguous_scope = MIXED_SCOPE.is_match(&raw);
            let mut entry = Entry {
                category: raw.split('(').next().unwrap_or(&raw).trim().into(),
                numerator: None,
                denominator: None,
                odds_scope: if scope.len() == 1 && !ambiguous_scope {
                    scope[0].clone()
                } else {
                    "unknown".into()
                },
                scope_source: None,
                guaranteed_quantity: None,
                print_run: None,
                raw_text: raw.clone(),
                parser_confidence: "unresolved".into(),
                parse_status: "unresolved".into(),
            };
            let ratios: Vec<_> = RATIO.captures_iter(&raw).collect();
            if ratios.len() == 1 {
                let n = number(&ratios[0][1]);
                let d = number(&ratios[0][2]);
                if n.is_some() && d.is_some() {
                    entry.numerator = n;
                    entry.denominator = d;
                }
            }
            if entry.numerator.is_some() && scope.is_empty() && !ambiguous_scope {
                if let Some((scope, source)) = &paragraph_scope {
                    entry.odds_scope = scope.clone();
                    entry.scope_source = Some(source.clone());
                }
            }
            let prints: Vec<_> = PRINT.captures_iter(&raw).collect();
            if prints.len() == 1 {
                entry.print_run = number(&prints[0][1]);
            }
            if lower.contains("#’d 1-of-1") || lower.contains("#'d 1-of-1") {
                entry.print_run = Some(1);
            }
            if let Some(capture) = GUARANTEE.captures(&raw) {
                if !lower.contains("average") && !lower.contains("not guaranteed") {
                    entry.guaranteed_quantity = number(&capture[1]);
                    entry.odds_scope = capture[2].to_lowercase();
                }
            }
            if entry.print_run.is_some()
                || entry.guaranteed_quantity.is_some()
                || entry.numerator.is_some()
            {
                entry.parse_status =
                    if entry.numerator.is_some() && entry.odds_scope == "unknown" {
                        "scope_unknown"
                    } else {
                        "parsed"
                    }
                    .into();
                entry.parser_confidence = if entry.scope_source.is_some() {
                    "explicit_paragraph_scope"
                } else {
                    "explicit_pattern_only"
                }
                .into();
            }
            entries.push(entry);
        }
    }
    let odds_entries: Vec<_> = entries
        .iter()
        .filter(|e| e.parse_status != "non_odds")
        .collect();
    let parse_status = if entries.is_empty() {
        "missing"
    } else if odds_entries.is_empty() {
        "no_odds"
    } else if odds_entries.iter().all(|e| e.parse_status == "parsed") {
        "parsed"
    } else {
        "review"
    }
    .into();
    Parsed {
        raw_content: html.into(),
        normalized_text,
        parser_version: VERSION,
        parse_status,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legal_notes_are_separate_without_hiding_unfamiliar_odds() {
        let html = "<p>© 2026 Example. All rights reserved. Officially licensed product.</p><p>Mystery parallel (Varied #’ing)</p><p>Stated odds reflect an average of the entire production run; no ratio is guaranteed within an individual pack, box, or case.</p><p>Packs may contain time sensitive redemptions. Redemptions expire in two years.</p>";
        let p = parse(html);
        assert_eq!(p.raw_content, html);
        assert_eq!(
            p.entries
                .iter()
                .filter(|e| e.parse_status == "non_odds")
                .count(),
            3
        );
        assert_eq!(
            p.entries
                .iter()
                .filter(|e| e.parse_status == "unresolved")
                .count(),
            1
        );
        assert_eq!(p.parse_status, "review");
        let mixed = parse("© Example. Mystery parallel (Varied #’ing)");
        assert_eq!(mixed.entries[0].parse_status, "non_odds");
        assert_eq!(mixed.entries[1].parse_status, "unresolved");
        assert_eq!(
            parse("<p>© Example. All rights reserved.</p>").parse_status,
            "no_odds"
        );
        assert_eq!(parse("").parse_status, "missing");
    }
    #[test]
    fn explicit_list_scope_has_provenance_and_stays_within_its_paragraph() {
        let p = parse("<p>This pack contains an assortment of hockey cards. Randomly inserted into these specially marked packs are the following base set and insert cards: Base Set (1:1), Silver Parallel (1:4), Rare (1:1,009). Stated odds reflect an average of the entire production run.</p><p>Other (1:8)</p>");
        for e in p.entries.iter().filter(|e| e.numerator.is_some()).take(3) {
            assert_eq!(e.odds_scope, "pack");
            assert!(e
                .scope_source
                .as_ref()
                .unwrap()
                .starts_with("Randomly inserted"));
            assert_eq!(e.parser_confidence, "explicit_paragraph_scope");
        }
        assert_eq!(p.entries.last().unwrap().parse_status, "scope_unknown");
        assert_eq!(p.entries.last().unwrap().scope_source, None);
        for (intro, expected) in [("Odds per box:", "box"), ("Per-case odds:", "case")] {
            let p = parse(&format!("{intro} Base (1:4), Silver (1:8)"));
            assert_eq!(p.entries[2].odds_scope, expected);
        }
    }
    #[test]
    fn scope_conflicts_and_local_scope_are_not_spread_to_other_cards() {
        let p = parse("Odds per pack: A (1:4 per box), B (1:8 per pack per case), C (1:12)");
        assert_eq!(p.entries[1].odds_scope, "box");
        assert_eq!(p.entries[1].scope_source, None);
        assert_eq!(p.entries[2].odds_scope, "unknown");
        assert_eq!(p.entries[3].odds_scope, "pack");
        let p = parse("Odds per pack or box: A (1:4), B (1:8)");
        assert_eq!(p.entries[0].odds_scope, "unknown");
        assert_eq!(p.entries[1].odds_scope, "unknown");
        let p = parse("Odds per pack: A (1:4); Odds per box: B (1:8), C (1:12)");
        assert_eq!(p.entries.last().unwrap().odds_scope, "unknown");
    }
    #[test]
    fn preserves_uncertainty_and_numeric_commas() {
        let p = parse(
            "<p>Base (1:1 per pack), Rare (1:1,009), Gold (#’d to 99); Mystery (Varied #’ing)</p>",
        );
        assert_eq!(p.entries.len(), 4);
        assert_eq!(p.entries[0].odds_scope, "pack");
        assert_eq!(p.entries[1].denominator, Some(1009));
        assert_eq!(p.entries[1].parse_status, "scope_unknown");
        assert_eq!(p.entries[2].print_run, Some(99));
        assert_eq!(p.entries[3].parse_status, "unresolved");
        assert_eq!(p.parse_status, "review");
    }
    #[test]
    fn normalizes_html_without_executing_it() {
        assert_eq!(
            text("<p>A &amp; B<br>C</p><script>secret()</script><style>x</style><p>D</p>"),
            "A & B\nC\nD"
        );
    }
    #[test]
    fn guarantees_are_not_averages_or_ratios() {
        assert_eq!(
            parse("Guaranteed 2 per box").entries[0].guaranteed_quantity,
            Some(2)
        );
        for s in [
            "Guaranteed 2 per box on average",
            "Not guaranteed 2 per box",
            "Base (1:0)",
            "A 1:4 or 1:8",
        ] {
            let p = parse(s);
            assert_eq!(p.entries[0].parse_status, "unresolved");
        }
    }
    #[test]
    fn numeric_urls_and_dates_are_not_print_runs() {
        for text in ["Visit https://example.test/2026/99", "Expires 12/31/2026"] {
            assert_eq!(parse(text).entries[0].print_run, None);
        }
        assert_eq!(parse("Gold (/99)").entries[0].print_run, Some(99));
    }
}
