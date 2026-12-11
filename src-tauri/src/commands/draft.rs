//! Issue #79：调试台“历史轮抓日志回放”只读诊断。
//!
//! 读取用户选择的本地 `Player.log`，在临时 `:memory:` SQLite 中跑真实 schema v2 +
//! `DraftTracker` 两次，返回脱敏摘要；**绝不写正式 DB、绝不返回原始日志行/UUID**。

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;

use crate::db::{draft_repo, Database};
use crate::error::AppError;
use crate::services::DraftTracker;
use crate::state::AppState;

const MAX_REPLAY_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplayPickSample {
    pub pack_number: i64,
    pub pick_number: i64,
    pub picked_arena_id: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySessionSummary {
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub pick_count: i64,
    pub pool_count: usize,
    pub sample_picks: Vec<DraftReplayPickSample>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySummary {
    pub sessions: Vec<DraftReplaySessionSummary>,
    pub idempotent_ok: bool,
    pub no_draft_sessions: bool,
    pub line_count: usize,
    pub official_session_count: i64,
    pub official_pick_count: i64,
}

fn replay_once(db: &Arc<Database>, path: &PathBuf) -> Result<(usize, HashMap<String, i64>), AppError> {
    let file = File::open(path).map_err(|e| AppError::io(e.to_string()))?;
    let mut tracker = DraftTracker::new(Arc::clone(db));
    let mut line_count = 0usize;
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| AppError::io(e.to_string()))?;
        tracker.ingest_line(&line, 0)?;
        line_count += 1;
    }
    let sessions = draft_repo::list_sessions(db)?;
    let mut counts = HashMap::new();
    for session in sessions {
        let picks = draft_repo::picks_for_draft(db, &session.draft_id)?;
        counts.insert(session.draft_id, picks.len() as i64);
    }
    Ok((line_count, counts))
}

/// `preview_draft_log_replay`：Dashboard 调试台调用；只读、临时 DB、脱敏摘要。
#[tauri::command]
pub async fn preview_draft_log_replay(
    state: State<'_, AppState>,
    path: String,
) -> Result<DraftReplaySummary, AppError> {
    let path = PathBuf::from(path);
    let metadata = std::fs::metadata(&path).map_err(|e| AppError::io(e.to_string()))?;
    if !metadata.is_file() {
        return Err(AppError::invalid_input("replay path must be a file"));
    }
    if metadata.len() > MAX_REPLAY_FILE_BYTES {
        return Err(AppError::invalid_input("replay file exceeds 64MB limit"));
    }

    let sandbox = Arc::new(Database::open_in_memory()?);
    let (line_count, first_counts) = replay_once(&sandbox, &path)?;

    let mut sessions = draft_repo::list_sessions(&sandbox)?;
    sessions.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let mut session_summaries = Vec::new();
    for session in &sessions {
        let picks = draft_repo::picks_for_draft(&sandbox, &session.draft_id)?;
        let pool_count = session
            .picked_pool_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
            .and_then(|value| value.as_array().map(Vec::len))
            .unwrap_or_default();
        let samples: Vec<DraftReplayPickSample> = [picks.first(), picks.last()]
            .into_iter()
            .flatten()
            .map(|pick| DraftReplayPickSample {
                pack_number: pick.pack_number,
                pick_number: pick.pick_number,
                picked_arena_id: pick.picked_arena_id,
            })
            .collect();
        session_summaries.push(DraftReplaySessionSummary {
            event_name: session.event_name.clone(),
            set_code: session.set_code.clone(),
            draft_type: session.draft_type.clone(),
            pick_count: picks.len() as i64,
            pool_count,
            sample_picks: samples,
        });
    }

    let (_, second_counts) = replay_once(&sandbox, &path)?;
    let idempotent_ok = first_counts == second_counts;

    let official_sessions = draft_repo::list_sessions(&state.db)?;
    let mut official_pick_count = 0i64;
    for session in &official_sessions {
        official_pick_count += draft_repo::picks_for_draft(&state.db, &session.draft_id)?.len() as i64;
    }

    Ok(DraftReplaySummary {
        no_draft_sessions: session_summaries.is_empty(),
        sessions: session_summaries,
        idempotent_ok,
        line_count,
        official_session_count: official_sessions.len() as i64,
        official_pick_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_replays_idempotently_in_sandbox() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/player_log_quickdraft_trk.log");
        let db = Arc::new(Database::open_in_memory().expect("sandbox db"));
        let (line_count, first) = replay_once(&db, &path).expect("first replay");
        let (_, second) = replay_once(&db, &path).expect("second replay");
        assert_eq!(line_count, 130);
        assert_eq!(first, second, "double replay must keep pick counts stable");
        assert!(first.values().any(|count| *count == 42));
    }
}
