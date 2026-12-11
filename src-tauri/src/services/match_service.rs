//! Phase 3b match service: tails `Player.log`, drives `MatchEngine`, throttles IPC snapshots and
//! persists completed matches.
//!
//! Kept outside `engine/` (which stays pure) and outside `overlay/` (which only does window/DPI).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use tauri::{AppHandle, Emitter};
use tracing::{info, warn};

use crate::db::{repo, Database};
use crate::engine::format::meta_format_key;
use crate::engine::{CompletedMatch, MatchState};
use crate::log_parser::watcher::PlayerLogWatcher;
use crate::models::{ManualOpenManaPayload, MatchLiveSnapshot};

use super::draft_tracker::DraftTracker;
use super::history_gate::HistoryGate;
use super::meta_service::MetaSnapshotService;
use super::replay_archive::ReplayArchive;
use super::replay_service::ReplayEngine;
use super::replay_session::ReplayService;
use super::match_snapshot::build_snapshot;
use super::threat_service::ThreatService;

const POLL_INTERVAL_MS: u64 = 250;

/// Owns every piece of live-match state (including the single `manual_open_mana` copy).
pub struct MatchService {
    app: AppHandle,
    db: Arc<Database>,
    shutdown: Arc<AtomicBool>,
    log_path: PathBuf,
    replay_dir: PathBuf,
    manual_open_mana: Mutex<ManualOpenManaPayload>,
    last_state: Mutex<Option<MatchState>>,
    last_match_id: Mutex<Option<String>>,
    last_snapshot: Mutex<Option<MatchLiveSnapshot>>,
    /// Issue #82 PR 82-2：真实对局开始时抢占调试台回放。
    replay: Arc<ReplayService>,
    /// Phase 4A-2: per-set card/rating cache + limited threat scoring (no network I/O).
    threat: Arc<ThreatService>,
    /// Phase 4B-2: lazy single-format meta fetch when a constructed match starts.
    meta_snapshot: Arc<MetaSnapshotService>,
    /// Format already requested for the current match; avoids one fetch per frame.
    lazy_meta_format: Mutex<Option<String>>,
    /// Set by the lazy-fetch task; the match loop broadcasts one fresh frame.
    lazy_meta_dirty: Arc<AtomicBool>,
}

