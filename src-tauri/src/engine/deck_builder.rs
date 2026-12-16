//! Phase 5A-3a: pure local 40-card limited deck builder.
//!
//! Inputs are already resolved local cards/ratings; no DB, network or Tauri
//! dependencies live here. The command layer loads a draft pool and calls this.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::engine::draft_advisor::{DraftCardProfile, DraftRating};

const WUBRG: [&str; 5] = ["W", "U", "B", "R", "G"];

#[derive(Debug, Clone, PartialEq)]
pub struct DeckPoolCard {
    pub card: DraftCardProfile,
    pub rating: Option<DraftRating>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeckEntry {
    pub arena_id: i64,
    pub name_en: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BasicLandEntry {
    pub color: String,
    pub name_en: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BuiltLimitedDeck {
    pub engine_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    pub colors: Vec<String>,
    pub splash_colors: Vec<String>,
    pub land_count: u32,
    pub spell_count: u32,
    pub main: Vec<DeckEntry>,
    pub sideboard: Vec<DeckEntry>,
    pub basics: Vec<BasicLandEntry>,
    pub pips: BTreeMap<String, u32>,
    pub total_score: f64,
}

impl BuiltLimitedDeck {
    /// Standard MTGA import text (`Deck` + `Sideboard`), basics included.
    pub fn to_mtga_text(&self) -> String {
        let mut text = String::from("Deck\n");
        for entry in &self.main {
            text.push_str(&format!("{} {}\n", entry.count, entry.name_en));
        }
        for basic in &self.basics {
            text.push_str(&format!("{} {}\n", basic.count, basic.name_en));
        }
        text.push_str("\nSideboard\n");
        for entry in &self.sideboard {
            text.push_str(&format!("{} {}\n", entry.count, entry.name_en));
        }
        text
    }
}

fn color_key(color: &str) -> Option<&'static str> {
    WUBRG
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(color.trim()))
        .copied()
}

fn normalize_colors(colors: &[String]) -> Vec<String> {
    let mut out: Vec<String> = colors
        .iter()
        .filter_map(|color| color_key(color).map(str::to_string))
        .collect();
    out.sort_by_key(|color| WUBRG.iter().position(|candidate| candidate == color));
    out.dedup();
    out
}

fn card_colors(card: &DraftCardProfile) -> Vec<String> {
    normalize_colors(&card.colors)
}

fn card_fits(card: &DraftCardProfile, colors: &[String]) -> bool {
    let card_colors = card_colors(card);
    card_colors.is_empty() || card_colors.iter().all(|color| colors.contains(color))
}

fn is_basic_land(card: &DraftCardProfile) -> bool {
    if card.types.iter().any(|kind| kind.eq_ignore_ascii_case("basic")) {
        return true;
    }
    matches!(
        card.name_en.trim().to_ascii_lowercase().as_str(),
        "plains" | "island" | "swamp" | "mountain" | "forest" | "wastes"
    )
}

/// Real MTGA/Scryfall rows leave `colors` empty for lands. Derive produced
/// colors from Oracle text symbols and "any color" wording instead.
fn land_produced_colors(card: &DraftCardProfile) -> Vec<String> {
    if !card.colors.is_empty() {
        return card_colors(card);
    }
    let text = card.en_text.to_ascii_lowercase();
    if text.contains("any color") || text.contains("any one color") {
        return WUBRG.iter().map(|color| color.to_string()).collect();
    }
    let upper = card.en_text.to_ascii_uppercase();
    let mut colors: Vec<String> = WUBRG
        .iter()
        .filter(|color| upper.contains(&format!("{{{color}}}")))
        .map(|color| color.to_string())
        .collect();
    // Hybrid production such as `{W/U}` counts both parts.
    for part in upper.split('{').skip(1) {
        let inner = part.split('}').next().unwrap_or_default();
        for symbol in inner.split('/') {
            if let Some(color) = color_key(symbol) {
                colors.push(color.to_string());
            }
        }
    }
    normalize_colors(&colors)
}

fn land_fits(card: &DraftCardProfile, colors: &[String]) -> bool {
    let produced = land_produced_colors(card);
    if produced.is_empty() {
        return false;
    }
    if produced.len() == 1 {
        return colors.contains(&produced[0]);
    }
    // Any-color and tri-color lands are useful as fixing as long as they
    // overlap at least two deck colors; single-color fixing is covered above.
    produced.iter().filter(|color| colors.contains(color)).count() >= 2
}

fn rating_score(card: &DraftCardProfile, rating: Option<&DraftRating>) -> f64 {
    if let Some(rating) = rating {
        let mut score = 50.0;
        if let Some(gih) = rating.gih_wr {
            score += ((gih - 0.50) * 180.0).clamp(-25.0, 45.0);
        }
        if let Some(iwd) = rating.iwd {
            score += (iwd * 100.0).clamp(-8.0, 8.0);
        }
        if let Some(grade) = rating.grade.as_deref() {
            score += match grade.trim().to_ascii_uppercase().as_str() {
                "A+" | "A" => 5.0,
                "B" => 2.0,
                "D" => -2.0,
                _ => 0.0,
            };
        }
        return score;
    }
    let mut score = match card.rarity.trim().to_ascii_lowercase().as_str() {
        "mythic" => 58.0,
        "rare" => 55.0,
        "uncommon" => 51.0,
        _ => 50.0,
    };
    if card.is_creature() {
        score += 1.0;
    }
    if card.has_text("destroy target")
        || card.has_text("exile target")
        || (card.has_text("deals") && card.has_text("damage to target"))
    {
        score += 3.0;
    }
    score
}

fn score_card(card: &DraftCardProfile, rating: Option<&DraftRating>, colors: &[String]) -> f64 {
    let mut score = rating_score(card, rating);
    let card_colors = card_colors(card);
    if card_colors.is_empty() {
        return score;
    }
    let overlap = card_colors
        .iter()
        .filter(|color| colors.contains(color))
        .count();
    if overlap == 0 {
        score -= 12.0;
    } else if overlap == card_colors.len() {
        score += 8.0;
    } else {
        score += 2.0;
    }
    score
}

fn evaluate_colors(pool: &[DeckPoolCard], colors: &[String], spell_target: usize) -> f64 {
    let mut scores: Vec<f64> = pool
        .iter()
        .filter(|entry| !entry.card.is_land() && card_fits(&entry.card, colors))
        .map(|entry| score_card(&entry.card, entry.rating.as_ref(), colors))
        .collect();
    scores.sort_by(f64::total_cmp);
    scores.reverse();
    let mut total: f64 = scores.into_iter().take(spell_target).sum();
    if colors.len() == 1 {
        total += 6.0; // Stability bonus for genuinely open mono-color pools.
    }
    total
}

fn colors_from_pool(pool: &[DeckPoolCard], spell_target: usize) -> Vec<String> {
    let mut best: Option<(f64, Vec<String>)> = None;
    for color in WUBRG {
        let colors = vec![color.to_string()];
        let total = evaluate_colors(pool, &colors, spell_target);
        if best.as_ref().is_none_or(|(best_score, _)| total > *best_score) {
            best = Some((total, colors));
        }
    }
    for left in 0..WUBRG.len() {
        for right in (left + 1)..WUBRG.len() {
            let colors = vec![WUBRG[left].to_string(), WUBRG[right].to_string()];
            let total = evaluate_colors(pool, &colors, spell_target);
            if best.as_ref().is_none_or(|(best_score, _)| total > *best_score) {
                best = Some((total, colors));
            }
        }
    }
    best.map(|(_, colors)| colors).unwrap_or_default()
}

fn parse_pips(mana_cost: &str) -> BTreeMap<String, u32> {
    let upper = mana_cost.to_ascii_uppercase();
    let mut pips = BTreeMap::new();
    for part in upper.split('{').skip(1) {
        let inner = part.split('}').next().unwrap_or_default();
        for symbol in inner.split('/') {
            if let Some(color) = color_key(symbol) {
                *pips.entry(color.to_string()).or_default() += 1;
            }
        }
    }
    pips
}

fn single_pip_color(card: &DraftCardProfile) -> Option<String> {
    let pips = parse_pips(&card.mana_cost);
    if pips.len() == 1 && pips.values().sum::<u32>() == 1 {
        return pips.keys().next().cloned();
    }
    None
}

fn has_source_for_color(pool: &[DeckPoolCard], color: &str) -> bool {
    pool.iter().any(|entry| {
        entry.card.is_land()
            && !is_basic_land(&entry.card)
            && land_produced_colors(&entry.card).iter().any(|produced| produced == color)
    })
}

fn basic_name(color: &str) -> String {    match color {
        "W" => "Plains",
        "U" => "Island",
        "B" => "Swamp",
        "R" => "Mountain",
        "G" => "Forest",
        _ => "Wastes",
    }
    .to_string()
}

fn allocate_basics(pips: &BTreeMap<String, u32>, total: u32) -> Vec<BasicLandEntry> {
    if total == 0 {
        return Vec::new();
    }
    let mut colors: Vec<String> = pips
        .iter()
        .filter(|(_, count)| **count > 0)
        .map(|(color, count)| (color.clone(), *count))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(color, _)| color)
        .collect();
    if colors.is_empty() {
        colors = vec!["W".to_string()];
    }
    if total < colors.len() as u32 {
        let mut ranked = colors;
        ranked.sort_by_key(|color| std::cmp::Reverse(*pips.get(color).unwrap_or(&0)));
        return ranked
            .into_iter()
            .take(total as usize)
            .map(|color| BasicLandEntry {
                name_en: basic_name(&color),
                color,
                count: 1,
            })
            .collect();
    }
    let mut counts: BTreeMap<String, u32> = colors
        .iter()
        .map(|color| (color.clone(), 1u32))
        .collect();
    let mut remaining = total.saturating_sub(colors.len() as u32);
    let total_pips: u32 = pips.values().sum::<u32>().max(1);
    while remaining > 0 {
        let mut best_color = colors[0].clone();
        let mut best_deficit = f64::NEG_INFINITY;
        for color in &colors {
            let target = total as f64 * (*pips.get(color).unwrap_or(&0) as f64) / total_pips as f64;
            let current = *counts.get(color).unwrap_or(&0) as f64;
            if target - current > best_deficit {
                best_deficit = target - current;
                best_color = color.clone();
            }
        }
        *counts.entry(best_color).or_default() += 1;
        remaining -= 1;
    }
    colors
        .into_iter()
        .filter_map(|color| {
            let count = counts.get(&color).copied().unwrap_or(0);
            (count > 0).then(|| BasicLandEntry {
                name_en: basic_name(&color),
                color,
                count,
            })
        })
        .collect()
}

