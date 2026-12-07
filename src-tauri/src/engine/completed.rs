//! Completed-match summary.
//!
//! Kept in its own module so `match_state.rs` stays inside the `SIZE-002` line budget; re-exported
//! from `engine::match_state` so every existing path keeps working.

/// Everything the persistence layer needs to record one finished match.
///
/// `match_id` is captured inside `build_completed_summary` **before** the engine clears
/// `current_match_id` (which happens right before the snapshot is emitted), otherwise the
/// service would always see `None` and skip the `matches` upsert.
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
}
