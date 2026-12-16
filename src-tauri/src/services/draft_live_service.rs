//! Phase 5A-1: in-process live draft state + IPC snapshot.
//!
//! This service is fed by `MatchService` only in the non-historical log branch.
//! It never reads historical draft sessions from SQLite: `get_live_draft_snapshot`
//! is intentionally process-local, so app startup cannot replay an old draft.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use tauri::{AppHandle, Emitter};
use tracing::warn;

use crate::db::{limited_ratings_repo, match_repo, Database};
use crate::engine::draft_advisor::{
    rank_pack, DraftCardProfile, DraftRatingBook,
};
use crate::engine::draft_types::{
    DraftLiveSnapshot, DraftPoolEntry, DraftReason, DRAFT_SNAPSHOT_SCHEMA_VERSION,
};
use crate::log_parser::draft::DraftLogEvent;
use crate::sync::ai_client::{
    client_from_config, load_ai_server_config, AiDraftHistoryEntry, AiDraftScore,
};

#[derive(Debug, Clone)]
struct CachedModelScores {
    request_seq: u64,
    engine: String,
    model_id: Option<String>,
    scores: Vec<AiDraftScore>,
}

#[derive(Debug, Clone, Default)]
struct LiveDraftState {
    draft_id: Option<String>,
    event_name: String,
    set_code: String,
    draft_type: String,
    pack_number: u32,
    pick_number: u32,
    pack_ids: Vec<i64>,
    picked: BTreeMap<i64, u32>,
    completed: bool,
    history: Vec<AiDraftHistoryEntry>,
    epoch: u64,
    request_seq: u64,
    applied_seq: u64,
    model_scores: Option<CachedModelScores>,
}

#[derive(Debug, Clone)]
pub struct DraftModelContext {
    pub epoch: u64,
    pub request_seq: u64,
    pub draft_id: Option<String>,
    pub set_code: String,
    pub pack_number: u32,
    pub pick_number: u32,
    pub pack_grp_ids: Vec<i64>,
    pub picked_grp_ids: Vec<i64>,
    pub history: Vec<AiDraftHistoryEntry>,
}

#[derive(Debug, Clone)]
struct RatingsCache {
    set_code: String,
    draft_type: String,
    book: DraftRatingBook,
}

/// Only AI-backed inference engines qualify as Pro draft pick recommendations;
/// local 17Lands/heuristic sources expose per-card ratings only.
pub fn is_ai_draft_source(source: &str) -> bool {
    matches!(source.trim(), "ai_draftbot" | "ai_synergy")
}

#[path = "draft_reload.rs"]
mod reload;
use reload::accept_model_frame;

/// Process-local live draft broadcast state.
pub struct DraftLiveService {
    db: Arc<Database>,
    state: Arc<Mutex<Option<LiveDraftState>>>,
    ratings: Mutex<Option<RatingsCache>>,
    replaying_history: AtomicBool,
    app: Option<AppHandle>,
}

