//! Issue #87：启动时 `Player.log` 历史追读阶段判定。
//!
//! 背景：`PlayerLogWatcher` 每轮最多读 1 MiB，而启动时日志可能远大于 1 MiB；仅靠
//! `ReplayEngine.initial_replay_done`（只丢首个 poll 的 completion）会让后续分块中的
//! **历史对局完赛**被当成 live，重复写归档（Issue #87 实测 27 份重复归档）。
//!
//! 门控语义：
//! - 启动时记录日志初始字节长度 `startup_len`；
//! - 某批次**读取起点**仍在 `startup_len` 内且未触发 `restarted` → 历史追读阶段；
//! - 历史阶段内引擎照常重建状态（保留「启动时已开局的对局继续 live 跟踪」），但不落库、
//!   不归档、不喂 draft；`restarted` 立即解除历史阶段（新文件内容按 live 处理）；
//! - 用「读取起点」而不是「读取终点」判定，避免跨边界的那一批把日志尾部旧局完赛漏成 live。

use crate::engine::draft_types::DraftLiveSnapshot;
use crate::log_parser::watcher::PollBatch;

use super::draft_live_service::DraftLiveService;
use super::draft_tracker::DraftTracker;

#[derive(Debug)]
pub(crate) struct HistoryGate {
    startup_len: u64,
    active: bool,
}

impl HistoryGate {
    pub(crate) fn new(startup_len: u64) -> Self {
        Self {
            startup_len,
            active: startup_len > 0,
        }
    }

    /// 返回该批次是否属于历史追读阶段。
    pub(crate) fn observe(&mut self, offset_before: u64, restarted: bool) -> bool {
        if restarted {
            self.active = false;
            return false;
        }
        let historical = self.active && offset_before < self.startup_len;
        if offset_before >= self.startup_len {
            self.active = false;
        }
        historical
    }
}

/// 启动历史追读期间纯内存推进草稿状态，严格不写 SQLite、不发 AI 请求、不向前端广播。
pub(crate) fn observe_historical_draft_batch(
    draft: &mut DraftTracker,
    draft_live: &DraftLiveService,
    batch: &PollBatch,
    in_match_after_chunk: bool,
) {
    if batch.restarted {
        draft.reset();
        draft_live.clear_silent();
    }
    for line in &batch.lines {
        for event in draft.replay_line_in_memory(line) {
            draft_live.observe_historical_event(&event);
        }
    }
    if in_match_after_chunk {
        draft.clear_active_session();
        draft_live.clear_silent();
    }
}