/// Pip counters for a set of main-deck cards (used by AI deck mapping/UI).
pub fn pips_for_cards(cards: &[DraftCardProfile]) -> BTreeMap<String, u32> {
    let mut pips = BTreeMap::new();
    for card in cards {
        for (color, count) in parse_pips(&card.mana_cost) {
            *pips.entry(color).or_default() += count;
        }
    }
    pips
}

/// Recompute only the basic-land split after the user manually swaps spells.
/// `land_count` includes nonbasic lands; `nonbasic_land_count` is subtracted.
pub fn recompute_basics(
    main_spells: &[DraftCardProfile],
    land_count: u32,
    nonbasic_land_count: u32,
) -> Vec<BasicLandEntry> {
    let mut pips: BTreeMap<String, u32> = BTreeMap::new();
    for card in main_spells {
        for (color, count) in parse_pips(&card.mana_cost) {
            *pips.entry(color).or_default() += count;
        }
    }
    allocate_basics(&pips, land_count.saturating_sub(nonbasic_land_count))
}

fn aggregate(entries: impl Iterator<Item = (i64, String)>) -> Vec<DeckEntry> {
    let mut map: BTreeMap<i64, DeckEntry> = BTreeMap::new();
    for (arena_id, name_en) in entries {
        map.entry(arena_id)
            .and_modify(|entry| entry.count += 1)
            .or_insert(DeckEntry {
                arena_id,
                name_en,
                count: 1,
            });
    }
    let mut out: Vec<DeckEntry> = map.into_values().collect();
    out.sort_by(|left, right| {
        left.arena_id
            .cmp(&right.arena_id)
            .then_with(|| left.name_en.cmp(&right.name_en))
    });
    out
}