impl DraftLiveService {
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            state: Arc::new(Mutex::new(None)),
            ratings: Mutex::new(None),
            replaying_history: AtomicBool::new(false),
            app: None,
        }
    }

    /// Gate `snapshot()` while `MatchService` is chunk-reading startup history.
    pub fn set_replaying_history(&self, replaying: bool) {
        self.replaying_history.store(replaying, Ordering::Release);
    }

    pub fn with_app(mut self, app: AppHandle) -> Self {
        self.app = Some(app);
        self
    }

    /// Drop the rating cache after a 17Lands sync; returns a fresh live frame if any.
    pub fn invalidate(&self) -> Option<DraftLiveSnapshot> {
        if let Ok(mut guard) = self.ratings.lock() {
            *guard = None;
        }
        self.snapshot()
    }

    /// Capture the current pack's top 3 ranked candidates only when `(pack, pick)`
    /// matches the live non-completed draft state.
    pub fn snapshot_top3_for_pick(
        &self,
        pack_number_zero_based: u32,
        pick_number_zero_based: u32,
    ) -> Option<(String, Vec<crate::db::draft_repo::DraftPickRecEntry>, String, Option<String>)> {
        if self.replaying_history.load(Ordering::Acquire) {
            return None;
        }
        let state = self.state.lock().ok()?.clone()?;
        if state.completed
            || state.pack_ids.is_empty()
            || state.pack_number != pack_number_zero_based
            || state.pick_number != pick_number_zero_based
        {
            return None;
        }
        let draft_id = state.draft_id.clone()?;
        let snapshot = self.build_snapshot(&state);
        if !is_ai_draft_source(&snapshot.ratings_source) {
            return None;
        }
        let top3: Vec<crate::db::draft_repo::DraftPickRecEntry> = snapshot
            .pack_candidates
            .iter()
            .filter(|candidate| candidate.arena_id > 0 && candidate.score.is_finite())
            .take(3)
            .enumerate()
            .map(|(index, candidate)| crate::db::draft_repo::DraftPickRecEntry {
                arena_id: candidate.arena_id,
                rank: index as u32 + 1,
                score: candidate.score,
            })
            .collect();
        if top3.is_empty() {
            return None;
        }
        Some((draft_id, top3, snapshot.ratings_source, snapshot.model_id))
    }

    /// Returns whether a live (non-completed, non-historical) draft is currently active.
    pub fn is_active(&self) -> bool {
        if self.replaying_history.load(Ordering::Acquire) {
            return false;
        }
        self.state
            .lock()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .map(|state| !state.completed && !state.pack_ids.is_empty())
            })
            .unwrap_or(false)
    }

    /// Issue #221: validates exact active draft, 1-based pack/pick, and card multiset fingerprint.
    pub fn matches_pack_fingerprint(
        &self,
        draft_id: Option<&str>,
        set_code: &str,
        pack_number: u32,
        pick_number: u32,
        pack_arena_ids: &[i64],
    ) -> bool {
        if self.replaying_history.load(Ordering::Acquire) || pack_arena_ids.is_empty() {
            return false;
        }
        let Ok(guard) = self.state.lock() else {
            return false;
        };
        let Some(state) = guard.as_ref() else {
            return false;
        };
        if state.completed
            || state.draft_id.as_deref() != draft_id
            || !state.set_code.eq_ignore_ascii_case(set_code)
            || state.pack_number + 1 != pack_number
            || state.pick_number + 1 != pick_number
            || state.pack_ids.len() != pack_arena_ids.len()
        {
            return false;
        }
        let mut expected = state.pack_ids.clone();
        let mut actual = pack_arena_ids.to_vec();
        expected.sort_unstable();
        actual.sort_unstable();
        expected == actual
    }

    /// Returns the current live snapshot (if any), without reading SQLite history.
    pub fn snapshot(&self) -> Option<DraftLiveSnapshot> {
        if self.replaying_history.load(Ordering::Acquire) {
            return None;
        }
        let state = self.state.lock().ok()?.clone()?;
        Some(self.build_snapshot(&state))
    }

    /// Clear live state. Returns an inactive frame if a live draft was active.
    pub fn clear(&self) -> Option<DraftLiveSnapshot> {
        let mut state = self.state.lock().ok()?;
        let was_active = state.take().is_some();
        if was_active {
            Some(DraftLiveSnapshot::inactive(Utc::now().timestamp_millis()))
        } else {
            None
        }
    }

    /// Clear live state without emitting/broadcasting (used while replaying startup history).
    pub fn clear_silent(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.take();
        }
    }

    /// Apply one parsed draft event and return a frame to broadcast.
    pub fn observe_event(&self, event: &DraftLogEvent) -> Option<DraftLiveSnapshot> {
        self.replaying_history.store(false, Ordering::Release);
        self.apply_event(event, true)
    }

    /// Apply a historical replay draft event into memory without spawning AI or broadcasting.
    pub fn observe_historical_event(&self, event: &DraftLogEvent) {
        let _ = self.apply_event(event, false);
    }

    /// Promote surviving historical draft state once history replay reaches live EOF.
    pub fn activate_resumed_snapshot(&self) -> Option<DraftLiveSnapshot> {
        self.replaying_history.store(false, Ordering::Release);
        let guard = self.state.lock().ok()?;
        let state = guard.as_ref()?;
        if state.completed || state.pack_ids.is_empty() {
            return None;
        }
        let snapshot = self.build_snapshot(state);
        drop(guard);
        if snapshot.active {
            self.maybe_spawn_model(snapshot.clone());
        }
        Some(snapshot)
    }

    fn apply_event(
        &self,
        event: &DraftLogEvent,
        trigger_model: bool,
    ) -> Option<DraftLiveSnapshot> {
        let mut guard = self.state.lock().ok()?;
        let mut should_request_model = false;
        match event {
            DraftLogEvent::SessionStart {
                draft_id,
                event_name,
                set_code,
                draft_type,
            } => {
                let next_epoch = guard
                    .as_ref()
                    .map(|state| state.epoch.saturating_add(1))
                    .unwrap_or(1);
                *guard = Some(LiveDraftState {
                    draft_id: Some(draft_id.clone()),
                    event_name: event_name.clone(),
                    set_code: set_code.clone(),
                    draft_type: draft_type.clone(),
                    epoch: next_epoch,
                    ..LiveDraftState::default()
                });
            }
            DraftLogEvent::ResumedPool { picked_pool } => {
                let Some(state) = guard.as_mut() else {
                    return None;
                };
                state.picked.clear();
                for arena_id in picked_pool {
                    *state.picked.entry(*arena_id).or_default() += 1;
                }
            }
            DraftLogEvent::PackUpdate {
                pack_number,
                pick_number,
                cards,
            } => {
                let Some(state) = guard.as_mut() else {
                    // App started mid-draft: never fabricate a partial session.
                    return None;
                };
                state.pack_number = *pack_number;
                state.pick_number = *pick_number;
                state.pack_ids = cards.clone();
                state.request_seq = state.request_seq.saturating_add(1);
                state.model_scores = None;
                should_request_model = true;
            }
            DraftLogEvent::PickMade {
                pack_number,
                pick_number,
                picked,
            } => {
                let Some(state) = guard.as_mut() else {
                    return None;
                };
                state.pack_number = *pack_number;
                state.pick_number = *pick_number;
                if let Some(picked_id) = picked.first().copied() {
                    state.history.push(AiDraftHistoryEntry {
                        pack_grp_ids: state.pack_ids.clone(),
                        picked_grp_id: picked_id,
                    });
                }
                for arena_id in picked {
                    *state.picked.entry(*arena_id).or_default() += 1;
                }
                state.request_seq = state.request_seq.saturating_add(1);
                state.model_scores = None;
            }
            DraftLogEvent::SessionPaused => {
                let was_active = guard.take().is_some();
                return if was_active {
                    Some(DraftLiveSnapshot::inactive(Utc::now().timestamp_millis()))
                } else {
                    None
                };
            }
            DraftLogEvent::Completed { picked_pool } => {
                let Some(state) = guard.as_mut() else {
                    return None;
                };
                state.picked.clear();
                for arena_id in picked_pool {
                    *state.picked.entry(*arena_id).or_default() += 1;
                }
                state.completed = true;
                state.model_scores = None;
                let snapshot = self.build_snapshot(state);
                *guard = None;
                return Some(snapshot);
            }
        }
        let snapshot = guard.as_ref().map(|state| self.build_snapshot(state));
        drop(guard);
        if trigger_model {
            if let Some(local) = snapshot.as_ref() {
                if local.active && should_request_model {
                    self.maybe_spawn_model(local.clone());
                }
            }
        }
        snapshot
    }

    pub fn model_context(&self) -> Option<DraftModelContext> {
        let guard = self.state.lock().ok()?;
        let state = guard.as_ref()?;
        if state.completed || state.pack_ids.is_empty() {
            return None;
        }
        Some(DraftModelContext {
            epoch: state.epoch,
            request_seq: state.request_seq,
            draft_id: state.draft_id.clone(),
            set_code: state.set_code.clone(),
            pack_number: state.pack_number,
            pick_number: state.pick_number,
            pack_grp_ids: state.pack_ids.clone(),
            picked_grp_ids: state
                .picked
                .iter()
                .flat_map(|(arena_id, count)| {
                    std::iter::repeat(*arena_id).take(*count as usize)
                })
                .collect(),
            history: state.history.clone(),
        })
    }

    /// Apply an AI score frame only if the epoch/key/sequence still match.
    pub fn apply_model_scores(
        &self,
        context: &DraftModelContext,
        engine: &str,
        model_id: Option<&str>,
        scores: &[AiDraftScore],
    ) -> Option<DraftLiveSnapshot> {
        let mut guard = self.state.lock().ok()?;
        let state = guard.as_mut()?;
        if !cache_model_frame(state, context, engine, model_id, scores) {
            return None;
        }
        Some(self.build_snapshot(state))
    }

    fn maybe_spawn_model(&self, local: DraftLiveSnapshot) {
        let Some(app) = self.app.clone() else {
            return;
        };
        let Some(context) = self.model_context() else {
            return;
        };
        let Ok(config) = load_ai_server_config(&self.db) else {
            return;
        };
        let Ok(Some(client)) = client_from_config(&config) else {
            return;
        };
        let state = Arc::clone(&self.state);
        tauri::async_runtime::spawn(async move {
            let Ok(result) = client
                .score_draft(
                    &context.set_code,
                    &context.pack_grp_ids,
                    &context.picked_grp_ids,
                    &context.history,
                )
                .await
            else {
                return;
            };
            if result.scores.is_empty() {
                return;
            }
            let Some(snapshot) = apply_shared_model_frame(
                &state,
                &context,
                &result.engine,
                result.model_id.as_deref(),
                &result.scores,
                local,
            ) else {
                return;
            };
            if let Ok(guard) = state.lock() {
                if guard.as_ref().is_some_and(|s| reload::matches(s, &context)) {
                    let _ = app.emit("overlay:draft_update", &snapshot);
                }
            };
        });
    }

    fn build_snapshot(&self, state: &LiveDraftState) -> DraftLiveSnapshot {
        let now = Utc::now().timestamp_millis();
        let mut ids = state.pack_ids.clone();
        ids.extend(state.picked.keys().copied());
        ids.sort_unstable();
        ids.dedup();
        let rows = match match_repo::get_cards_batch(&self.db, &ids) {
            Ok(rows) => rows,
            Err(err) => {
                warn!(error = %err.message, "draft live card load failed");
                HashMap::new()
            }
        };
        let pack_profiles: Vec<DraftCardProfile> = state
            .pack_ids
            .iter()
            .map(|arena_id| {
                rows.get(arena_id)
                    .map(profile_from_row)
                    .unwrap_or_else(|| DraftCardProfile {
                        arena_id: *arena_id,
                        ..DraftCardProfile::default()
                    })
            })
            .collect();
        let mut picked_profiles: Vec<DraftCardProfile> = Vec::new();
        for (arena_id, count) in &state.picked {
            let profile = rows
                .get(arena_id)
                .map(profile_from_row)
                .unwrap_or_else(|| DraftCardProfile {
                    arena_id: *arena_id,
                    ..DraftCardProfile::default()
                });
            picked_profiles.extend(std::iter::repeat(profile).take((*count as usize).min(16)));
        }
        let cache = self.load_ratings(&state.set_code, &state.draft_type);
        let book = cache.map(|cache| cache.book).unwrap_or_default();
        let output = rank_pack(
            &pack_profiles,
            &picked_profiles,
            &book,
            state.pack_number + 1,
            state.pick_number + 1,
        );
        let picked_pool: Vec<DraftPoolEntry> = state
            .picked
            .iter()
            .map(|(arena_id, count)| DraftPoolEntry {
                arena_id: *arena_id,
                count: *count,
            })
            .collect();
        let snapshot = DraftLiveSnapshot {
            schema_version: DRAFT_SNAPSHOT_SCHEMA_VERSION,
            generated_at_ms: now,
            active: !state.completed && !state.pack_ids.is_empty(),
            completed: state.completed,
            draft_id: state.draft_id.clone(),
            event_name: state.event_name.clone(),
            set_code: state.set_code.clone(),
            draft_type: state.draft_type.clone(),
            pack_number: state.pack_number + 1,
            pick_number: state.pick_number + 1,
            model_id: Some(
                if output.ratings_source == "17lands" {
                    "local-17lands"
                } else {
                    "local-heuristic"
                }
                .to_string(),
            ),
            ratings_source: output.ratings_source,
            pack_candidates: output.candidates,
            picked_pool,
            picked_count: state.picked.values().sum(),
        };
        if !state.completed {
            if let Some(cached) = state
                .model_scores
                .as_ref()
                .filter(|cached| cached.request_seq == state.request_seq)
            {
                if let Some(merged) = merge_model_scores(
                    snapshot.clone(),
                    &cached.engine,
                    cached.model_id.as_deref(),
                    &cached.scores,
                ) {
                    return merged;
                }
            }
        }
        snapshot
    }

    fn load_ratings(&self, set_code: &str, draft_type: &str) -> Option<RatingsCache> {
        if set_code.trim().is_empty() {
            return None;
        }
        if let Ok(guard) = self.ratings.lock() {
            if let Some(cache) = guard.as_ref() {
                if cache.set_code.eq_ignore_ascii_case(set_code)
                    && cache.draft_type == draft_type
                {
                    return Some(cache.clone());
                }
            }
        }
        let book = load_ratings_book_for_set(&self.db, set_code, draft_type)?;
        let cache = RatingsCache {
            set_code: set_code.to_string(),
            draft_type: draft_type.to_string(),
            book,
        };
        if let Ok(mut guard) = self.ratings.lock() {
            *guard = Some(cache.clone());
        }
        Some(cache)
    }
}

