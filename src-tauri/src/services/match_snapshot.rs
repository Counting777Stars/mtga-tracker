//! Snapshot assembly for `overlay:match_update`.
//!
//! Split out of `match_service.rs` to stay inside the `SIZE-002` budget: this module is a pure-ish
//! mapping (engine state + DB → payload), while the service owns the thread, watcher and persistence.

use std::collections::{BTreeMap, HashMap};

use crate::db::{repo, Database};
use crate::engine::MatchState;
use crate::models::{ManualOpenManaPayload, MatchLiveCardCount, MatchLiveSnapshot};

/// Builds one frame from the engine state.
///
/// `remaining` must already be folded through `effective_remaining` (alt printings); `previous` is
/// the last frame we sent and is only used to fill `just_changed` for the one-frame flash.
pub fn build_snapshot(
    db: &Database,
    state: &MatchState,
    remaining: &BTreeMap<i32, i32>,
    match_id: Option<String>,
    manual: ManualOpenManaPayload,
    previous: Option<&MatchLiveSnapshot>,
) -> MatchLiveSnapshot {
    let library = state.effective_library_count().max(0);
    let deck_ids: Vec<i64> = remaining.keys().map(|id| i64::from(*id)).collect();
    let rows = repo::get_cards_batch(db, &deck_ids).unwrap_or_default();

    let player_deck: Vec<MatchLiveCardCount> = remaining
        .iter()
        .map(|(arena_id, left)| MatchLiveCardCount {
            arena_id: i64::from(*arena_id),
            initial_count: state.my_initial_deck.get(arena_id).copied().unwrap_or(0),
            remaining_count: *left,
            draw_probability: crate::engine::hypergeom_at_least_one(library, *left, 1),
            just_changed: None,
        })
        .collect();
    let player_lands_remaining = remaining
        .iter()
        .filter(|(arena_id, _)| rows.get(&i64::from(**arena_id)).is_some_and(is_land))
        .map(|(_, left)| *left)
        .sum();

    // "Played" means currently on the battlefield/stack; graveyard/exile get their own sections.
    let opponent_played: Vec<MatchLiveCardCount> = state
        .opponent_played_cards
        .iter()
        .filter(|played| played.zone != "graveyard" && played.zone != "exile")
        .map(|played| simple_card(played.grp_id, played.count))
        .collect();

    let mut revealed: Vec<i32> = state
        .opponent_cards
        .iter()
        .filter(|card| card.zone == "revealed_hand")
        .map(|card| card.grp_id)
        .collect();
    revealed.sort_unstable();
    revealed.dedup();

    let mut snapshot = MatchLiveSnapshot {
        in_match: state.active,
        match_id,
        format_category: state.format_category.clone(),
        format_key: state.format_key.clone(),
        set_code: (!state.set_code.is_empty()).then(|| state.set_code.clone()),
        game_number: state.game_number,
        turn_number: state.turn_number,
        on_play: state.on_play,
        opponent_name: state.opponent_name.clone(),
        player_library_count: library,
        player_lands_remaining,
        player_deck,
        opponent_played,
        player_graveyard: own_zone_cards(state.my_zones.get("graveyard")),
        player_exile: own_zone_cards(state.my_zones.get("exile")),
        opponent_graveyard: opponent_zone_cards(state, "graveyard"),
        opponent_exile: opponent_zone_cards(state, "exile"),
        opponent_hand_count: state.opponent_hand_total,
        opponent_revealed_hand_grp_ids: revealed,
        opponent_open_mana_total: state.opponent_open_mana_total,
        opponent_open_mana_land_grp_ids: state.opponent_open_mana_grp_ids.clone(),
        manual_open_mana: manual,
        last_result: state.last_result.clone(),
    };
    apply_just_changed(&mut snapshot, previous);
    snapshot
}

