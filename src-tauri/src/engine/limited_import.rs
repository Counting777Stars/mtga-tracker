//! Pure parser for MTGA deck exports / numeric arena-id pool lists.
//!
//! The command layer resolves names against SQLite; this module has no I/O so the
//! format rules stay unit-testable without a running app.

use std::collections::BTreeMap;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPoolLine {
    pub line_number: usize,
    pub raw: String,
    pub qty: u32,
    pub name: Option<String>,
    pub set_code: Option<String>,
    pub arena_id: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedLimitedPool {
    pub lines: Vec<ParsedPoolLine>,
    pub basic_lands_skipped: u32,
    pub detected_set_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolveUnresolvedLine {
    pub line: usize,
    pub raw: String,
    pub name: String,
    pub set_code: Option<String>,
    pub qty: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolveLimitedPoolResult {
    pub arena_ids: Vec<i64>,
    pub resolved_count: u32,
    pub basic_lands_skipped: u32,
    pub detected_set_code: Option<String>,
    pub unresolved: Vec<ResolveUnresolvedLine>,
}

fn is_section_header(line: &str) -> bool {
    matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "deck"
            | "sideboard"
            | "commander"
            | "companion"
            | "maindeck"
            | "main"
            | "套牌"
            | "主牌"
            | "备牌"
            | "指挥官"
            | "行侣"
    )
}

fn is_basic_land_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "plains" | "island" | "swamp" | "mountain" | "forest" | "wastes"
    )
}

/// Normalize card names for DB matching and display in unresolved rows.
pub fn normalize_card_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = false;
    for ch in raw.trim().chars() {
        let mapped = match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{00a0}' => ' ',
            other => other,
        };
        if mapped.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(mapped);
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn parse_set_and_collector(rest: &str) -> (String, Option<String>) {
    let trimmed = rest.trim_end();
    let Some(open) = trimmed.rfind(" (") else {
        return (trimmed.to_string(), None);
    };
    let Some(close_rel) = trimmed[open + 1..].find(')') else {
        return (trimmed.to_string(), None);
    };
    let close = open + 1 + close_rel;
    let inside = &trimmed[open + 2..close];
    let after = trimmed[close + 1..].trim();
    let valid_set = (2..=6).contains(&inside.len())
        && inside.chars().all(|ch| ch.is_ascii_alphanumeric());
    let valid_collector = after.is_empty()
        || (!after.chars().any(char::is_whitespace)
            && after
                .chars()
                .any(|ch| ch.is_ascii_digit() || ch == '*' || ch == '★'));
    if !valid_set || !valid_collector {
        return (trimmed.to_string(), None);
    }
    let name = trimmed[..open].trim();
    if name.is_empty() {
        return (trimmed.to_string(), None);
    }
    (name.to_string(), Some(inside.trim().to_string()))
}

fn parse_quantity(line: &str) -> Option<(u32, &str)> {
    let mut split = line.splitn(2, char::is_whitespace);
    let first = split.next()?.trim();
    let rest = split.next().unwrap_or("").trim();
    if rest.is_empty() {
        return None;
    }
    let digits = first.trim_end_matches(['x', 'X']);
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let quantity = digits.parse::<u32>().ok()?;
    (quantity > 0).then_some((quantity, rest))
}

