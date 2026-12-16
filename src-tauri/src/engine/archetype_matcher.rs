//! Phase 4B-2 archetype inference (pure logic, ADR-004 M7 contract).
//!
//! The matcher only consumes aggregate Meta data (`metaShare` + per-card
//! `inclusionRate`); it never touches DB/network. Observed cards are passed as
//! English names already filtered by the caller (basic lands excluded, revealed
//! cards only).

use std::collections::HashMap;

use crate::engine::meta_types::{MetaArchetype, MetaCardRate};
use crate::engine::threat_types::ArchetypeCandidate;

pub const MAX_CANDIDATES: usize = 3;
pub const PRIOR_FLOOR: f64 = 0.005;
pub const MISS_FLOOR: f64 = 0.03;
pub const INCLUSION_MIN: f64 = 0.05;
pub const INCLUSION_MAX: f64 = 0.98;
/// Top-1 confidence must reach this value before it is auto-selected.
pub const SELECT_THRESHOLD: f64 = 0.20;

/// Build a lowercased `name -> inclusionRate` map for one archetype.
/// If a card appears in several lists, the highest rate wins (signature cards
/// are usually the strongest signal).
fn rate_map(archetype: &MetaArchetype) -> HashMap<String, f64> {
    let mut rates: HashMap<String, f64> = HashMap::new();
    for card in archetype
        .signature_cards
        .iter()
        .chain(archetype.mainboard_cards.iter())
        .chain(archetype.sideboard_cards.iter())
    {
        insert_rate(&mut rates, card);
    }
    rates
}

fn insert_rate(rates: &mut HashMap<String, f64>, card: &MetaCardRate) {
    let key = card.name_en.trim().to_lowercase();
    if key.is_empty() {
        return;
    }
    let value = card.inclusion_rate;
    rates
        .entry(key)
        .and_modify(|current| {
            if value > *current {
                *current = value;
            }
        })
        .or_insert(value);
}

fn normalize_observed(observed: &[String]) -> Vec<String> {
    let mut names: Vec<String> = observed
        .iter()
        .map(|name| name.trim().to_lowercase())
        .filter(|name| !name.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Compute normalized Top-3 archetype candidates for the current revealed set.
pub fn match_archetypes(
    archetypes: &[MetaArchetype],
    observed_names: &[String],
) -> Vec<ArchetypeCandidate> {
    let observed = normalize_observed(observed_names);
    if archetypes.is_empty() || observed.is_empty() {
        return Vec::new();
    }

    let mut scores: Vec<(usize, f64)> = archetypes
        .iter()
        .enumerate()
        .map(|(index, archetype)| {
            let rates = rate_map(archetype);
            let mut score = archetype.meta_share.max(PRIOR_FLOOR);
            for name in &observed {
                let likelihood = rates
                    .get(name)
                    .copied()
                    .map(|rate| rate.clamp(INCLUSION_MIN, INCLUSION_MAX))
                    .unwrap_or(MISS_FLOOR);
                score *= likelihood;
            }
            (index, score)
        })
        .collect();

    let total: f64 = scores.iter().map(|(_, score)| *score).sum();
    if !total.is_finite() || total <= 0.0 {
        return Vec::new();
    }

    let mut candidates: Vec<ArchetypeCandidate> = scores
        .drain(..)
        .map(|(index, score)| {
            let archetype = &archetypes[index];
            ArchetypeCandidate {
                id: archetype.id.clone(),
                name: archetype.name.clone(),
                meta_share: archetype.meta_share,
                confidence: score / total,
            }
        })
        .collect();
    candidates.sort_by(|left, right| {
        right
            .confidence
            .total_cmp(&left.confidence)
            .then_with(|| left.id.cmp(&right.id))
    });
    candidates.truncate(MAX_CANDIDATES);
    candidates
}

/// Auto-select Top-1 only when it clears the frozen confidence threshold.
pub fn selected_archetype_id(candidates: &[ArchetypeCandidate]) -> Option<String> {
    candidates
        .first()
        .filter(|candidate| candidate.confidence >= SELECT_THRESHOLD)
        .map(|candidate| candidate.id.clone())
}

#[cfg(test)]
mod tests {
    use super::{
        match_archetypes, selected_archetype_id, MAX_CANDIDATES, SELECT_THRESHOLD,
    };
    use crate::engine::meta_types::{MetaArchetype, MetaCardRate};

    fn rate(name: &str, inclusion: f64) -> MetaCardRate {
        MetaCardRate {
            name_en: name.to_string(),
            inclusion_rate: inclusion,
            avg_copies: None,
        }
    }

    fn archetype(id: &str, share: f64, cards: &[(&str, f64)]) -> MetaArchetype {
        MetaArchetype {
            id: id.to_string(),
            name: id.to_string(),
            meta_share: share,
            signature_cards: cards.iter().map(|(n, r)| rate(n, *r)).collect(),
            mainboard_cards: Vec::new(),
            sideboard_cards: Vec::new(),
        }
    }

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn empty_inputs_produce_no_candidates() {
        assert!(match_archetypes(&[], &names(&["A"])).is_empty());
        assert!(match_archetypes(&[archetype("a", 0.5, &[])], &[]).is_empty());
    }

    #[test]
    fn signature_hits_raise_confidence_and_misses_fall_back() {
        let archetypes = vec![
            archetype("aggro", 0.4, &[("Elite Vanguard", 0.9)]),
            archetype("control", 0.4, &[("Counterspell", 0.9)]),
        ];
        let candidates = match_archetypes(&archetypes, &names(&["Elite Vanguard"]));
        assert_eq!(candidates[0].id, "aggro");
        assert!(candidates[0].confidence > candidates[1].confidence);
        assert!(candidates[0].confidence > 0.5);
    }

    #[test]
    fn candidate_list_is_truncated_and_deterministic() {
        let archetypes = (0..6)
            .map(|index| archetype(&format!("a{index}"), 0.1, &[]))
            .collect::<Vec<_>>();
        let candidates = match_archetypes(&archetypes, &names(&["Unknown Card"]));
        assert_eq!(candidates.len(), MAX_CANDIDATES);
        assert!(candidates[0].confidence >= candidates[1].confidence);
        assert!(candidates[1].confidence >= candidates[2].confidence);
    }

    #[test]
    fn auto_selection_respects_the_frozen_threshold() {
        let one = match_archetypes(&[archetype("only", 0.4, &[])], &names(&["Unknown"]));
        assert_eq!(selected_archetype_id(&one).as_deref(), Some("only"));

        let many = (0..6)
            .map(|index| archetype(&format!("a{index}"), 0.1, &[]))
            .collect::<Vec<_>>();
        let candidates = match_archetypes(&many, &names(&["Unknown"]));
        assert!(candidates[0].confidence < SELECT_THRESHOLD);
        assert!(selected_archetype_id(&candidates).is_none());
    }

    #[test]
    fn duplicate_observed_names_are_deduplicated() {
        let archetypes = vec![archetype("aggro", 0.4, &[("Elite Vanguard", 0.9)])];
        let candidates = match_archetypes(
            &archetypes,
            &names(&["Elite Vanguard", "elite vanguard", "ELITE VANGUARD"]),
        );
        assert_eq!(candidates.len(), 1);
        assert!((candidates[0].confidence - 1.0).abs() < 1e-9);
    }
}
