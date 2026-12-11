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
use crate::db::{limited_ratings_repo, match_repo, meta_repo, repo, threat_repo, Database};
use crate::engine::format::meta_format_key;
use crate::engine::constructed_threats::{
    evaluate_constructed, ConstructedInput, ResolvedMetaCard,
};
use crate::engine::meta_types::{parse_snapshot, MetaSnapshotFile, META_QUALITY_NONE};
use crate::engine::threat_eval::{evaluate, CardProfile, OpenMana, RatingProfile, ThreatContext};
use crate::engine::threat_types::{ThreatPredictionItem, ThreatPredictionSnapshot};
use crate::engine::MatchState;
use crate::models::ManualOpenManaPayload;

/// How long the "bomb alert" requested by the backend stays valid for the overlay.
pub const BOMB_ALERT_WINDOW_MS: i64 = 4_500;

#[derive(Default)]
struct ThreatCache {
    set_code: String,
    loaded: bool,
    context: ThreatContext,
    /// `(match_id, game_number)` — used to reset per-game bomb alerts and the
    /// constructed manual archetype lock.
    game_key: Option<(String, i32)>,
    alerted: Vec<i64>,
    /// Active backend bomb alert: `(item, until_ms)`.
    bomb: Option<(ThreatPredictionItem, i64)>,
    /// 4B-2 constructed/Brawl snapshot context (resolved from the local meta cache).
    constructed: Option<ConstructedCache>,
    /// Manual archetype lock for the current match/game (reset on `game_key` change).
    selected_archetype: Option<String>,
}

#[derive(Default)]
struct ConstructedCache {
    format_key: String,
    generated_at: i64,
    snapshot: Option<MetaSnapshotFile>,
    resolved_cards: HashMap<String, ResolvedMetaCard>,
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

