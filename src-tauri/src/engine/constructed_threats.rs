//! Phase 4B-2 constructed / Historic Brawl threat evaluation (pure logic).
//!
//! Inputs are built by `services/threat_service.rs` from the cached Meta snapshot
//! plus local `cards` rows; this module never performs I/O. Output items follow the
//! frozen ADR-004 semantics:
//! - battlefield/stack/revealed-hand cards: `kind=threat`, `timing=now`;
//! - unseen open-mana interactions: `kind=trick`, `timing=open_mana`;
//! - unseen core threats: `kind=threat`, `timing=next_turn`, inclusion >= 0.40;
//! - BO3 G2/G3 sideboard cards: `is_sideboard=Some(true)`, inclusion >= 0.25;
//! - at most 10 items.

use std::collections::{BTreeMap, HashMap};

use crate::engine::archetype_matcher::{match_archetypes, selected_archetype_id};
use crate::engine::mana_cost::{from_cmc, is_castable, parse_mana_cost};
use crate::engine::match_state::MatchState;
use crate::engine::meta_types::{MetaArchetype, MetaStaple};
use crate::engine::threat_eval::{tier_for_score, trick_reasons, CardProfile, OpenMana};
use crate::engine::threat_types::{
    ArchetypeCandidate, ThreatPredictionItem, ThreatPredictionReason,
};

pub const MAX_ITEMS: usize = 10;
pub const MAINBOARD_THREAT_INCLUSION: f64 = 0.40;
pub const SIDEBOARD_THREAT_INCLUSION: f64 = 0.25;

/// One Meta card name resolved against the local `cards` table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedMetaCard {
    pub arena_id: i64,
    pub profile: CardProfile,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ConstructedInput<'a> {
    pub format_key: &'a str,
    pub quality: &'a str,
    pub game_number: i32,
    pub archetypes: &'a [MetaArchetype],
    pub staples: &'a [MetaStaple],
    /// Lowercased English card name -> local card row.
    pub resolved_cards: &'a HashMap<String, ResolvedMetaCard>,
    /// Current opponent public cards loaded from the local DB (grpId keyed).
    pub observed_cards: &'a HashMap<i64, CardProfile>,
    pub commander_colors: Option<&'a [String]>,
    pub selected_archetype_id: Option<&'a str>,
    pub open_mana: &'a OpenMana,
    pub now_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConstructedEvaluation {
    pub items: Vec<ThreatPredictionItem>,
    pub candidates: Vec<ArchetypeCandidate>,
    pub selected_archetype_id: Option<String>,
    pub ratings_source: String,
}

