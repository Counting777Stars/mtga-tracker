//! Mana-cost parsing for the Phase 4A threat/tricks engine.
//!
//! MTGA/Scryfall style strings (`{2}{U}{U}`, `{W/U}`, `{2/W}`, `{U/P}`, `{X}{R}`)
//! are parsed into pip counts so `evaluate_open_mana_tricks` can decide whether an
//! instant/flash card is castable with the opponent's currently open mana.
//!
//! Deliberate approximations (documented, unit-tested):
//! - `{X}` and `{S}` are treated as generic/free (we cannot know how much X the
//!   opponent intends to spend, and snow mana is not modelled);
//! - Phyrexian pips are treated as payable with life (2 life) and therefore do not
//!   consume mana; the UI wording stays heuristic.
//! - Hybrid pips are resolved greedily against the available color counts, with a
//!   generic alternative falling back to the remaining open-mana budget.

use std::collections::BTreeMap;

/// One hybrid pip: either a generic amount or one colored mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HybridPip {
    /// `{2/W}` — either 2 generic or one W.
    GenericOrColor { generic: u8, color: usize },
    /// `{W/U}` — either one W or one U.
    ColorOrColor { first: usize, second: usize },
}

/// Parsed mana cost. `total` is the *minimum* mana needed (hybrid = 1, X = 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedManaCost {
    pub total: u32,
    /// W/U/B/R/G single-color pips.
    pub colors: [u8; 5],
    pub hybrids: Vec<HybridPip>,
    /// Phyrexian pips (paid with life in this approximation).
    pub phyrexian: u32,
    pub has_x: bool,
}

const COLOR_LETTERS: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

fn color_index(token: &str) -> Option<usize> {
    let ch = token.chars().next()?.to_ascii_uppercase();
    COLOR_LETTERS.iter().position(|letter| *letter == ch)
}

/// Parses a mana-cost string; unknown symbols are ignored rather than failing.
pub fn parse_mana_cost(raw: &str) -> ParsedManaCost {
    let mut parsed = ParsedManaCost::default();
    let text = raw.trim();
    if text.is_empty() {
        return parsed;
    }

    let mut saw_token = false;
    let mut depth = 0usize;
    let mut buffer = String::new();
    for ch in text.chars() {
        match ch {
            '{' => {
                depth += 1;
                buffer.clear();
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    saw_token = true;
                    apply_token(&mut parsed, &buffer);
                    buffer.clear();
                }
            }
            _ => {
                if depth > 0 {
                    buffer.push(ch);
                }
            }
        }
    }

    if !saw_token {
        // Fallback for unbraced strings (e.g. `2 U`): count digits as generic and
        // any standalone color letter as a pip.
        let mut generic = 0u32;
        for word in text.split_whitespace() {
            if let Ok(value) = word.parse::<u32>() {
                generic += value;
                continue;
            }
            if let Some(index) = color_index(word) {
                parsed.colors[index] = parsed.colors[index].saturating_add(1);
            }
        }
        parsed.total = parsed.total.saturating_add(generic).saturating_add(
            parsed.colors.iter().map(|count| u32::from(*count)).sum::<u32>(),
        );
    }
    parsed
}

fn apply_token(parsed: &mut ParsedManaCost, raw: &str) {
    let token = raw.trim().to_ascii_uppercase();
    if token.is_empty() {
        return;
    }
    if token == "X" || token == "Y" || token == "Z" {
        parsed.has_x = true;
        return;
    }
    if token == "C" || token == "S" {
        parsed.total = parsed.total.saturating_add(1);
        return;
    }
    if let Ok(generic) = token.parse::<u32>() {
        parsed.total = parsed.total.saturating_add(generic);
        return;
    }

    if let Some((left, right)) = token.split_once('/') {
        let left = left.trim();
        let right = right.trim();
        if right == "P" {
            // {W/P}: payable with 2 life; keep a counter for diagnostics only.
            parsed.phyrexian = parsed.phyrexian.saturating_add(1);
            return;
        }
        let left_generic = left.parse::<u8>().ok();
        let left_color = color_index(left);
        let right_color = color_index(right);
        match (left_generic, left_color, right_color) {
            (Some(generic), _, Some(color)) => {
                parsed.hybrids.push(HybridPip::GenericOrColor { generic, color });
                parsed.total = parsed.total.saturating_add(1);
            }
            (_, Some(first), Some(second)) => {
                parsed.hybrids.push(HybridPip::ColorOrColor { first, second });
                parsed.total = parsed.total.saturating_add(1);
            }
            _ => {}
        }
        return;
    }

    if let Some(index) = color_index(&token) {
        parsed.colors[index] = parsed.colors[index].saturating_add(1);
        parsed.total = parsed.total.saturating_add(1);
    }
}