impl MatchService {
    pub fn new(
        app: AppHandle,
        db: Arc<Database>,
        shutdown: Arc<AtomicBool>,
        log_path: PathBuf,
        replay_dir: PathBuf,
        replay: Arc<ReplayService>,
        threat: Arc<ThreatService>,
        meta_snapshot: Arc<MetaSnapshotService>,
    ) -> Self {
        Self {
            app,
            db,
            shutdown,
            log_path,
            replay_dir,
            manual_open_mana: Mutex::new(ManualOpenManaPayload::default()),
            last_state: Mutex::new(None),
            last_match_id: Mutex::new(None),
            last_snapshot: Mutex::new(None),
            replay,
            threat,
            meta_snapshot,
            lazy_meta_format: Mutex::new(None),
            lazy_meta_dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Spawns the dedicated OS thread that owns the watcher and the engine.
    pub fn start(self: &Arc<Self>) {
        let service = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("match-service".to_string())
            .spawn(move || service.run());
        if let Err(err) = spawned {
            warn!(error = %err, "failed to spawn match service thread");
        }
    }

    pub fn manual_open_mana(&self) -> ManualOpenManaPayload {
        self.manual_open_mana
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Single source of truth for the manual open-mana override; broadcasts one frame immediately.
    pub fn set_manual_open_mana(&self, payload: ManualOpenManaPayload) -> ManualOpenManaPayload {
        if let Ok(mut guard) = self.manual_open_mana.lock() {
            *guard = payload.clone();
        }
        self.broadcast_now();
        payload
    }

    /// Re-emits the latest known state; used after a manual override so the UI updates instantly.
    pub fn broadcast_now(&self) {
        let state = self.last_state.lock().ok().and_then(|guard| guard.clone());
        if let Some(state) = state {
            let snapshot = self.snapshot_from(&state);
            let _ = self.app.emit("overlay:match_update", &snapshot);
        }
    }

    /// Phase 4B-2 M3: when a constructed/Brawl match starts, fetch only its format
    /// once (manifest + one payload) off the match thread. The next match update
    /// picks up the new cache; DevTools manual refresh remains the force path.
    fn request_lazy_meta(&self, snapshot: &MatchLiveSnapshot) {
        let wanted = if snapshot.in_match {
            meta_format_key(&snapshot.format_key).map(str::to_string)
        } else {
            None
        };
        let mut guard = match self.lazy_meta_format.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.as_deref() == wanted.as_deref() {
            return;
        }
        *guard = wanted.clone();
        drop(guard);
        let Some(format) = wanted else {
            return;
        };
        let service = Arc::clone(&self.meta_snapshot);
        let threat = Arc::clone(&self.threat);
        let app = self.app.clone();
        let dirty = Arc::clone(&self.lazy_meta_dirty);
        tauri::async_runtime::spawn(async move {
            match service.ensure_format(&format).await {
                Ok(true) => {
                    threat.invalidate();
                    dirty.store(true, Ordering::Release);
                    let _ = app.emit("meta:snapshot_updated", &format);
                    info!(format = %format, "lazy meta format fetched");
                }
                Ok(false) => {}
                Err(err) => {
                    warn!(format = %format, code = %err.code, "lazy meta format fetch failed");
                }
            }
        });
    }

    /// Sync snapshot for a WebView that mounted after the last broadcast (boot race).
    pub fn latest_snapshot(&self) -> MatchLiveSnapshot {
        let state = self
            .last_state
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_default();
        self.snapshot_from(&state)
    }

    fn run(&self) {
        let mut pump = ReplayEngine::new();
        let mut watcher = PlayerLogWatcher::new(self.log_path.clone());
        let mut draft = DraftTracker::new(Arc::clone(&self.db));
        let mut replay_archive =
            ReplayArchive::new(Arc::clone(&self.db), self.replay_dir.clone());
        info!(path = %self.log_path.display(), "match service tailing Player.log");

        // Push one baseline frame so the overlay never boots into stale mock data.
        let initial = self.snapshot_from(pump.state());
        if let Ok(mut guard) = self.last_state.lock() {
            *guard = Some(pump.state().clone());
        }
        let _ = self.app.emit("overlay:match_update", &initial);
        self.request_lazy_meta(&initial);
        let mut last_in_match = initial.in_match;
        let mut last: Option<MatchLiveSnapshot> = Some(initial);

        // Issue #87：启动时若 Player.log 已很大，watcher 会分块追读历史；记录初始长度，
        // 历史阶段内只重建引擎状态，不落库/不归档/不喂 draft（否则旧完赛会被反复归档）。
        let startup_len = std::fs::metadata(&self.log_path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        let mut history_gate = HistoryGate::new(startup_len);

        while !self.shutdown.load(Ordering::Acquire) {
            let offset_before = watcher.offset();
            match watcher.poll() {
                Ok(batch) => {
                    let historical = history_gate.observe(offset_before, batch.restarted);
                    let outcome = pump.ingest(&batch);
                    if historical {
                        // 引擎照常重建状态；丢弃历史完赛并清掉历史起始时间，避免污染 live 时长。
                        if !outcome.completed.is_empty() {
                            pump.clear_started();
                        }
                    } else {
                        // Issue #82 PR 82-1：累积当前对局白名单原始日志，MatchCompleted 时归档。
                        // 完赛批次 `outcome.match_id` 已被引擎清空，由 `observe_outcome` 回退到
                        // `completed.last().match_id`；重启清缓冲也在其内部先于累积执行。
                        replay_archive.observe_outcome(&batch, &outcome);
                        // Phase 4A-4：同一批日志交给草稿解析/落库（独立于对局状态机）。
                        if outcome.restarted {
                            draft.reset();
                        }
                        for line in &batch.lines {
                            if let Err(err) = draft.ingest_line(line, Utc::now().timestamp()) {
                                warn!(error = %err.message, "draft persistence failed");
                            }
                        }
                    }
                    if batch.dropped_lines > 0 {
                        warn!(
                            dropped = batch.dropped_lines,
                            "oversized Player.log lines dropped"
                        );
                    }
                    if outcome.restarted {
                        // MTGA rewrote Player.log: manual override and match identity are stale.
                        if let Ok(mut guard) = self.manual_open_mana.lock() {
                            *guard = ManualOpenManaPayload::default();
                        }
                        if let Ok(mut guard) = self.last_match_id.lock() {
                            *guard = None;
                        }
                    } else if let Some(id) = outcome.match_id.clone() {
                        if let Ok(mut guard) = self.last_match_id.lock() {
                            *guard = Some(id);
                        }
                    }
                    if let Ok(mut guard) = self.last_state.lock() {
                        *guard = Some(pump.state().clone());
                    }
                    if !historical {
                        for completed in &outcome.completed {
                            self.persist(completed, pump.started());
                            if let Err(err) = replay_archive.archive_completed(completed) {
                                warn!(error = %err.message, "replay archive write failed");
                            }
                        }
                    }
                    if !outcome.completed.is_empty() {
                        pump.clear_started();
                    }

                    if outcome.changed {
                        let snapshot = self.snapshot_from(pump.state());
                        // Issue #82 PR 82-2：真实对局开始 → 抢占调试台回放并交还 live。
                        if snapshot.in_match && !last_in_match {
                            self.replay.force_stop("live_match_started");
                        }
                        last_in_match = snapshot.in_match;
                        if last.as_ref() != Some(&snapshot) {
                            let _ = self.app.emit("overlay:match_update", &snapshot);
                            self.request_lazy_meta(&snapshot);
                            last = Some(snapshot);
                        }
                    }
                }
                Err(err) => warn!(error = %err, "Player.log poll failed"),
            }
            if self.lazy_meta_dirty.swap(false, Ordering::AcqRel) {
                self.broadcast_now();
            }
            std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }
    }

    fn snapshot_from(&self, state: &MatchState) -> MatchLiveSnapshot {
        let remaining = effective_remaining(&self.db, state);
        let match_id = self.last_match_id.lock().ok().and_then(|guard| guard.clone());
        let previous = self
            .last_snapshot
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        let manual = self.manual_open_mana();
        let threat_prediction = Some(self.threat.predict(state, &manual, match_id.as_deref()));
        let snapshot = build_snapshot(
            &self.db,
            state,
            &remaining,
            match_id,
            manual,
            previous.as_ref(),
            threat_prediction,
        );
        if let Ok(mut guard) = self.last_snapshot.lock() {
            *guard = Some(snapshot.clone());
        }
        snapshot
    }

    fn persist(&self, completed: &CompletedMatch, started: Option<Instant>) {
        match build_match_record(&self.db, completed, started) {
            Some(record) => {
                if let Err(err) = repo::upsert_match(&self.db, &record) {
                    warn!(error = %err.message, "matches upsert failed");
                }
            }
            None => warn!("completed match without a room matchId; skipping matches upsert"),
        }
    }
}

/// Builds the `matches` row from the completion-time snapshot.
///
/// The engine clears `opponent_*` / `my_outside_library` / zones via `begin_new_game()` right after
/// emitting a completion, so reading live state here would persist an empty match (Phase 3b F1).
pub fn build_match_record(
    db: &Database,
    completed: &CompletedMatch,
    started: Option<Instant>,
) -> Option<repo::MatchRecord> {
    let match_id = completed.match_id.clone()?;

    let deck_ids: Vec<i64> = completed
        .initial_deck
        .keys()
        .map(|id| i64::from(*id))
        .collect();
    let deck_rows = repo::get_cards_batch(db, &deck_ids).unwrap_or_default();
    let opp_ids: Vec<i64> = completed
        .opponent_played_cards
        .iter()
        .map(|played| i64::from(played.grp_id))
        .collect();
    let opp_rows = repo::get_cards_batch(db, &opp_ids).unwrap_or_default();

    let remaining = resolve_remaining(
        db,
        &completed.initial_deck,
        &completed.outside_library,
        completed.remaining_deck.clone(),
    );
    let deck_json = serde_json::json!({
        "initial": completed.initial_deck,
        "remaining": remaining,
        "sideboard": completed.sideboard,
        "commander": completed.commander_grp_ids,
    })
    .to_string();
    let opp_cards_json = serde_json::to_string(&completed.opponent_played_cards)
        .unwrap_or_else(|_| "[]".to_string());

    Some(repo::MatchRecord {
        match_id,
        event_name: completed.event_name.clone(),
        format_category: completed.format_category.clone(),
        format_label: completed.format_key.clone(),
        set_code: (!completed.set_code.is_empty()).then(|| completed.set_code.clone()),
        deck_colors: colors_of(&deck_rows, &deck_ids),
        opp_name: (!completed.opponent_name.is_empty()).then(|| completed.opponent_name.clone()),
        opp_colors: colors_of(&opp_rows, &opp_ids),
        result: completed.result.clone(),
        on_play: completed.on_play,
        turns: completed.turns,
        duration_sec: started
            .map(|start| start.elapsed().as_secs().min(i32::MAX as u64) as i32)
            .unwrap_or(0),
        deck_json,
        opp_cards_json,
        played_at: Utc::now().timestamp(),
    })
}

/// `MatchState::remaining_deck()` only decrements ids present in the initial deck, so an alternate
/// printing of a deck card is silently ignored. Spec v4 §2.4: resolve the alt id through
/// `alt_to_base` first, then fall back to a case-insensitive `name_en` match against the deck.
///
/// Shared by the live snapshot and the completion-time persistence path so recorded deck数据 and
/// the overlay always agree (Phase 3c ruling A).
pub fn resolve_remaining(
    db: &Database,
    initial_deck: &std::collections::BTreeMap<i32, i32>,
    outside_library: &std::collections::BTreeMap<i32, i32>,
    mut remaining: std::collections::BTreeMap<i32, i32>,
) -> std::collections::BTreeMap<i32, i32> {
    let unaccounted: Vec<(i32, i32)> = outside_library
        .iter()
        .filter(|(id, count)| **count > 0 && !initial_deck.contains_key(id))
        .map(|(id, count)| (*id, *count))
        .collect();
    if unaccounted.is_empty() {
        return remaining;
    }

    let mut ids: Vec<i64> = initial_deck.keys().map(|id| i64::from(*id)).collect();
    ids.extend(unaccounted.iter().map(|(id, _)| i64::from(*id)));
    let rows = repo::get_cards_batch(db, &ids).unwrap_or_default();

    for (alt_id, count) in unaccounted {
        // `get_cards_batch` already maps an alt printing onto its base row when a mapping exists.
        let row = rows.get(&i64::from(alt_id));
        let target = row
            .map(|row| row.arena_id)
            .and_then(|base| i32::try_from(base).ok())
            .filter(|base| initial_deck.contains_key(base))
            .or_else(|| {
                let name = row?.name_en.to_ascii_lowercase();
                initial_deck.keys().copied().find(|id| {
                    rows.get(&i64::from(*id))
                        .is_some_and(|candidate| candidate.name_en.to_ascii_lowercase() == name)
                })
            });
        if let Some(target) = target {
            if let Some(left) = remaining.get_mut(&target) {
                *left = (*left - count).max(0);
            }
        }
    }
    remaining
}

/// Live-snapshot wrapper around [`resolve_remaining`].
pub fn effective_remaining(
    db: &Database,
    state: &MatchState,
) -> std::collections::BTreeMap<i32, i32> {
    resolve_remaining(
        db,
        &state.my_initial_deck,
        &state.my_outside_library,
        state.remaining_deck(),
    )
}

/// Distinct colors in WUBRG order, e.g. `"UB"`; `None` when the cards are colorless.
fn colors_of(rows: &HashMap<i64, repo::StoredCardRow>, ids: &[i64]) -> Option<String> {
    const ORDER: [&str; 5] = ["W", "U", "B", "R", "G"];
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for id in ids {
        if let Some(row) = rows.get(id) {
            for color in &row.colors {
                seen.insert(color.to_ascii_uppercase());
            }
        }
    }
    let joined: String = ORDER
        .iter()
        .filter(|color| seen.iter().any(|item| item == *color))
        .copied()
        .collect();
    (!joined.is_empty()).then_some(joined)
}

#[cfg(test)]
mod tests {
    use super::{colors_of, ReplayEngine};
    use crate::db::repo::StoredCardRow;
    use crate::log_parser::watcher::PollBatch;
    use serde_json::json;
    use std::collections::HashMap;

    fn room_line(match_id: &str) -> String {
        format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "matchGameRoomStateChangedEvent": {
                    "gameRoomInfo": {
                        "stateType": "MatchGameRoomStateType_Playing",
                        "gameRoomConfig": {
                            "matchId": match_id,
                            "reservedPlayers": [
                                { "playerName": "Me", "systemSeatId": 1, "teamId": 1, "eventId": "Traditional_Ladder" },
                                { "playerName": "Opp", "systemSeatId": 2, "teamId": 2, "eventId": "Traditional_Ladder" }
                            ]
                        }
                    }
                }
            })
        )
    }

    fn connect_line() -> String {
        format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [{
                        "type": "GREMessageType_ConnectResp",
                        "systemSeatIds": [1],
                        "connectResp": {
                            "deckMessage": {
                                "deckCards": vec![98501; 60],
                                "sideboardCards": [],
                                "commanderCards": []
                            }
                        }
                    }]
                }
            })
        )
    }

    fn gre_line(turn: i32, game_over: bool) -> String {
        let mut gsm = json!({
            "turnInfo": { "turnNumber": turn, "activePlayer": 1 },
            "zones": [],
            "gameObjects": [],
        });
        if game_over {
            gsm["gameInfo"] = json!({
                "stage": "GameStage_GameOver",
                "matchState": "MatchState_MatchComplete",
                "results": [{ "scope": "MatchScope_Match", "winningTeamId": 1 }],
            });
        }
        format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [{
                        "systemSeatIds": [1],
                        "gameStateMessage": gsm,
                    }]
                }
            })
        )
    }

    fn batch(lines: Vec<String>) -> PollBatch {
        PollBatch {
            lines,
            restarted: false,
            dropped_lines: 0,
        }
    }

    fn row(arena_id: i64, colors: &[&str]) -> StoredCardRow {
        StoredCardRow {
            arena_id,
            colors: colors.iter().map(|c| c.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn colors_are_unique_and_wubrg_ordered() {
        let mut rows = HashMap::new();
        rows.insert(1, row(1, &["g", "b"]));
        rows.insert(2, row(2, &["U"]));
        rows.insert(3, row(3, &["G"]));
        assert_eq!(colors_of(&rows, &[1, 2, 3]).as_deref(), Some("UBG"));
        assert_eq!(colors_of(&rows, &[9]), None);
    }

    #[test]
    fn pump_merges_a_batch_into_one_change_and_drains_completion() {
        let mut pump = ReplayEngine::new();
        let outcome = pump.ingest(&batch(vec![
            room_line("m-1"),
            connect_line(),
            gre_line(1, false),
        ]));
        assert!(outcome.changed, "a multi-frame batch must report a change");
        assert_eq!(outcome.match_id.as_deref(), Some("m-1"));
        assert!(outcome.completed.is_empty());

        let outcome = pump.ingest(&batch(vec![gre_line(3, true)]));
        assert_eq!(outcome.completed.len(), 1);
        assert_eq!(outcome.completed[0].match_id.as_deref(), Some("m-1"));
        assert!(
            pump.ingest(&batch(vec![])).completed.is_empty(),
            "completion queue is drained exactly once"
        );
    }

    #[test]
    fn restarted_batch_resets_engine_state() {
        let mut pump = ReplayEngine::new();
        pump.ingest(&batch(vec![room_line("m-1"), connect_line()]));
        assert!(!pump.state().my_initial_deck.is_empty());

        let outcome = pump.ingest(&PollBatch {
            lines: Vec::new(),
            restarted: true,
            dropped_lines: 0,
        });
        assert!(outcome.restarted);
        assert!(!outcome.changed || outcome.restarted);
        assert!(pump.state().my_initial_deck.is_empty());
        assert!(!pump.state().active);
    }

    #[test]
    fn initial_replay_drops_old_completions() {
        let mut pump = ReplayEngine::new();
        let outcome = pump.ingest(&batch(vec![
            room_line("m-old"),
            connect_line(),
            gre_line(3, true),
        ]));
        assert!(
            outcome.completed.is_empty(),
            "first poll replays history: its completion must not be persisted"
        );

        let outcome = pump.ingest(&batch(vec![
            room_line("m-new"),
            connect_line(),
            gre_line(3, true),
        ]));
        assert_eq!(outcome.completed.len(), 1);
        assert_eq!(outcome.completed[0].match_id.as_deref(), Some("m-new"));
    }

    #[test]
    fn unrelated_lines_do_not_report_a_change() {
        let mut pump = ReplayEngine::new();
        let outcome = pump.ingest(&batch(vec!["[UnityCrossThreadLogger]not json".to_string()]));
        assert!(!outcome.changed);
        assert!(outcome.completed.is_empty());
    }
}