pub fn evaluate_constructed(
    state: &MatchState,
    input: &ConstructedInput<'_>,
) -> ConstructedEvaluation {
    if !state.active {
        return ConstructedEvaluation::default();
    }
    let is_brawl = input.format_key == "historic_brawl";
    let (observed_names, observed_counts) =
        observed_names_and_counts(state, input.observed_cards);
    let candidates = if is_brawl {
        Vec::new()
    } else {
        match_archetypes(input.archetypes, &observed_names)
    };
    let selected = if is_brawl {
        None
    } else {
        select_archetype(input.archetypes, input.selected_archetype_id, &candidates)
    };
    let selected_archetype = selected
        .as_deref()
        .and_then(|id| input.archetypes.iter().find(|archetype| archetype.id == id));
    let inclusion = selected_archetype
        .map(rate_map)
        .unwrap_or_default();
    let max_copies = if is_brawl { 1 } else { 4 };
    let is_exhausted = |name: &str| -> bool {
        observed_counts.get(name).copied().unwrap_or(0) >= max_copies
    };

    let mut items: Vec<ThreatPredictionItem> = Vec::new();
    let mut seen: BTreeMap<i64, usize> = BTreeMap::new();

    // Existing public battlefield/stack/revealed-hand cards.
    for card in &state.opponent_cards {
        let Some(profile) = input.observed_cards.get(&i64::from(card.grp_id)) else {
            continue;
        };
        if card.is_token || profile.is_land() {
            continue;
        }
        if !matches!(card.zone.as_str(), "battlefield" | "stack" | "revealed_hand") {
            continue;
        }
        let rate = inclusion.get(&profile.name_en.trim().to_lowercase()).copied();
        let mut reasons = Vec::new();
        if let Some(rate) = rate {
            reasons.push(inclusion_reason(rate));
        }
        let item = make_item(
            state,
            profile,
            "threat",
            "now",
            Some(card.zone.clone()),
            Some(card.instance_id),
            inclusion_or_default(rate),
            item_score(rate, 55.0),
            Some(card.is_tapped),
            None,
            reasons,
            if is_brawl { "brawl_staples" } else { "constructed_meta" },
        );
        push_best(&mut items, &mut seen, item);
    }

    // Open-mana interactions.
    let mut pool: Vec<(String, ResolvedMetaCard, f64, bool, &'static str)> = Vec::new();
    if is_brawl {
        for staple in input.staples {
            let key = staple.name_en.trim().to_lowercase();
            let Some(card) = input.resolved_cards.get(&key) else {
                continue;
            };
            if !brawl_color_ok(&card.colors, input.commander_colors) {
                continue;
            }
            pool.push((key, card.clone(), staple.inclusion_rate, false, "brawl_staples"));
        }
    } else if let Some(archetype) = selected_archetype {
        for (card, sideboard) in archetype_pool(archetype, input.game_number) {
            let key = card.name_en.trim().to_lowercase();
            let Some(resolved) = input.resolved_cards.get(&key) else {
                continue;
            };
            pool.push((key, resolved.clone(), card.inclusion_rate, sideboard, "constructed_meta"));
        }
    }
    for (key, resolved, rate, sideboard, source_kind) in pool {
        if is_exhausted(&key) || resolved.profile.is_land() {
            continue;
        }
        let profile = &resolved.profile;
        if !(profile.is_instant()
            || (profile.is_creature()
                && profile.en_text.to_ascii_lowercase().contains("flash")))
        {
            continue;
        }
        let cost = if profile.mana_cost.trim().is_empty() {
            from_cmc(profile.cmc)
        } else {
            parse_mana_cost(&profile.mana_cost)
        };
        if !is_castable(&cost, input.open_mana.total, &input.open_mana.colors) {
            continue;
        }
        let mut reasons = vec![inclusion_reason(rate)];
        reasons.extend(trick_reasons(profile, None));
        let item = make_item(
            state,
            profile,
            "trick",
            "open_mana",
            None,
            None,
            rate,
            item_score(Some(rate), 55.0),
            None,
            sideboard.then_some(true),
            reasons,
            source_kind,
        );
        push_best(&mut items, &mut seen, item);
    }

    // Unseen core threats from the selected archetype (constructed only).
    if let Some(archetype) = selected_archetype {
        let mut threats: Vec<(String, f64, bool)> = Vec::new();
        for card in &archetype.mainboard_cards {
            if card.inclusion_rate >= MAINBOARD_THREAT_INCLUSION {
                threats.push((card.name_en.trim().to_lowercase(), card.inclusion_rate, false));
            }
        }
        if input.game_number >= 2 {
            for card in &archetype.sideboard_cards {
                if card.inclusion_rate >= SIDEBOARD_THREAT_INCLUSION {
                    threats.push((card.name_en.trim().to_lowercase(), card.inclusion_rate, true));
                }
            }
        }
        for (name, rate, is_sideboard) in threats {
            if is_exhausted(&name) {
                continue;
            }
            let Some(resolved) = input.resolved_cards.get(&name) else {
                continue;
            };
            if resolved.profile.is_land() {
                continue;
            }
            let item = make_item(
                state,
                &resolved.profile,
                "threat",
                "next_turn",
                None,
                None,
                rate,
                item_score(Some(rate), 40.0),
                None,
                is_sideboard.then_some(true),
                vec![inclusion_reason(rate)],
                "constructed_meta",
            );
            push_best(&mut items, &mut seen, item);
        }
    }

    items.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.arena_id.cmp(&right.arena_id))
    });
    items.truncate(MAX_ITEMS);

    ConstructedEvaluation {
        items,
        candidates,
        selected_archetype_id: selected,
        ratings_source: ratings_source(input.quality),
    }
}

fn observed_names_and_counts(
    state: &MatchState,
    observed: &HashMap<i64, CardProfile>,
) -> (Vec<String>, HashMap<String, i32>) {
    let mut counts: HashMap<String, i32> = HashMap::new();
    let mut note = |grp_id: i32, at_least: i32| {
        let grp = i64::from(grp_id);
        let Some(profile) = observed.get(&grp) else {
            return;
        };
        if is_basic_land(&profile.name_en) {
            return;
        }
        let key = profile.name_en.trim().to_lowercase();
        counts
            .entry(key)
            .and_modify(|current| *current = (*current).max(at_least))
            .or_insert(at_least);
    };
    for card in &state.opponent_cards {
        note(card.grp_id, 1);
    }
    for card in &state.opponent_played_cards {
        note(card.grp_id, card.count.max(1));
    }
    let mut names: Vec<String> = counts.keys().cloned().collect();
    names.sort();
    (names, counts)
}