pub fn parse_limited_pool_text(text: &str) -> ParsedLimitedPool {
    let mut parsed = ParsedLimitedPool::default();
    let mut saw_card = false;
    let mut set_counts: BTreeMap<String, u32> = BTreeMap::new();

    for (index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if is_section_header(line) {
            continue;
        }

        // Pure numeric arena-id list: spaces, commas or semicolons.
        let id_tokens: Vec<&str> = line
            .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
            .filter(|token| !token.is_empty())
            .collect();
        if !id_tokens.is_empty()
            && id_tokens
                .iter()
                .all(|token| token.parse::<i64>().is_ok_and(|id| id > 0))
        {
            let ids: Vec<i64> = id_tokens
                .iter()
                .filter_map(|token| token.parse::<i64>().ok())
                .collect();
            for arena_id in ids {
                parsed.lines.push(ParsedPoolLine {
                    line_number: index + 1,
                    raw: line.to_string(),
                    qty: 1,
                    name: None,
                    set_code: None,
                    arena_id: Some(arena_id),
                });
            }
            saw_card = true;
            continue;
        }

        let Some((qty, rest)) = parse_quantity(line) else {
            // Metadata before the first card/section is ignored; malformed lines
            // after cards become unresolved rows for the UI.
            if saw_card {
                parsed.lines.push(ParsedPoolLine {
                    line_number: index + 1,
                    raw: line.to_string(),
                    qty: 1,
                    name: Some(normalize_card_name(line)),
                    set_code: None,
                    arena_id: None,
                });
            }
            continue;
        };

        let (raw_name, set_code) = parse_set_and_collector(rest);
        let name = normalize_card_name(&raw_name);
        if name.is_empty() {
            continue;
        }
        if is_basic_land_name(&name) {
            parsed.basic_lands_skipped = parsed.basic_lands_skipped.saturating_add(qty);
            saw_card = true;
            continue;
        }
        if let Some(code) = &set_code {
            *set_counts.entry(code.to_ascii_uppercase()).or_default() += qty;
        }
        parsed.lines.push(ParsedPoolLine {
            line_number: index + 1,
            raw: line.to_string(),
            qty,
            name: Some(name),
            set_code: set_code.map(|code| code.to_ascii_uppercase()),
            arena_id: None,
        });
        saw_card = true;
    }

    parsed.detected_set_code = set_counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(code, _)| code);
    parsed
}

pub fn is_basic_land_row(name: &str, types: &[String]) -> bool {
    is_basic_land_name(name)
        || (types
            .iter()
            .any(|kind| kind.eq_ignore_ascii_case("land"))
            && types.iter().any(|kind| kind.eq_ignore_ascii_case("basic")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mtga_deck_and_sideboard_with_basics() {
        let text = "Deck\n2 Shuttle Ace (TRK) 36\n1 Island (NEO) 295\n\nSideboard\n1 Final Frontier (TRK) 198\n";
        let parsed = parse_limited_pool_text(text);
        assert_eq!(parsed.lines.len(), 2);
        assert_eq!(parsed.lines[0].qty, 2);
        assert_eq!(parsed.lines[0].name.as_deref(), Some("Shuttle Ace"));
        assert_eq!(parsed.lines[0].set_code.as_deref(), Some("TRK"));
        assert_eq!(parsed.basic_lands_skipped, 1);
        assert_eq!(parsed.detected_set_code.as_deref(), Some("TRK"));
    }

    #[test]
    fn parses_numeric_ids_commas_and_optional_x() {
        let text = "101, 102\n2x Card Name (TRK)\n";
        let parsed = parse_limited_pool_text(text);
        assert_eq!(parsed.lines.len(), 3);
        assert_eq!(parsed.lines[0].arena_id, Some(101));
        assert_eq!(parsed.lines[1].arena_id, Some(102));
        assert_eq!(parsed.lines[2].qty, 2);
        assert_eq!(parsed.lines[2].set_code.as_deref(), Some("TRK"));
    }

    #[test]
    fn normalizes_curly_quotes_and_dashes() {
        assert_eq!(normalize_card_name("  A  –  B’s  "), "A - B's");
        assert_eq!(
            normalize_card_name("Dr. Leonard “Bones” McCoy"),
            "Dr. Leonard \"Bones\" McCoy"
        );
    }

    #[test]
    fn accepts_letter_and_symbol_collector_numbers() {
        for line in [
            "1 Card Name (TRK) 36a",
            "1 Card Name (SPG) SPG-14",
            "1 Card Name (TRK) 295★",
        ] {
            let parsed = parse_limited_pool_text(line);
            assert_eq!(parsed.lines.len(), 1, "{line}");
            assert_eq!(parsed.lines[0].name.as_deref(), Some("Card Name"));
            assert_eq!(parsed.lines[0].qty, 1);
        }
    }

    #[test]
    fn ignores_metadata_before_first_card() {
        let parsed = parse_limited_pool_text("Arena Export\n\nDeck\n1 Card (TRK)\n");
        assert_eq!(parsed.lines.len(), 1);
        assert_eq!(parsed.lines[0].name.as_deref(), Some("Card"));
    }
}
