//! Phase 5A-1: lightweight live draft snapshot IPC types.
//!
//! The snapshot stays small: frontend hydrates card metadata via the existing
//! `lookup_cards_batch` command; this contract only carries arena ids, rank/score,
//! structured reason keys and picked-pool counts.

use serde::{Deserialize, Serialize};

pub const DRAFT_SNAPSHOT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReason {
    /// i18n key (`overlay.draftReasons.*`).
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftRankedCandidate {
    pub arena_id: i64,
    pub rank: u32,
    /// Normalized 0..100.
    pub score: f64,
    pub reasons: Vec<DraftReason>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftPoolEntry {
    pub arena_id: i64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftLiveSnapshot {
    pub schema_version: u32,
    pub generated_at_ms: i64,
    /// True until the final `Completed` event is broadcast.
    pub active: bool,
    /// True only for the final completed frame.
    pub completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    /// 1-based for UI consistency.
    pub pack_number: u32,
    pub pick_number: u32,
    pub ratings_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    pub pack_candidates: Vec<DraftRankedCandidate>,
    pub picked_pool: Vec<DraftPoolEntry>,
    pub picked_count: u32,
}

impl DraftLiveSnapshot {
    pub fn inactive(generated_at_ms: i64) -> Self {
        Self {
            schema_version: DRAFT_SNAPSHOT_SCHEMA_VERSION,
            generated_at_ms,
            active: false,
            completed: false,
            draft_id: None,
            event_name: String::new(),
            set_code: String::new(),
            draft_type: String::new(),
            pack_number: 0,
            pick_number: 0,
            ratings_source: "local_heuristic".to_string(),
            model_id: Some("local-heuristic".to_string()),
            pack_candidates: Vec::new(),
            picked_pool: Vec::new(),
            picked_count: 0,
        }
    }
}