/// Fallback for cards whose `mana_cost` string is missing: use CMC as generic.
pub fn from_cmc(cmc: f64) -> ParsedManaCost {
    let mut parsed = ParsedManaCost::default();
    if cmc.is_finite() && cmc > 0.0 {
        parsed.total = cmc.ceil() as u32;
    }
    parsed
}

/// Whether the cost can be paid with `total_open` mana and the given WUBRG counts.
pub fn is_castable(
    cost: &ParsedManaCost,
    total_open: u32,
    colors: &BTreeMap<String, u32>,
) -> bool {
    if cost.total > total_open {
        return false;
    }
    let mut available = [0u32; 5];
    for (index, letter) in COLOR_LETTERS.iter().enumerate() {
        available[index] = colors.get(&letter.to_string()).copied().unwrap_or(0);
    }
    for index in 0..5 {
        let need = u32::from(cost.colors[index]);
        if available[index] < need {
            return false;
        }
        available[index] -= need;
    }

    let mut generic_budget = total_open.saturating_sub(cost.total);
    for hybrid in &cost.hybrids {
        match hybrid {
            HybridPip::ColorOrColor { first, second } => {
                if available[*first] > 0 {
                    available[*first] -= 1;
                } else if available[*second] > 0 {
                    available[*second] -= 1;
                } else {
                    return false;
                }
            }
            HybridPip::GenericOrColor { generic, color } => {
                if available[*color] > 0 {
                    available[*color] -= 1;
                } else {
                    // `total` counted this pip as 1; paying the generic side needs
                    // `generic - 1` extra mana from the remaining budget.
                    let needed_extra = u32::from(*generic).saturating_sub(1);
                    if generic_budget >= needed_extra {
                        generic_budget -= needed_extra;
                    } else {
                        return false;
                    }
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{from_cmc, is_castable, parse_mana_cost, HybridPip};
    use std::collections::BTreeMap;

    fn colors(pairs: &[(&str, u32)]) -> BTreeMap<String, u32> {
        pairs
            .iter()
            .map(|(color, count)| ((*color).to_string(), *count))
            .collect()
    }

    #[test]
    fn parses_generic_and_colored_pips() {
        let cost = parse_mana_cost("{2}{U}{U}");
        assert_eq!(cost.total, 4);
        assert_eq!(cost.colors, [0, 2, 0, 0, 0]);
        assert!(is_castable(&cost, 4, &colors(&[("U", 2)])));
        assert!(!is_castable(&cost, 3, &colors(&[("U", 2)])));
        assert!(!is_castable(&cost, 4, &colors(&[("U", 1)])));
    }

    #[test]
    fn parses_hybrid_pips() {
        let cost = parse_mana_cost("{W/U}{W/U}");
        assert_eq!(cost.total, 2);
        assert_eq!(cost.hybrids.len(), 2);
        assert!(matches!(
            cost.hybrids[0],
            HybridPip::ColorOrColor { first: 0, second: 1 }
        ));
        assert!(is_castable(&cost, 2, &colors(&[("W", 1), ("U", 1)])));
        assert!(is_castable(&cost, 2, &colors(&[("U", 2)])));
        assert!(!is_castable(&cost, 2, &colors(&[("B", 2)])));

        let generic_hybrid = parse_mana_cost("{2/W}");
        assert_eq!(generic_hybrid.total, 1);
        assert!(is_castable(&generic_hybrid, 3, &colors(&[("W", 1)])));
        assert!(is_castable(&generic_hybrid, 3, &colors(&[])));
    }

    #[test]
    fn phyrexian_and_x_are_approximated() {
        let phyrexian = parse_mana_cost("{U/P}");
        assert_eq!(phyrexian.phyrexian, 1);
        assert_eq!(phyrexian.total, 0);
        assert!(is_castable(&phyrexian, 0, &colors(&[])));

        let x_spell = parse_mana_cost("{X}{R}");
        assert!(x_spell.has_x);
        assert_eq!(x_spell.total, 1);
        assert!(is_castable(&x_spell, 1, &colors(&[("R", 1)])));
    }

    #[test]
    fn empty_cost_falls_back_to_cmc() {
        assert_eq!(from_cmc(3.0).total, 3);
        assert_eq!(from_cmc(0.0).total, 0);
        assert!(parse_mana_cost("").total == 0);
    }

    #[test]
    fn unknown_symbols_do_not_panic() {
        let cost = parse_mana_cost("{Q}{T}2");
        assert_eq!(cost.total, 0);
    }
}
