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
            assert!(
                !archived.contains(stale),
                "historical match {stale} leaked into archive"
            );
        }
        let _ = fs::remove_dir_all(&archive_dir);
    }
}