/// Build a local 40-card limited deck. `land_count` is clamped to 15..=18.
/// `preferred_colors` accepts one or two WUBRG colors; empty auto-selects the
/// best two-color pairing from the pool.
pub fn build_limited_deck(
    pool: &[DeckPoolCard],
    land_count: u32,
    preferred_colors: &[String],
) -> BuiltLimitedDeck {
    let land_count = land_count.clamp(15, 18);
    let spell_target = (40 - land_count) as usize;
    let preferred = normalize_colors(preferred_colors);
    let colors = if preferred.is_empty() {
        colors_from_pool(pool, spell_target)
    } else {
        preferred.into_iter().take(2).collect()
    };

    let mut spells: Vec<(usize, f64)> = pool
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.card.is_land() && card_fits(&entry.card, &colors))
        .map(|(index, entry)| (index, score_card(&entry.card, entry.rating.as_ref(), &colors)))
        .collect();
    spells.sort_by(|left, right| right.1.total_cmp(&left.1));
    spells.truncate(spell_target);
    // If the pool cannot fill the target in-color, fill from the next best
    // off-color cards rather than returning a short deck.
    if spells.len() < spell_target {
        let chosen: std::collections::HashSet<usize> = spells.iter().map(|(i, _)| *i).collect();
        let mut extras: Vec<(usize, f64)> = pool
            .iter()
            .enumerate()
            .filter(|(index, entry)| !entry.card.is_land() && !chosen.contains(index))
            .map(|(index, entry)| (index, score_card(&entry.card, entry.rating.as_ref(), &colors)))
            .collect();
        extras.sort_by(|left, right| right.1.total_cmp(&left.1));
        spells.extend(extras.into_iter().take(spell_target - spells.len()));
    }
    spells.sort_by(|left, right| right.1.total_cmp(&left.1));

    // Splash 1-2 strong single-pip off-color cards when a fixing land exists.
    let mut splash_colors: Vec<String> = Vec::new();
    if let Some(weakest_main) = spells.last().map(|(_, score)| *score) {
        let chosen: std::collections::HashSet<usize> = spells.iter().map(|(i, _)| *i).collect();
        let mut splash_candidates: Vec<(usize, f64, String)> = pool
            .iter()
            .enumerate()
            .filter(|(index, entry)| !entry.card.is_land() && !chosen.contains(index))
            .filter_map(|(index, entry)| {
                let color = single_pip_color(&entry.card)?;
                if colors.contains(&color) || !has_source_for_color(pool, &color) {
                    return None;
                }
                let score = rating_score(&entry.card, entry.rating.as_ref());
                (score >= weakest_main + 10.0).then_some((index, score, color))
            })
            .collect();
        splash_candidates.sort_by(|left, right| right.1.total_cmp(&left.1));
        for (index, score, color) in splash_candidates.into_iter().take(2) {
            if splash_colors.len() >= 2 || spells.is_empty() {
                break;
            }
            spells.pop();
            spells.push((index, score));
            if !splash_colors.contains(&color) {
                splash_colors.push(color);
            }
        }
        spells.sort_by(|left, right| right.1.total_cmp(&left.1));
    }
    let mut effective_colors = colors.clone();
    for color in &splash_colors {
        if !effective_colors.contains(color) {
            effective_colors.push(color.clone());
        }
    }

    let mut pips: BTreeMap<String, u32> = BTreeMap::new();
    let mut total_score = 0.0;
    for (index, score) in &spells {
        total_score += *score;
        for (color, count) in parse_pips(&pool[*index].card.mana_cost) {
            *pips.entry(color).or_default() += count;
        }
    }

    let mut nonbasic_lands: Vec<(usize, f64)> = pool
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.card.is_land()
                && !is_basic_land(&entry.card)
                && land_fits(&entry.card, &effective_colors)
        })
        .map(|(index, entry)| {
            (
                index,
                score_card(&entry.card, entry.rating.as_ref(), &effective_colors),
            )
        })
        .collect();
    nonbasic_lands.sort_by(|left, right| {
        let left_splash = land_produced_colors(&pool[left.0].card)
            .iter()
            .any(|color| splash_colors.contains(color));
        let right_splash = land_produced_colors(&pool[right.0].card)
            .iter()
            .any(|color| splash_colors.contains(color));
        right_splash
            .cmp(&left_splash)
            .then_with(|| right.1.total_cmp(&left.1))
    });
    nonbasic_lands.truncate(land_count as usize);
    let basics_count = land_count.saturating_sub(nonbasic_lands.len() as u32);
    let basics = allocate_basics(&pips, basics_count);

    let mut main_cards: Vec<(i64, String)> = spells
        .iter()
        .map(|(index, _)| (pool[*index].card.arena_id, pool[*index].card.name_en.clone()))
        .collect();
    main_cards.extend(nonbasic_lands.iter().map(|(index, _)| {
        (
            pool[*index].card.arena_id,
            pool[*index].card.name_en.clone(),
        )
    }));
    let chosen_spells: std::collections::HashSet<usize> = spells.iter().map(|(i, _)| *i).collect();
    let chosen_lands: std::collections::HashSet<usize> =
        nonbasic_lands.iter().map(|(i, _)| *i).collect();
    let sideboard_cards: Vec<(i64, String)> = pool
        .iter()
        .enumerate()
        .filter(|(index, entry)| {
            !entry.card.is_land() && !chosen_spells.contains(index)
                || entry.card.is_land() && !chosen_lands.contains(index)
        })
        .map(|(_, entry)| (entry.card.arena_id, entry.card.name_en.clone()))
        .collect();

    BuiltLimitedDeck {
        engine_source: "local".to_string(),
        model_id: Some("local-heuristic".to_string()),
        colors,
        splash_colors,
        land_count,
        spell_count: spells.len() as u32,
        main: aggregate(main_cards.into_iter()),
        sideboard: aggregate(sideboard_cards.into_iter()),
        basics,
        pips,
        total_score: (total_score * 100.0).round() / 100.0,
    }
}

#[cfg(test)]
#[path = "deck_builder_tests.rs"]
mod tests;
