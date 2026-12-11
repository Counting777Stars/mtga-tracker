//! Phase 4A threat-prediction IPC types (ADR-004).
//!
//! Deliberately kept as a small, serializable envelope: heavy 4B data (archetype
//! card lists / staples) must go through dedicated commands, never through the
//! high-frequency `overlay:match_update` frame.
//!
//! Lives under `engine/` (not `models.rs`) so the `SIZE-002` budget of `models.rs`
//! stays healthy; the structs remain pure (serde only, no Tauri imports).

use serde::{Deserialize, Serialize};

/// Bumped only on breaking field/semantic changes (4B may add optional fields).
pub const THREAT_SCHEMA_VERSION: u32 = 1;

/// One explainable reason. `key` is an i18n key; `value` is a numeric parameter
/// (e.g. GIH WR percentage) when the sentence needs one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThreatPredictionReason {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

/// A single predicted threat or open-mana interaction.
///
/// `kind` = `"threat"` | `"trick"`; `timing` = `"now"` | `"open_mana"` | `"next_turn"`;
/// `source_kind` = `"limited_set"` | `"constructed_meta"` | `"brawl_staples"` (only the
/// first is produced in 4A; the rest are frozen for 4B).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThreatPredictionItem {
    pub kind: String,
    pub arena_id: i64,
    /// 0–99, same scale as `ThreatItem.threatScore`.
    pub score: i32,
    /// `S` / `A` / `B` / `C`.
    pub tier: String,
    pub timing: String,
    pub source_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_tapped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toughness: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_sideboard: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inclusion_rate: Option<f64>,
    pub reasons: Vec<ThreatPredictionReason>,
}

/// 4B placeholder: archetype candidate (id/name/prior only, no card lists).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArchetypeCandidate {
    pub id: String,
    pub name: String,
    pub meta_share: f64,
    pub confidence: f64,
}

/// Lightweight prediction envelope embedded in `MatchLiveSnapshot`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThreatPredictionSnapshot {
    pub schema_version: u32,
    pub generated_at_ms: i64,
    /// `"17lands"` when cached ratings were used, `"local_heuristic"` otherwise.
    pub ratings_source: String,
    /// 4B: `standard` / `pioneer` / `historic` / `historic_brawl` / `timeless`
    /// (`standard_brawl` was removed by the 4B-1 final RFC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta_format_key: Option<String>,
    /// 4B: reserved (4A always `None`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opponent_commander_grp_id: Option<i64>,
    pub items: Vec<ThreatPredictionItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archetype_candidates: Vec<ArchetypeCandidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_archetype_id: Option<String>,
    /// 4B-3：`Some(true)` = manual lock applied, `Some(false)` = auto Top-1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_archetype_locked: Option<bool>,
    /// Bomb alert requested by the backend; the frontend shows it until `bomb_alert_until_ms`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bomb_alert: Option<ThreatPredictionItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bomb_alert_until_ms: Option<i64>,
}

impl ThreatPredictionSnapshot {
    pub fn empty(generated_at_ms: i64) -> Self {
        Self {
            schema_version: THREAT_SCHEMA_VERSION,
            generated_at_ms,
            ratings_source: "local_heuristic".to_string(),
            meta_format_key: None,
            opponent_commander_grp_id: None,
            items: Vec::new(),
            archetype_candidates: Vec::new(),
            selected_archetype_id: None,
            selected_archetype_locked: None,
            bomb_alert: None,
            bomb_alert_until_ms: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ThreatPredictionItem, ThreatPredictionReason, ThreatPredictionSnapshot};

    #[test]
    fn envelope_serializes_without_heavy_optional_fields() {
        let snapshot = ThreatPredictionSnapshot::empty(42);
        let value = serde_json::to_value(&snapshot).expect("serialize");
        assert_eq!(value["schemaVersion"], 1);
        assert!(value.get("metaFormatKey").is_none());
        assert!(value.get("bombAlert").is_none());
        assert!(value.get("archetypeCandidates").is_none());
    }

    #[test]
    fn item_reasons_keep_i18n_keys_only() {
        let item = ThreatPredictionItem {
            kind: "threat".to_string(),
            arena_id: 7,
            score: 88,
            tier: "S".to_string(),
            timing: "now".to_string(),
            source_kind: "limited_set".to_string(),
            zone: Some("battlefield".to_string()),
            instance_id: Some(99),
            is_tapped: Some(false),
            count: Some(1),
            power: Some(5),
            toughness: Some(5),
            is_sideboard: None,
            inclusion_rate: None,
            reasons: vec![ThreatPredictionReason {
                key: "overlay.threatReasons.rating".to_string(),
                value: Some(61.2),
            }],
        };
        let value = serde_json::to_value(item).expect("serialize");
        assert_eq!(value["tier"], "S");
        assert_eq!(value["reasons"][0]["key"], "overlay.threatReasons.rating");
        assert!(value["reasons"][0].get("value").is_some());
    }
}
