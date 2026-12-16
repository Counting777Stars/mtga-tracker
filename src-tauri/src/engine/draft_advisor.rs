//! Phase 5A-1: pure local draft pick scoring (zero I/O).
//!
//! Inputs are already resolved local cards/ratings; the service layer owns the DB.
//! The output is deterministic: sorted by score, then name/arena id, rank 1..N.

use std::collections::HashMap;

use crate::engine::draft_types::{DraftRankedCandidate, DraftReason};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftCardProfile {
    pub arena_id: i64,
    pub name_en: String,
    pub mana_cost: String,
    pub cmc: f64,
    pub colors: Vec<String>,
    pub types: Vec<String>,
    pub rarity: String,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub en_text: String,
}

impl DraftCardProfile {
    pub fn is_land(&self) -> bool {
        self.types.iter().any(|kind| kind.eq_ignore_ascii_case("land"))
    }

    pub fn is_creature(&self) -> bool {
        self.types
            .iter()
            .any(|kind| kind.eq_ignore_ascii_case("creature"))
    }

    pub fn has_text(&self, needle: &str) -> bool {
        self.en_text.to_ascii_lowercase().contains(needle)
    }

    fn lower_colors(&self) -> Vec<String> {
        self.colors
            .iter()
            .map(|color| color.trim().to_ascii_lowercase())
            .filter(|color| !color.is_empty())
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftRating {
    pub gih_wr: Option<f64>,
    pub iwd: Option<f64>,
    pub grade: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DraftRatingBook {
    pub by_arena: HashMap<i64, super::strength::Strength>,
    pub by_name: HashMap<String, super::strength::Strength>,
}

impl DraftRatingBook {
    pub fn is_empty(&self) -> bool {
        self.by_arena.is_empty() && self.by_name.is_empty()
    }

    fn get(&self, card: &DraftCardProfile) -> Option<&super::strength::Strength> {
        self.by_arena.get(&card.arena_id).or_else(|| {
            self.by_name
                .get(&card.name_en.split(" // ").next().unwrap_or_default().trim().to_lowercase())
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftAdvisorOutput {
    pub candidates: Vec<DraftRankedCandidate>,
    pub ratings_source: String,
}

fn push_reason(reasons: &mut Vec<DraftReason>, key: &str, value: Option<f64>) {
    reasons.push(DraftReason {
        key: format!("overlay.draftReasons.{key}"),
        value,
    });
}

fn score_rating(card: &DraftCardProfile, book: &DraftRatingBook) -> (f64, Vec<DraftReason>, bool) {
    let Some(rating) = book.get(card) else {
        return (
            0.0,
            vec![DraftReason {
                key: "overlay.draftReasons.local".into(),
                value: None,
            }],
            false,
        );
    };
    let mut reasons = Vec::new();
    push_reason(
        &mut reasons,
        if rating.cross { "cross" } else { "fusion" },
        Some(rating.score as f64),
    );
    for metric in &rating.metrics {
        push_reason(&mut reasons, metric, None);
    }
    (rating.score as f64 - 50.0, reasons, true)
}

fn fallback_score(card: &DraftCardProfile, reasons: &mut Vec<DraftReason>) -> f64 {
    let mut score = 0.0;
    match card.rarity.trim().to_ascii_lowercase().as_str() {
        "mythic" => score += 8.0,
        "rare" => score += 5.0,
        "uncommon" => score += 1.0,
        _ => {}
    }
    if card.has_text("destroy target")
        || card.has_text("exile target")
        || card.has_text("deals") && card.has_text("damage to target")
    {
        score += 4.0;
        push_reason(reasons, "removal", None);
    }
    if card.has_text("flying") {
        score += 3.0;
        push_reason(reasons, "evasion", None);
    }
    if let (Some(power), Some(toughness)) = (card.power, card.toughness) {
        if power.max(0) + toughness.max(0) >= 8 {
            score += 2.0;
        }
    }
    score
}

fn picked_colors(picked: &[DraftCardProfile]) -> Vec<String> {
    let mut counts: HashMap<String, u32> = HashMap::new();
    for card in picked.iter().filter(|card| !card.is_land()) {
        for color in card.lower_colors() {
            *counts.entry(color).or_default() += 1;
        }
    }
    let mut ordered: Vec<(String, u32)> = counts.into_iter().collect();
    ordered.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    ordered.into_iter().take(2).map(|(color, _)| color).collect()
}

fn score_color(
    card: &DraftCardProfile,
    picked: &[DraftCardProfile],
    pack_number: u32,
    pick_number: u32,
    reasons: &mut Vec<DraftReason>,
) -> f64 {
    if card.is_land() {
        return 0.0;
    }
    let colors = card.lower_colors();
    if colors.is_empty() {
        return 0.0;
    }
    let top = picked_colors(picked);
    let overlapping = colors.iter().filter(|color| top.contains(color)).count();
    if pack_number == 1 && pick_number <= 3 {
        if overlapping > 0 {
            push_reason(reasons, "colorOpen", None);
            return 2.0;
        }
        return 0.0;
    }
    if top.is_empty() {
        return 0.0;
    }
    if overlapping == 0 {
        push_reason(reasons, "offColor", None);
        -8.0
    } else {
        push_reason(reasons, "colorFit", None);
        6.0 * overlapping as f64
    }
}

fn score_curve(
    card: &DraftCardProfile,
    picked: &[DraftCardProfile],
    reasons: &mut Vec<DraftReason>,
) -> f64 {
    if card.is_land() {
        return 0.0;
    }
    let two_drops = picked
        .iter()
        .filter(|picked| !picked.is_land() && (picked.cmc - 2.0).abs() < 0.01)
        .count();
    let creatures = picked.iter().filter(|picked| picked.is_creature()).count();
    let mut score = 0.0;
    if (card.cmc - 2.0).abs() < 0.01 && two_drops < 4 {
        score += 3.0;
        push_reason(reasons, "curveTwo", None);
    }
    if card.is_creature() && creatures < 10 {
        score += 2.0;
        push_reason(reasons, "creatureCount", None);
    }
    score
}

/// Rank a pack for the current live draft state.
pub fn rank_pack(
    pack: &[DraftCardProfile],
    picked: &[DraftCardProfile],
    ratings: &DraftRatingBook,
    pack_number: u32,
    pick_number: u32,
) -> DraftAdvisorOutput {
    let mut scored: Vec<(DraftCardProfile, f64, Vec<DraftReason>)> = Vec::new();
    let mut rated = 0;
    for card in pack {
        let (rating_score, mut reasons, has_metric) = score_rating(card, ratings);
        rated += usize::from(has_metric);
        let mut score = if card.is_land() {
            // Rated dual/function lands keep their 17Lands score; unrated basics
            // stay at the bottom without being dropped from the pack list.
            if has_metric {
                50.0 + rating_score
            } else {
                20.0
            }
        } else {
            let mut base = 50.0 + rating_score;
            if !has_metric {
                base += fallback_score(card, &mut reasons);
            }
            base += score_color(card, picked, pack_number, pick_number, &mut reasons);
            base += score_curve(card, picked, &mut reasons);
            base
        };
        if card.is_land() && !has_metric {
            push_reason(&mut reasons, "basicLand", None);
        }
        score = score.clamp(0.0, 100.0);
        scored.push((card.clone(), score, reasons));
    }
    scored.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.name_en.cmp(&right.0.name_en))
            .then_with(|| left.0.arena_id.cmp(&right.0.arena_id))
    });
    let candidates = scored
        .into_iter()
        .enumerate()
        .map(|(index, (card, score, reasons))| DraftRankedCandidate {
            arena_id: card.arena_id,
            rank: index as u32 + 1,
            score: (score * 100.0).round() / 100.0,
            reasons,
        })
        .collect();
    DraftAdvisorOutput {
        candidates,
        ratings_source: super::strength::source(rated, pack.len()).into(),
    }
}

#[cfg(test)]
#[path = "draft_advisor_tests.rs"]
mod tests;
