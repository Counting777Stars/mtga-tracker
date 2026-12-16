//! Completed-match summary.
//!
//! Kept in its own module so `match_state.rs` stays inside the `SIZE-002` line budget; re-exported
//! from `engine::match_state` so every existing path keeps working.

use std::collections::BTreeMap;

use super::match_state::{MatchState, OpponentPlayed};

/// Everything the persistence layer needs to record one finished match.
///
/// `match_id` is captured inside `build_completed_summary` **before** the engine clears
/// `current_match_id` (which happens right before the snapshot is emitted), otherwise the
/// service would always see `None` and skip the `matches` upsert.
///
/// The `initial_deck` / `remaining_deck` / `opponent_played_cards` … block is a snapshot taken at
/// the same moment: `begin_new_game()` wipes those fields right before the completion is handed to
/// the service, so reading live engine state afterwards would record an empty match (Phase 3b F1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompletedMatch {
    pub match_id: Option<String>,
    pub event_name: String,
    pub format_category: String,
    pub format_key: String,
    pub set_code: String,
    pub opponent_name: String,
    pub on_play: Option<bool>,
    pub result: String,
    pub turns: i32,
    pub game_number: i32,
    pub initial_deck: BTreeMap<i32, i32>,
    pub sideboard: BTreeMap<i32, i32>,
    pub commander_grp_ids: Vec<i32>,
    pub remaining_deck: BTreeMap<i32, i32>,
    /// Cards moved out of the library at completion time; lets the service fold alt printings
    /// through `alt_to_base` / same-name fallback exactly like the live snapshot does.
    pub outside_library: BTreeMap<i32, i32>,
    pub opponent_played_cards: Vec<OpponentPlayed>,
}

/// Carried summary between `GameStage_GameOver + MatchState_GameComplete` (which calls
/// `begin_new_game(false)` immediately) and the subsequent `MatchState_MatchComplete` /
/// `MatchGameRoomStateType_MatchCompleted` frame, and across BO3 games in the same match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastGameCarry {
    pub game_meta: Option<(i32, Option<bool>, i32)>,
    pub outside_library: BTreeMap<i32, i32>,
    pub remaining_deck: BTreeMap<i32, i32>,
    pub opponent_played_cards: Vec<OpponentPlayed>,
}

/// Merge two ADR-003 opponent played-card lists by taking the maximum confirmed count per `grp_id`.
pub fn merge_opponent_played(
    base: &[OpponentPlayed],
    incoming: &[OpponentPlayed],
) -> Vec<OpponentPlayed> {
    let mut by_grp: BTreeMap<i32, OpponentPlayed> = BTreeMap::new();
    for entry in base.iter().chain(incoming.iter()) {
        if entry.grp_id <= 0 || entry.count <= 0 {
            continue;
        }
        by_grp
            .entry(entry.grp_id)
            .and_modify(|existing| {
                existing.count = existing.count.max(entry.count);
                if !entry.zone.is_empty() {
                    existing.zone = entry.zone.clone();
                }
            })
            .or_insert_with(|| entry.clone());
    }
    by_grp.into_values().collect()
}

impl LastGameCarry {
    pub fn capture_game(
        &mut self,
        game_number: i32,
        on_play: Option<bool>,
        turns: i32,
        outside_library: BTreeMap<i32, i32>,
        remaining_deck: BTreeMap<i32, i32>,
        opponent_played: &[OpponentPlayed],
    ) {
        self.game_meta = Some((game_number, on_play, turns));
        self.outside_library = outside_library;
        self.remaining_deck = remaining_deck;
        self.opponent_played_cards =
            merge_opponent_played(&self.opponent_played_cards, opponent_played);
    }

    pub fn clear_single_game(&mut self) {
        self.game_meta = None;
        self.outside_library.clear();
        self.remaining_deck.clear();
    }

    pub fn merged_opponent_played(&self, live: &[OpponentPlayed]) -> Vec<OpponentPlayed> {
        merge_opponent_played(&self.opponent_played_cards, live)
    }
}

impl CompletedMatch {
    pub fn from_state(
        state: &MatchState,
        match_id: Option<String>,
        result: &str,
        carry: Option<&LastGameCarry>,
    ) -> Self {
        let (remaining_deck, outside_library) = match carry {
            Some(c) if state.my_outside_library.is_empty() && !c.outside_library.is_empty() => {
                (c.remaining_deck.clone(), c.outside_library.clone())
            }
            _ => (state.remaining_deck(), state.my_outside_library.clone()),
        };
        let opponent_played_cards = match carry {
            Some(c) => c.merged_opponent_played(&state.opponent_played_cards),
            None => state.opponent_played_cards.clone(),
        };
        Self {
            match_id,
            event_name: state.event_name.clone(),
            format_category: state.format_category.clone(),
            format_key: state.format_key.clone(),
            set_code: state.set_code.clone(),
            opponent_name: state.opponent_name.clone(),
            on_play: state.on_play,
            result: result.to_string(),
            turns: state.turn_number,
            game_number: state.game_number,
            initial_deck: state.my_initial_deck.clone(),
            sideboard: state.my_sideboard.clone(),
            commander_grp_ids: state.my_commander_grp_ids.clone(),
            remaining_deck,
            outside_library,
            opponent_played_cards,
        }
    }
}