/// 历史追读首次切换到实时 EOF 时，若仍停留在未完成选牌界面则激活 live 轮抓（先于本轮实时行）。
pub(crate) fn finalize_historical_draft_if_needed(
    was_historical: &mut bool,
    restarted: bool,
    in_match: bool,
    draft: &mut DraftTracker,
    draft_live: &DraftLiveService,
) -> Option<DraftLiveSnapshot> {
    if !*was_historical {
        return None;
    }
    *was_historical = false;
    draft_live.set_replaying_history(false);
    if restarted || in_match {
        draft.reset();
        draft_live.clear_silent();
        return None;
    }
    draft_live.activate_resumed_snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    use crate::db::Database;
    use crate::log_parser::watcher::PollBatch;
    use crate::models_prefs::AppPreferences;
    use crate::overlay::manager::store_app_preferences;
    use crate::services::match_service::build_match_record;
    use crate::services::replay_archive::ReplayArchive;
    use crate::services::replay_service::ReplayEngine;

    #[test]
    fn gate_keeps_history_until_startup_length_is_consumed() {
        let mut gate = HistoryGate::new(1000);
        assert!(gate.observe(0, false), "first chunk is historical");
        assert!(gate.observe(900, false), "chunk starting inside history is historical");
        assert!(!gate.observe(1000, false), "chunk starting at EOF is live");
        assert!(!gate.observe(2000, false), "gate stays closed");
        let mut restarted = HistoryGate::new(1000);
        assert!(!restarted.observe(0, true), "restart ends history immediately");
        assert!(!restarted.observe(0, false), "restarted gate stays live");
    }

    fn room_line(match_id: &str) -> String {
        format!(
            r#"[UnityCrossThreadLogger]{{"matchGameRoomStateChangedEvent":{{"gameRoomInfo":{{"stateType":"MatchGameRoomStateType_Playing","gameRoomConfig":{{"matchId":"{match_id}","reservedPlayers":[{{"playerName":"Me","systemSeatId":1,"teamId":1,"eventId":"Traditional_Ladder"}},{{"playerName":"Opp","systemSeatId":2,"teamId":2,"eventId":"Traditional_Ladder"}}]}}}}}}}}"#
        )
    }

    fn connect_line() -> String {
        r#"[UnityCrossThreadLogger]{"greToClientEvent":{"greToClientMessages":[{"type":"GREMessageType_ConnectResp","systemSeatIds":[1],"connectResp":{"deckMessage":{"deckCards":[98501,98501,98501],"sideboardCards":[],"commanderCards":[]}}}]}}"#.to_string()
    }

    fn game_over_line() -> String {
        r#"[UnityCrossThreadLogger]{"greToClientEvent":{"greToClientMessages":[{"systemSeatIds":[1],"gameStateMessage":{"turnInfo":{"turnNumber":3,"activePlayer":1},"zones":[],"gameObjects":[],"gameInfo":{"stage":"GameStage_GameOver","matchState":"MatchState_MatchComplete","results":[{"scope":"MatchScope_Match","winningTeamId":1}]}}}]}}"#.to_string()
    }

    fn padding_line(bytes: usize) -> String {
        format!("[UnityCrossThreadLogger]{}", "p".repeat(bytes))
    }

    fn batch(lines: Vec<String>) -> PollBatch {
        PollBatch {
            lines,
            restarted: false,
            dropped_lines: 0,
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("history-gate-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create archive temp dir");
        dir
    }

    /// Issue #87 回归：>1 MiB 分块历史（2 场旧完赛）+ 尾部新对局，只允许新对局归档一次。
    #[test]
    fn historical_chunks_do_not_archive_old_matches() {
        let db = Arc::new(Database::open_in_memory().expect("in-memory db"));
        let archive_dir = temp_dir("archive");
        let prefs = AppPreferences {
            replay_auto_archive: true,
            replay_archive_dir: Some(archive_dir.to_string_lossy().into_owned()),
            ..AppPreferences::default()
        };
        store_app_preferences(&db, &prefs).expect("store prefs");
        let mut archive = ReplayArchive::new(Arc::clone(&db), archive_dir.clone());
        let mut pump = ReplayEngine::new();

        let mut history: Vec<String> = Vec::new();
        for (index, match_id) in [["old-a", "old-b"], ["old-c", "old-d"]].iter().enumerate() {
            history.push(room_line(match_id[0]));
            history.push(connect_line());
            history.push(game_over_line());
            history.push(padding_line(300_000));
            history.push(room_line(match_id[1]));
            history.push(connect_line());
            history.push(game_over_line());
            history.push(padding_line(300_000));
            history.push(padding_line(300_000 + index));
        }
        let history_len: u64 = history.iter().map(|line| line.len() as u64 + 1).sum();
        assert!(history_len > 1024 * 1024, "history must exceed one 1 MiB chunk");

        let mut gate = HistoryGate::new(history_len);
        let chunk_len = 400_000usize;
        let mut offset_before = 0u64;
        let mut index = 0usize;
        while index < history.len() {
            let mut chunk: Vec<String> = Vec::new();
            let mut bytes = 0usize;
            while index < history.len() && (bytes < chunk_len || chunk.is_empty()) {
                bytes += history[index].len() + 1;
                chunk.push(history[index].clone());
                index += 1;
            }
            let historical = gate.observe(offset_before, false);
            let event_batch = batch(chunk);
            let outcome = pump.ingest(&event_batch);
            if !historical {
                archive.observe_outcome(&event_batch, &outcome);
            }
            for completed in &outcome.completed {
                if !historical {
                    archive.archive_completed(completed).expect("archive");
                    assert!(build_match_record(&db, completed, None).is_some());
                }
            }
            offset_before += bytes as u64;
        }

        // 启动历史消费完毕后，新开一局并正常归档。
        let live = batch(vec![room_line("live-match"), connect_line(), game_over_line()]);
        let live_outcome = pump.ingest(&live);
        assert!(!gate.observe(history_len, false), "post-startup batch is live");
        archive.observe_outcome(&live, &live_outcome);
        for completed in &live_outcome.completed {
            archive.archive_completed(completed).expect("archive live match");
        }

        let logs: Vec<std::path::PathBuf> = fs::read_dir(&archive_dir)
            .expect("read archive dir")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
            .collect();
        assert_eq!(logs.len(), 1, "only the live match may be archived");
        let archived = fs::read_to_string(&logs[0]).expect("read archive");
        assert!(archived.contains("live-match"));
        for stale in ["old-a", "old-b", "old-c", "old-d"] {
        assert!(!archived.contains(stale), "historical match {stale} leaked into archive");
        }
        let _ = fs::remove_dir_all(&archive_dir);
    }

    fn courses_lines(course_id: &str) -> Vec<String> {
        vec![
            "<== EventGetCoursesV2(00000000-0000-4000-8000-000000000001)".to_string(),
            format!(
                r#"{{"Courses":[{{"CourseId":"{course_id}","InternalEventName":"QuickDraft_TRK_20261208","CurrentModule":"BotDraft"}}]}}"#
            ),
        ]
    }

    fn status_lines(pack: u32, pick: u32, cards: &[&str], picked: &[&str]) -> Vec<String> {
        let cards_json = serde_json::to_string(cards).unwrap();
        let picked_json = serde_json::to_string(picked).unwrap();
        let inner = format!(
            r#"{{"Result":"Success","EventName":"QuickDraft_TRK_20261208","DraftStatus":"PickNext","PackNumber":{pack},"PickNumber":{pick},"DraftPack":{cards_json},"PickedCards":{picked_json}}}"#
        );
        vec![
            "<== BotDraftDraftStatus(00000000-0000-4000-8000-000000000002)".to_string(),
            serde_json::json!({
                "CurrentModule": "BotDraft",
                "Payload": inner,
            })
            .to_string(),
        ]
    }

    #[test]
    fn historical_uncompleted_draft_activates_on_live_transition_and_persists_next_pick() {
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let course_id = "00000000-0000-4000-8000-000000000077";
        let mut tracker = DraftTracker::new(Arc::clone(&db));
        let draft_live = DraftLiveService::new(Arc::clone(&db));

        let mut lines = courses_lines(course_id);
        lines.push(
            r#"[UnityCrossThreadLogger]Client.SceneChange {"fromSceneName":"EventLanding","toSceneName":"Draft","initiator":"System","context":"BotDraft"}"#
                .to_string(),
        );
        lines.extend(status_lines(0, 0, &["106688", "106613"], &[]));

        let mut was_historical = true;
        observe_historical_draft_batch(&mut tracker, &draft_live, &batch(lines), false);

        // Historical phase must never write SQLite.
        assert!(crate::db::draft_repo::get_session(&db, course_id)
            .expect("query")
            .is_none());

        // First live poll activates the surviving draft before live lines arrive.
        let promoted = finalize_historical_draft_if_needed(
            &mut was_historical,
            false,
            false,
            &mut tracker,
            &draft_live,
        )
        .expect("resumed snapshot");
        assert!(promoted.active);
        assert_eq!(promoted.pack_candidates.len(), 2);
        assert!(!was_historical);

        // Next live pick persists both session (lazily) and pick 1 under real CourseId.
        let pick_line = r#"[UnityCrossThreadLogger]==> BotDraftDraftPick {"id":"00000000-0000-4000-8000-000000000003","request":"{\"EventName\":\"QuickDraft_TRK_20261208\",\"PickInfo\":{\"EventName\":\"QuickDraft_TRK_20261208\",\"CardIds\":[\"106613\"],\"PackNumber\":0,\"PickNumber\":0}}"}"#;
        let events = tracker.ingest_line_events(pick_line, 1_797_000_000).expect("pick");
        assert_eq!(events.len(), 1);
        let session = crate::db::draft_repo::get_session(&db, course_id)
            .expect("query")
            .expect("lazy session persisted on live pick");
        assert_eq!(session.event_name, "QuickDraft_TRK_20261208");
        let picks = crate::db::draft_repo::picks_for_draft(&db, course_id).expect("picks");
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].picked_arena_id, 106613);
    }

    #[test]
    fn historical_home_exit_completed_and_restarted_drafts_do_not_activate() {
        let db = Arc::new(Database::open_in_memory().expect("db"));
        // Case 1: User exited Draft -> Home before EOF.
        {
            let mut tracker = DraftTracker::new(Arc::clone(&db));
            let draft_live = DraftLiveService::new(Arc::clone(&db));
            let mut lines = courses_lines("00000000-0000-4000-8000-000000000081");
            lines.extend(status_lines(0, 0, &["106688"], &[]));
            lines.push(
                r#"[UnityCrossThreadLogger]Client.SceneChange {"fromSceneName":"Draft","toSceneName":"Home","initiator":"System","context":"Landing"}"#
                    .to_string(),
            );
            let mut was_historical = true;
            observe_historical_draft_batch(&mut tracker, &draft_live, &batch(lines), false);
            assert!(finalize_historical_draft_if_needed(
                &mut was_historical,
                false,
                false,
                &mut tracker,
                &draft_live,
            )
            .is_none());
        }
        // Case 2: Draft completed in history.
        {
            let mut tracker = DraftTracker::new(Arc::clone(&db));
            let draft_live = DraftLiveService::new(Arc::clone(&db));
            let mut lines = courses_lines("00000000-0000-4000-8000-000000000082");
            lines.extend(status_lines(0, 0, &["106688"], &[]));
            lines.push("<== BotDraftDraftPick(00000000-0000-4000-8000-000000000004)".to_string());
            lines.push(
                r#"{"CurrentModule":"DeckSelect","Payload":"{\"Result\":\"Success\",\"DraftStatus\":\"Completed\",\"PackNumber\":2,\"PickNumber\":13,\"DraftPack\":[],\"PickedCards\":[\"106688\"]}"}"#
                    .to_string(),
            );
            let mut was_historical = true;
            observe_historical_draft_batch(&mut tracker, &draft_live, &batch(lines), false);
            assert!(finalize_historical_draft_if_needed(
                &mut was_historical,
                false,
                false,
                &mut tracker,
                &draft_live,
            )
            .is_none());
        }
        // Case 3: Log truncated/restarted at transition tick clears buffered history draft.
        {
            let mut tracker = DraftTracker::new(Arc::clone(&db));
            let draft_live = DraftLiveService::new(Arc::clone(&db));
            let mut lines = courses_lines("00000000-0000-4000-8000-000000000083");
            lines.extend(status_lines(0, 0, &["106688"], &[]));
            let mut was_historical = true;
            observe_historical_draft_batch(&mut tracker, &draft_live, &batch(lines), false);
            assert!(finalize_historical_draft_if_needed(
                &mut was_historical,
                true,
                false,
                &mut tracker,
                &draft_live,
            )
            .is_none());
        }
    }

    #[test]
    fn multi_chunk_historical_draft_ending_completed_never_exposes_snapshot() {
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let mut tracker = DraftTracker::new(Arc::clone(&db));
        let draft_live = DraftLiveService::new(Arc::clone(&db));
        draft_live.set_replaying_history(true);
        let mut was_historical = true;

        let mut chunk1 = courses_lines("00000000-0000-4000-8000-000000000099");
        chunk1.extend(status_lines(0, 0, &["106688", "106613"], &[]));
        observe_historical_draft_batch(&mut tracker, &draft_live, &batch(chunk1), false);
        assert!(
            draft_live.snapshot().is_none(),
            "chunk 1 historical P1P1 must not leak to early get_live_draft_snapshot"
        );

        let chunk2 = vec![
            "<== BotDraftDraftPick(00000000-0000-4000-8000-000000000005)".to_string(),
            r#"{"CurrentModule":"DeckSelect","Payload":"{\"Result\":\"Success\",\"DraftStatus\":\"Completed\",\"PackNumber\":2,\"PickNumber\":13,\"DraftPack\":[],\"PickedCards\":[\"106688\"]}"}"#
                .to_string(),
        ];
        observe_historical_draft_batch(&mut tracker, &draft_live, &batch(chunk2), false);
        assert!(draft_live.snapshot().is_none());

        assert!(finalize_historical_draft_if_needed(
            &mut was_historical,
            false,
            false,
            &mut tracker,
            &draft_live,
        )
        .is_none());
        assert!(!was_historical);
        assert!(draft_live.snapshot().is_none());
    }
}