fn select_archetype(
    archetypes: &[MetaArchetype],
    manual: Option<&str>,
    candidates: &[ArchetypeCandidate],
) -> Option<String> {
    if let Some(id) = manual {
        if archetypes.iter().any(|archetype| archetype.id == id) {
            return Some(id.to_string());
        }
    }
    selected_archetype_id(candidates)
}

fn rate_map(archetype: &MetaArchetype) -> HashMap<String, f64> {
    let mut map = HashMap::new();
    for card in archetype
        .signature_cards
        .iter()
        .chain(archetype.mainboard_cards.iter())
        .chain(archetype.sideboard_cards.iter())
    {
        let key = card.name_en.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        map.entry(key)
            .and_modify(|current| {
                if card.inclusion_rate > *current {
                    *current = card.inclusion_rate;
                }
            })
            .or_insert(card.inclusion_rate);
    }
    map
}

fn archetype_pool(
    archetype: &MetaArchetype,
    game_number: i32,
) -> Vec<(crate::engine::meta_types::MetaCardRate, bool)> {
    let mut pool: Vec<_> = archetype
        .mainboard_cards
        .iter()
        .cloned()
        .map(|card| (card, false))
        .collect();
    if game_number >= 2 {
        pool.extend(
            archetype
                .sideboard_cards
                .iter()
                .filter(|card| card.inclusion_rate >= SIDEBOARD_THREAT_INCLUSION)
                .cloned()
                .map(|card| (card, true)),
        );
    }
    pool
}

fn brawl_color_ok(card_colors: &[String], commander_colors: Option<&[String]>) -> bool {
    let Some(commander_colors) = commander_colors else {
        return false;
    };
    // A colorless commander legally plays colorless cards only.
    card_colors.iter().all(|color| {
        commander_colors
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(color))
    })
}

fn is_basic_land(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    let basic = [
        "plains",
        "island",
        "swamp",
        "mountain",
        "forest",
        "wastes",
    ];
    basic.contains(&lower.as_str()) || lower.starts_with("snow-covered ")
}

fn inclusion_or_default(rate: Option<f64>) -> f64 {
    rate.unwrap_or(0.0)
}

fn item_score(rate: Option<f64>, base: f64) -> i32 {
    (base + rate.unwrap_or(0.0) * 40.0).round().clamp(0.0, 99.0) as i32
}

fn inclusion_reason(rate: f64) -> ThreatPredictionReason {
    ThreatPredictionReason {
        key: "overlay.threatReasons.metaInclusion".to_string(),
        value: Some((rate * 1000.0).round() / 10.0),
    }
}

fn ratings_source(quality: &str) -> String {
    if quality == "proxy" {
        "meta_snapshot_proxy".to_string()
    } else {
        "meta_snapshot".to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn make_item(
    state: &MatchState,
    profile: &CardProfile,
    kind: &str,
    timing: &str,
    zone: Option<String>,
    instance_id: Option<i32>,
    inclusion_rate: f64,
    score: i32,
    is_tapped: Option<bool>,
    is_sideboard: Option<bool>,
    reasons: Vec<ThreatPredictionReason>,
    source_kind: &str,
) -> ThreatPredictionItem {
    let counts: HashMap<i32, i32> = state
        .opponent_played_cards
        .iter()
        .map(|played| (played.grp_id, played.count))
        .collect();
    ThreatPredictionItem {
        kind: kind.to_string(),
        arena_id: profile.arena_id,
        score,
        tier: tier_for_score(score).to_string(),
        timing: timing.to_string(),
        source_kind: source_kind.to_string(),
        zone,
        instance_id,
        is_tapped,
        count: instance_id.and_then(|_| {
            counts
                .get(&i32::try_from(profile.arena_id).unwrap_or_default())
                .copied()
        }),
        power: profile.power,
        toughness: profile.toughness,
        is_sideboard,
        inclusion_rate: (inclusion_rate > 0.0).then_some(inclusion_rate),
        reasons,
    }
}

fn push_best(items: &mut Vec<ThreatPredictionItem>, seen: &mut BTreeMap<i64, usize>, item: ThreatPredictionItem) {
    if let Some(index) = seen.get(&item.arena_id).copied() {
        if items[index].score >= item.score {
            return;
        }
        items[index] = item;
    } else {
        seen.insert(item.arena_id, items.len());
        items.push(item);
    }
}

#[cfg(test)]
#[path = "constructed_threats_tests.rs"]
mod tests;