/// One-frame visual hints: `drawn` when the remaining count dropped, `played` for a new opponent card.
fn apply_just_changed(snapshot: &mut MatchLiveSnapshot, previous: Option<&MatchLiveSnapshot>) {
    let Some(previous) = previous else {
        return;
    };
    let before: HashMap<i64, i32> = previous
        .player_deck
        .iter()
        .map(|card| (card.arena_id, card.remaining_count))
        .collect();
    for card in &mut snapshot.player_deck {
        if before
            .get(&card.arena_id)
            .is_some_and(|left| *left > card.remaining_count)
        {
            card.just_changed = Some("drawn".to_string());
        }
    }
    for card in &mut snapshot.opponent_played {
        let already_seen = previous
            .opponent_played
            .iter()
            .any(|known| known.arena_id == card.arena_id);
        if !already_seen {
            card.just_changed = Some("played".to_string());
        }
    }
}

fn simple_card(grp_id: i32, count: i32) -> MatchLiveCardCount {
    MatchLiveCardCount {
        arena_id: i64::from(grp_id),
        initial_count: count,
        remaining_count: 0,
        draw_probability: 0.0,
        just_changed: None,
    }
}

fn own_zone_cards(zone: Option<&BTreeMap<i32, i32>>) -> Vec<MatchLiveCardCount> {
    zone.map(|cards| {
        cards
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(arena_id, count)| simple_card(*arena_id, *count))
            .collect()
    })
    .unwrap_or_default()
}

fn opponent_zone_cards(state: &MatchState, zone: &str) -> Vec<MatchLiveCardCount> {
    let mut grouped: BTreeMap<i32, i32> = BTreeMap::new();
    for played in &state.opponent_played_cards {
        if played.zone == zone {
            *grouped.entry(played.grp_id).or_insert(0) += played.count;
        }
    }
    grouped
        .into_iter()
        .map(|(arena_id, count)| simple_card(arena_id, count))
        .collect()
}

fn is_land(row: &repo::StoredCardRow) -> bool {
    row.types.iter().any(|kind| kind.eq_ignore_ascii_case("land"))
}

#[cfg(test)]
mod tests {
    use super::apply_just_changed;
    use crate::models::{ManualOpenManaPayload, MatchLiveCardCount, MatchLiveSnapshot};

    fn frame(deck: Vec<(i64, i32)>, played: Vec<i64>) -> MatchLiveSnapshot {
        let card = |arena_id: i64, remaining: i32| MatchLiveCardCount {
            arena_id,
            initial_count: 4,
            remaining_count: remaining,
            draw_probability: 0.1,
            just_changed: None,
        };
        MatchLiveSnapshot {
            in_match: true,
            match_id: None,
            format_category: "limited".to_string(),
            format_key: "limited.sealed".to_string(),
            set_code: None,
            game_number: 1,
            turn_number: 1,
            on_play: Some(true),
            opponent_name: String::new(),
            player_library_count: 40,
            player_lands_remaining: 17,
            player_deck: deck.into_iter().map(|(id, left)| card(id, left)).collect(),
            opponent_played: played.into_iter().map(|id| card(id, 0)).collect(),
            player_graveyard: Vec::new(),
            player_exile: Vec::new(),
            opponent_graveyard: Vec::new(),
            opponent_exile: Vec::new(),
            opponent_hand_count: 0,
            opponent_revealed_hand_grp_ids: Vec::new(),
            opponent_open_mana_total: 0,
            opponent_open_mana_land_grp_ids: Vec::new(),
            manual_open_mana: ManualOpenManaPayload::default(),
            last_result: String::new(),
        }
    }

    #[test]
    fn just_changed_marks_new_draws_and_new_opponent_cards_only_once() {
        let previous = frame(vec![(1, 4), (2, 3)], vec![10]);
        let mut current = frame(vec![(1, 3), (2, 3)], vec![10, 11]);
        apply_just_changed(&mut current, Some(&previous));

        let card = current.player_deck.iter().find(|c| c.arena_id == 1);
        assert_eq!(card.and_then(|c| c.just_changed.clone()).as_deref(), Some("drawn"));
        let unchanged = current.player_deck.iter().find(|c| c.arena_id == 2);
        assert!(unchanged.and_then(|c| c.just_changed.clone()).is_none());
        let played = current.opponent_played.iter().filter(|c| c.just_changed.is_some()).count();
        assert_eq!(played, 1, "only the new opponent card flashes");
    }
}