pub(crate) fn load_ratings_book_for_set(
    db: &Database,
    set_code: &str,
    draft_type: &str,
) -> Option<DraftRatingBook> {
    if set_code.trim().is_empty() {
        return None;
    }
    let rows = limited_ratings_repo::ratings_for_set(db, set_code).ok()?;
    let alt = crate::db::threat_repo::alt_to_base_map(db).unwrap_or_default();
    let index = super::rating_fusion::build(&rows, draft_type, &alt);
    let mut book = DraftRatingBook {
        by_arena: index.ids,
        by_name: index.names,
    };
    for (variant, base) in alt {
        if let Some(strength) = book.by_arena.get(&base).cloned() {
            book.by_arena.insert(variant, strength);
        }
    }
    if book.is_empty() {
        return None;
    }
    Some(book)
}

fn merge_model_scores(
    mut local: DraftLiveSnapshot,
    engine: &str,
    model_id: Option<&str>,
    scores: &[AiDraftScore],
) -> Option<DraftLiveSnapshot> {
    let model: HashMap<i64, f64> = scores
        .iter()
        .filter(|score| score.grp_id > 0 && score.score.is_finite())
        .map(|score| (score.grp_id, score.score))
        .collect();
    if model.is_empty() {
        return None;
    }
    let ai_key = if engine == "ai_synergy" {
        "overlay.draftReasons.aiSynergy"
    } else {
        "overlay.draftReasons.ai"
    };
    let mut matched = false;
    for candidate in &mut local.pack_candidates {
        if let Some(score) = model.get(&candidate.arena_id) {
            candidate.score = (*score * 100.0).round() / 100.0;
            candidate.reasons.insert(
                0,
                DraftReason {
                    key: ai_key.to_string(),
                    value: None,
                },
            );
            matched = true;
        }
    }
    if !matched {
        return None;
    }
    local
        .pack_candidates
        .sort_by(|left, right| right.score.total_cmp(&left.score));
    for (index, candidate) in local.pack_candidates.iter_mut().enumerate() {
        candidate.rank = index as u32 + 1;
    }
    local.ratings_source = engine.to_string();
    local.model_id = model_id.map(str::to_string);
    Some(local)
}

