//! Completed-match summary.
//!
//! Kept in its own module so `match_state.rs` stays inside the `SIZE-002` line budget; re-exported
//! from `engine::match_state` so every existing path keeps working.

use std::collections::BTreeMap;

use super::match_state::OpponentPlayed;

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
