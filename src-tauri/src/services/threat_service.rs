//! Owns the in-memory card/rating cache for Phase 4A-2 threat prediction.
//!
//! Runs on the match-service thread: DB access is short and cached per set; the
//! evaluator is pure (`engine/threat_eval.rs`). No network I/O happens here — 17Lands
//! sync is explicit-trigger only (ADR-004), and `invalidate()` forces a reload after
//! a successful sync.
//!
//! `/!\` `engine/match_state.rs` is at its line cap: everything lives here and in
//! `engine/threat_eval.rs` instead.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use tracing::warn;

use crate::db::repo::StoredCardRow;
use crate::db::{limited_ratings_repo, threat_repo, Database};
use crate::engine::format::meta_format_key;
use crate::engine::threat_eval::{evaluate, CardProfile, OpenMana, RatingProfile, ThreatContext};
use crate::engine::threat_types::{ThreatPredictionItem, ThreatPredictionSnapshot};
use crate::engine::MatchState;
use crate::models::ManualOpenManaPayload;

/// How long the "bomb alert" requested by the backend stays valid for the overlay.
pub const BOMB_ALERT_WINDOW_MS: i64 = 4_500;

/// Formats we prefer when several `limited_ratings` rows exist for one card.
const PREMIER_PRIORITY: [&str; 6] = [
    "PremierDraft",
    "TradDraft",
    "QuickDraft",
    "PickTwoDraft",
    "Sealed",
    "TradSealed",
];
const SEALED_PRIORITY: [&str; 6] = [
    "Sealed",
    "TradSealed",
    "PremierDraft",
    "TradDraft",
    "QuickDraft",
    "PickTwoDraft",
];

#[derive(Default)]
struct ThreatCache {
    set_code: String,
    loaded: bool,
    context: ThreatContext,
    /// `(match_id, game_number)` — used to reset per-game bomb alerts.
    game_key: Option<(String, i32)>,
    alerted: Vec<i64>,
    /// Active backend bomb alert: `(item, until_ms)`.
    bomb: Option<(ThreatPredictionItem, i64)>,
}

pub struct ThreatService {
    db: Arc<Database>,
    cache: Mutex<ThreatCache>,
}