fn cache_model_frame(
    state: &mut LiveDraftState,
    context: &DraftModelContext,
    engine: &str,
    model_id: Option<&str>,
    scores: &[AiDraftScore],
) -> bool {
    let matched = scores.iter().any(|score| {
        score.grp_id > 0 && score.score.is_finite() && state.pack_ids.contains(&score.grp_id)
    });
    if !matched || !accept_model_frame(state, context) {
        return false;
    }
    state.model_scores = Some(CachedModelScores {
        request_seq: context.request_seq,
        engine: engine.to_string(),
        model_id: model_id.map(str::to_string),
        scores: scores.to_vec(),
    });
    true
}

fn apply_shared_model_frame(
    state: &Arc<Mutex<Option<LiveDraftState>>>,
    context: &DraftModelContext,
    engine: &str,
    model_id: Option<&str>,
    scores: &[AiDraftScore],
    local: DraftLiveSnapshot,
) -> Option<DraftLiveSnapshot> {
    {
        let mut guard = state.lock().ok()?;
        let current = guard.as_mut()?;
        if !cache_model_frame(current, context, engine, model_id, scores) {
            return None;
        }
    }
    merge_model_scores(local, engine, model_id, scores)
}

pub(crate) fn profile_from_row(row: &crate::db::repo::StoredCardRow) -> DraftCardProfile {
    DraftCardProfile {
        arena_id: row.arena_id,
        name_en: row.name_en.clone(),
        mana_cost: row.mana_cost.clone(),
        cmc: row.cmc,
        colors: row.colors.clone(),
        types: row.types.clone(),
        rarity: row.rarity.clone(),
        power: row.power.map(|value| value as i32),
        toughness: row.toughness.map(|value| value as i32),
        en_text: row.en_text.clone(),
    }
}

#[cfg(test)]
#[path = "draft_live_service_tests.rs"]
mod tests;