    /// Forces the next prediction to reload cards/ratings after a sync.
    pub fn invalidate(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.loaded = false;
            cache.bomb = None;
            cache.constructed = None;
            cache.selected_archetype = None;
        }
    }

    /// Manual archetype lock/unlock (4B-2 IPC). The selection is reset when the
    /// match/game key changes; unknown ids are ignored at prediction time.
    pub fn set_selected_archetype(&self, archetype_id: Option<String>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.selected_archetype = archetype_id
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty());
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
        let mut cache = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let game_key = (
            match_id.unwrap_or_default().to_string(),
            state.game_number,
        );
        if cache.game_key.as_ref() != Some(&game_key) {
            let game_changed = cache.game_key.is_some();
            cache.game_key = Some(game_key);
            cache.alerted.clear();
            cache.bomb = None;
            if game_changed {
                cache.selected_archetype = None;
            }
        }

        if state.set_code.trim().is_empty() {
            return self.predict_constructed(state, manual, meta_key, now_ms, &mut cache);
        }

        if !cache.loaded || cache.set_code != state.set_code {
            self.load_context(&mut cache, &state.set_code, &state.format_key);
        }

        let open_mana = self.open_mana(state, manual);
        let mut snapshot = evaluate(state, &cache.context, &open_mana, meta_key, now_ms);
        self.update_bomb_alert(&mut cache, &mut snapshot, now_ms);
        snapshot
    }

    fn predict_constructed(
        &self,
        state: &MatchState,
        manual: &ManualOpenManaPayload,
        meta_key: Option<String>,
        now_ms: i64,
        cache: &mut ThreatCache,
    ) -> ThreatPredictionSnapshot {
        let Some(format_key) = meta_key.as_deref() else {
            return ThreatPredictionSnapshot::empty(now_ms);
        };
        let row = meta_repo::get(&self.db, format_key).ok().flatten();
        let Some(row) = row else {
            let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
            snapshot.meta_format_key = meta_key;
            return snapshot;
        };

        let needs_reload = cache
            .constructed
            .as_ref()
            .map(|context| {
                context.format_key != format_key || context.generated_at != row.generated_at
            })
            .unwrap_or(true);
        if needs_reload {
            match self.load_constructed_context(format_key, row.generated_at, &row.payload_json) {
                Some(context) if context.snapshot.is_some() => cache.constructed = Some(context),
                _ => {
                    warn!(format = format_key, "threat cache: constructed snapshot load failed");
                    cache.constructed = None;
                    let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
                    snapshot.meta_format_key = meta_key;
                    return snapshot;
                }
            }
        }

        let Some(context) = cache.constructed.as_ref() else {
            let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
            snapshot.meta_format_key = meta_key;
            return snapshot;
        };
        let Some(snapshot_file) = context.snapshot.as_ref() else {
            let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
            snapshot.meta_format_key = meta_key;
            return snapshot;
        };
        if snapshot_file.quality == META_QUALITY_NONE {
            let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
            snapshot.meta_format_key = meta_key;
            snapshot.ratings_source = "meta_snapshot".to_string();
            return snapshot;
        }

        let observed = self.observed_profiles(state);
        let commander_colors = self.commander_colors(state);
        let open_mana = self.open_mana(state, manual);
        let evaluation = evaluate_constructed(
            state,
            &ConstructedInput {
                format_key,
                quality: &snapshot_file.quality,
                game_number: state.game_number,
                archetypes: &snapshot_file.archetypes,
                staples: &snapshot_file.staples,
                resolved_cards: &context.resolved_cards,
                observed_cards: &observed,
                commander_colors: commander_colors.as_deref(),
                selected_archetype_id: cache.selected_archetype.as_deref(),
                open_mana: &open_mana,
                now_ms,
            },
        );
        let mut snapshot = ThreatPredictionSnapshot::empty(now_ms);
        snapshot.meta_format_key = meta_key;
        snapshot.ratings_source = evaluation.ratings_source;
        snapshot.items = evaluation.items;
        snapshot.archetype_candidates = evaluation.candidates;
        snapshot.selected_archetype_locked = Some(
            cache
                .selected_archetype
                .as_deref()
                .is_some_and(|id| evaluation.selected_archetype_id.as_deref() == Some(id)),
        );
        snapshot.selected_archetype_id = evaluation.selected_archetype_id;
        snapshot.opponent_commander_grp_id = state.opponent_commander_grp_id.map(i64::from);
        // Bomb alerts are the limited 4A affordance; constructed predictions stay
        // passive until 4B-3 exposes the archetype panel.
        snapshot
    }

    fn open_mana(&self, state: &MatchState, manual: &ManualOpenManaPayload) -> OpenMana {
        if manual.enabled {
            OpenMana {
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
        }
    }

    fn observed_profiles(&self, state: &MatchState) -> HashMap<i64, CardProfile> {
        let mut ids: Vec<i64> = state
            .opponent_cards
            .iter()
            .map(|card| i64::from(card.grp_id))
            .chain(state.opponent_played_cards.iter().map(|card| i64::from(card.grp_id)))
            .filter(|id| *id > 0)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        match_repo::get_cards_batch(&self.db, &ids)
            .map(|rows| {
                rows.iter()
                    .map(|(id, row)| (*id, profile_from_row(row)))
                    .collect()
            })
            .unwrap_or_else(|err| {
                warn!(error = %err.message, "threat cache: observed card load failed");
                HashMap::new()
            })
    }

    fn commander_colors(&self, state: &MatchState) -> Option<Vec<String>> {
        let grp_id = i64::from(state.opponent_commander_grp_id?);
        match_repo::get_cards_batch(&self.db, &[grp_id])
            .ok()
            .and_then(|rows| rows.values().next().map(|row| row.colors.clone()))
    }

    fn load_constructed_context(
        &self,
        format_key: &str,
        generated_at: i64,
        payload_json: &str,
    ) -> Option<ConstructedCache> {
        let snapshot = parse_snapshot(payload_json).ok()?;
        if snapshot.format != format_key {
            warn!(
                format = format_key,
                payload_format = %snapshot.format,
                "threat cache: meta payload format mismatch"
            );
            return None;
        }
        let mut names: Vec<String> = Vec::new();
        for archetype in &snapshot.archetypes {
            for card in archetype
                .signature_cards
                .iter()
                .chain(archetype.mainboard_cards.iter())
                .chain(archetype.sideboard_cards.iter())
            {
                names.push(card.name_en.trim().to_lowercase());
            }
        }
        for staple in &snapshot.staples {
            names.push(staple.name_en.trim().to_lowercase());
        }
        names.sort();
        names.dedup();

        let mut resolved_cards: HashMap<String, ResolvedMetaCard> = HashMap::new();
        for name in names {
            if resolved_cards.contains_key(&name) {
                continue;
            }
            let row = repo::get_card_by_name_en(&self.db, &name, None)
                .ok()
                .flatten()
                .or_else(|| {
                    name.split_once(" // ").and_then(|(front, _)| {
                        repo::get_card_by_name_en(&self.db, front.trim(), None)
                            .ok()
                            .flatten()
                    })
                });
            if let Some(row) = row {
                resolved_cards.insert(
                    name,
                    ResolvedMetaCard {
                        arena_id: row.arena_id,
                        profile: profile_from_row(&row),
                        colors: row.colors.clone(),
                    },
                );
            }
        }
        Some(ConstructedCache {
            format_key: format_key.to_string(),
            generated_at,
            snapshot: Some(snapshot),
            resolved_cards,
        })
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

        let priority = limited_ratings_repo::rating_priority(format_key);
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