impl ThreatService {
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            cache: Mutex::new(ThreatCache::default()),
        }
    }

    /// Forces the next prediction to reload cards/ratings (after a 17Lands sync).
    pub fn invalidate(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.loaded = false;
            cache.bomb = None;
        }
    }

    /// Builds the lightweight prediction envelope for the current engine state.
    pub fn predict(
        &self,
        state: &MatchState,
        manual: &ManualOpenManaPayload,
        match_id: Option<&str>,
    ) -> ThreatPredictionSnapshot {
        let now_ms = Utc::now().timestamp_millis();
        if !state.active {
            return ThreatPredictionSnapshot::empty(now_ms);
        }
        let meta_key = meta_format_key(&state.format_key).map(str::to_string);
        if state.set_code.trim().is_empty() {
            // Constructed/Brawl matches have no limited set: keep the 4B format key but
            // do not touch the DB or produce limited items.
            let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
            snapshot.meta_format_key = meta_key;
            return snapshot;
        }

        let mut cache = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !cache.loaded || cache.set_code != state.set_code {
            self.load_context(&mut cache, &state.set_code, &state.format_key);
        }

        let game_key = (
            match_id.unwrap_or_default().to_string(),
            state.game_number,
        );
        if cache.game_key.as_ref() != Some(&game_key) {
            cache.game_key = Some(game_key);
            cache.alerted.clear();
            cache.bomb = None;
        }

        let open_mana = if manual.enabled {            OpenMana {
                total: u32::from(manual.total),
                colors: manual
                    .colors
                    .iter()
                    .map(|(color, count)| (color.clone(), u32::from(*count)))
                    .collect::<BTreeMap<_, _>>(),
                manual: true,
            }
        } else {
            let colors = crate::services::match_snapshot::opponent_mana_colors(
                &self.db,
                &state.opponent_open_mana_grp_ids,
            );
            OpenMana {
                total: state.opponent_open_mana_total.max(0) as u32,
                colors,
                manual: false,
            }
        };

        let mut snapshot = evaluate(state, &cache.context, &open_mana, meta_key, now_ms);
        self.update_bomb_alert(&mut cache, &mut snapshot, now_ms);
        snapshot
    }

    fn load_context(&self, cache: &mut ThreatCache, set_code: &str, format_key: &str) {
        let cards = threat_repo::cards_for_set(&self.db, set_code)
            .map(|rows| rows.iter().map(profile_from_row).collect::<Vec<_>>())
            .unwrap_or_else(|err| {
                warn!(error = %err.message, set = set_code, "threat cache: card load failed");
                Vec::new()
            });
        let ratings = limited_ratings_repo::ratings_for_set(&self.db, set_code).unwrap_or_default();
        let alt_to_base = threat_repo::alt_to_base_map(&self.db).unwrap_or_default();

        let priority: &[&str] = if format_key.contains("sealed") {
            &SEALED_PRIORITY
        } else {
            &PREMIER_PRIORITY
        };
        let mut ratings_by_arena: HashMap<i64, RatingProfile> = HashMap::new();
        let mut ratings_by_name: HashMap<String, RatingProfile> = HashMap::new();
        for format in priority {
            for row in ratings.iter().filter(|row| row.format == *format) {
                let profile = RatingProfile {
                    gih_wr: row.gih_wr,
                    iwd: row.iwd,
                    alsa: row.alsa,
                    grade: row.grade.clone(),
                };
                if let Some(arena_id) = row.arena_id.filter(|id| *id > 0) {
                    ratings_by_arena.entry(arena_id).or_insert_with(|| profile.clone());
                }
                for key in rating_name_keys(&row.card_name_en) {
                    ratings_by_name.entry(key).or_insert_with(|| profile.clone());
                }
            }
        }

        cache.context = ThreatContext {
            cards,
            ratings_by_arena,
            ratings_by_name,
            alt_to_base,
        };
        cache.set_code = set_code.to_string();
        cache.loaded = true;
        cache.bomb = None;
        // `alerted` is intentionally NOT cleared here: reloading after a ratings sync
        // must not re-alert a bomb that is already on the battlefield. Per-game reset
        // is handled by the `game_key` change above.
    }

    fn update_bomb_alert(
        &self,
        cache: &mut ThreatCache,
        snapshot: &mut ThreatPredictionSnapshot,
        now_ms: i64,
    ) {
        if let Some((item, until)) = &cache.bomb {
            if now_ms < *until {
                snapshot.bomb_alert = Some(item.clone());
                snapshot.bomb_alert_until_ms = Some(*until);
                return;
            }
            cache.bomb = None;
        }

        let candidate = snapshot
            .items
            .iter()
            .filter(|item| item.kind == "threat")
            .filter(|item| item.tier == "S" || item.tier == "A")
            .filter(|item| matches!(item.zone.as_deref(), Some("battlefield") | Some("stack")))
            .filter(|item| !cache.alerted.contains(&item.arena_id))
            .max_by_key(|item| item.score)
            .cloned();
        if let Some(item) = candidate {
            cache.alerted.push(item.arena_id);
            let until = now_ms + BOMB_ALERT_WINDOW_MS;
            snapshot.bomb_alert = Some(item.clone());
            snapshot.bomb_alert_until_ms = Some(until);
            cache.bomb = Some((item, until));
        }
    }
}

fn rating_name_keys(name: &str) -> Vec<String> {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![key.clone()];
    if let Some((front, _)) = key.split_once(" // ") {
        let front = front.trim().to_string();
        if !front.is_empty() && front != key {
            keys.push(front);
        }
    }
    keys
}

fn profile_from_row(row: &StoredCardRow) -> CardProfile {
    CardProfile {
        arena_id: row.arena_id,
        name_en: row.name_en.clone(),
        mana_cost: row.mana_cost.clone(),
        cmc: row.cmc,
        types: row
            .types
            .iter()
            .map(|kind| kind.trim().to_ascii_lowercase())
            .collect(),
        rarity: row.rarity.clone(),
        power: row.power.map(|value| value.round() as i32),
        toughness: row.toughness.map(|value| value.round() as i32),
        en_text: row.en_text.clone(),
    }
}

#[cfg(test)]
#[path = "threat_service_tests.rs"]
mod tests;
