//! Issue #82 PR 82-1：脱敏单局原始日志自动归档（不写正式 DB）。
//!
//! - 仅保留对局相关白名单行（room + GRE）；
//! - 剥离账号/展示名/邮箱/本地路径等敏感字段；
//! - 单局内存缓冲上限 8MB，仅在 MatchCompleted 写盘；
//! - 按最大场数/总容量 FIFO 清理。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use regex::Regex;
use serde::Serialize;
use tracing::warn;

use crate::db::Database;
use crate::engine::CompletedMatch;
use crate::error::AppError;
use crate::log_parser::watcher::PollBatch;
use crate::overlay::manager::load_app_preferences;

use super::replay_service::IngestOutcome;

const MAX_MATCH_BUFFER_BYTES: usize = 8 * 1024 * 1024;
/// 异常偏好值（0）不得让刚写入的归档在 `prune_archive` 里被立刻清掉。
const MIN_ARCHIVE_MATCHES: usize = 1;
const MIN_ARCHIVE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReplayMeta<'a> {
    event_name: &'a str,
    format_category: &'a str,
    result: &'a str,
    turns: i32,
    created_at: i64,
    bytes: usize,
}

pub struct ReplayArchive {
    db: Arc<Database>,
    default_dir: PathBuf,
    match_id: Option<String>,
    buffer: Vec<String>,
    buffer_bytes: usize,
}

impl ReplayArchive {
    pub fn new(db: Arc<Database>, default_dir: PathBuf) -> Self {
        Self {
            db,
            default_dir,
            match_id: None,
            buffer: Vec::new(),
            buffer_bytes: 0,
        }
    }

    pub fn reset(&mut self) {
        self.match_id = None;
        self.buffer.clear();
        self.buffer_bytes = 0;
    }

    /// 每批日志：匹配当前对局时累积白名单行；match_id 变化则重置缓冲。
    pub fn observe_batch(&mut self, batch: &PollBatch, current_match: Option<&str>) {
        let Some(current) = current_match else {
            return;
        };
        if self.match_id.as_deref() != Some(current) {
            self.reset();
            self.match_id = Some(current.to_string());
        }
        for line in &batch.lines {
            if !is_replay_line(line) {
                continue;
            }
            if self.buffer_bytes + line.len() > MAX_MATCH_BUFFER_BYTES {
                warn!("replay archive buffer limit reached; truncating match log");
                break;
            }
            self.buffer_bytes += line.len() + 1;
            self.buffer.push(line.clone());
        }
    }

    /// Poll 批次的归档入口：重启先清缓冲，再按「本批归属的对局」累积白名单行。
    ///
    /// - `IngestOutcome.match_id` 在 `MatchCompleted` 时已被引擎清空，因此完赛批次必须回退用
    ///   `completed.last().match_id`，否则最后一批 GRE/`MatchCompleted` 行会被丢掉；
    /// - 同批既结束旧局又开出新局时，本批行归旧局（`completed` 优先），新局开局行丢失可接受
    ///   （下一批会重新累积），避免把新局行写进旧局的归档文件；
    /// - `restarted` 必须在 `observe_batch` **之前**清缓冲，否则重启批次里的新局开局行会被立即抹掉。
    pub fn observe_outcome(&mut self, batch: &PollBatch, outcome: &IngestOutcome) {
        if outcome.restarted {
            self.reset();
        }
        let owner = outcome
            .completed
            .last()
            .and_then(|completed| completed.match_id.as_deref())
            .or(outcome.match_id.as_deref());
        self.observe_batch(batch, owner);
    }

    /// 对局完成时调用：脱敏并写入默认/自定义目录，然后按 FIFO 清理。
    pub fn archive_completed(&mut self, completed: &CompletedMatch) -> Result<(), AppError> {
        let prefs = load_app_preferences(&self.db)?;
        if !prefs.replay_auto_archive || self.buffer.is_empty() {
            self.reset();
            return Ok(());
        }
        let dir = prefs
            .replay_archive_dir
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_dir.clone());
        fs::create_dir_all(&dir).map_err(|e| AppError::io(e.to_string()))?;

        let sanitized = self
            .buffer
            .iter()
            .map(|line| sanitize_line(line))
            .collect::<Vec<_>>()
            .join("\n");
        let stamp = chrono::Utc::now().timestamp_millis();
        let stem = format!("{stamp}-{}", sanitize_stem(&completed.event_name));
        let log_path = dir.join(format!("{stem}.log"));
        fs::write(&log_path, sanitized.as_bytes()).map_err(|e| AppError::io(e.to_string()))?;
        let meta = ReplayMeta {
            event_name: &completed.event_name,
            format_category: &completed.format_category,
            result: &completed.result,
            turns: completed.turns,
            created_at: stamp,
            bytes: sanitized.len(),
        };
        fs::write(
            dir.join(format!("{stem}.meta.json")),
            serde_json::to_vec(&meta).map_err(|e| AppError::db(e.to_string()))?,
        )
        .map_err(|e| AppError::io(e.to_string()))?;

        self.reset();
        prune_archive(&dir, prefs.replay_max_matches as usize, prefs.replay_max_bytes);
        Ok(())
    }
}

fn is_replay_line(line: &str) -> bool {
    line.contains("greToClientEvent")
        || line.contains("matchGameRoomStateChangedEvent")
        || line.contains("==> EventJoin")
        || line.contains("<== EventJoin")
}

fn sanitize_regexes() -> &'static (Regex, Regex, Regex) {
    static REGEXES: std::sync::OnceLock<(Regex, Regex, Regex)> = std::sync::OnceLock::new();
    REGEXES.get_or_init(|| {
        // 只剥账号/会话类字段；`matchId` / `systemSeatId` 是回放必需键，不能误伤。
        let fields = Regex::new(
            r#"(?i)"(accountId|userId|playerId|clientId|personaId|email|screenName|displayName|playerName|userName|sessionId|accessToken|token)"\s*:\s*"[^"]*""#,
        )
        .expect("replay redaction regex");
        let paths = Regex::new(r#"[A-Za-z]:\\[^"\s,}]+"#).expect("replay path regex");
        // 裸邮箱（不带字段名）也要脱敏：`foo@bar.com`。
        let emails = Regex::new(r#"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}"#)
            .expect("replay email regex");
        (fields, paths, emails)
    })
}

fn sanitize_line(line: &str) -> String {
    let (fields, paths, emails) = sanitize_regexes();
    let redacted = fields.replace_all(line, |caps: &regex::Captures| {
        format!("\"{}\":\"<redacted>\"", &caps[1])
    });
    let redacted = emails.replace_all(&redacted, "<redacted-email>");
    paths.replace_all(&redacted, "<redacted-path>").into_owned()
}

fn sanitize_stem(event: &str) -> String {
    let cleaned: String = event
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "match".to_string()
    } else {
        cleaned
    }
}

fn prune_archive(dir: &Path, max_matches: usize, max_bytes: u64) {
    // 用户可把偏好改成 0（或异常导入值）；下限钳制防止刚写入的归档被同一次清理删掉。
    let max_matches = max_matches.max(MIN_ARCHIVE_MATCHES);
    let max_bytes = max_bytes.max(MIN_ARCHIVE_BYTES);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<(PathBuf, u64, std::time::SystemTime)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            Some((path, meta.len(), meta.modified().ok()?))
        })
        .collect();
    logs.sort_by_key(|(_, _, modified)| *modified);
    let mut total: u64 = logs.iter().map(|(_, bytes, _)| *bytes).sum();
    let mut excess = logs.len().saturating_sub(max_matches);
    for (path, bytes, _) in &logs {
        if total <= max_bytes && excess == 0 {
            break;
        }
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(path.with_extension("meta.json"));
        total = total.saturating_sub(*bytes);
        excess = excess.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models_prefs::AppPreferences;
    use crate::overlay::manager::store_app_preferences;
    use crate::services::replay_service::ReplayEngine;
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    #[test]
    fn redacts_sensitive_fields_paths_and_bare_emails() {
        let line = concat!(
            r#"{"playerName":"Alice","accountId":"abc","userId":"acct-1","playerId":"p-1","#,
            r#""clientId":"c-1","personaId":"persona-1","accessToken":"pat-1","token":"tok-1","#,
            r#""email":"alice@example.com","note":"mail alice@example.com","#,
            r#""path":"C:\Users\Alice\Player.log","greToClientEvent":1}"#,
        );
        let cleaned = sanitize_line(line);
        for secret in [
            "Alice",
            "abc",
            "acct-1",
            "p-1",
            "c-1",
            "persona-1",
            "pat-1",
            "tok-1",
            "alice@example.com",
            r"C:\Users",
        ] {
            assert!(!cleaned.contains(secret), "未脱敏: {secret} / {cleaned}");
        }
        assert!(cleaned.contains("<redacted-email>"), "裸邮箱应被替换");
        assert!(cleaned.contains("<redacted-path>"), "Windows 路径应被替换");
        assert!(cleaned.contains("greToClientEvent"));
    }

    #[test]
    fn keeps_replay_critical_ids() {
        let line = r#"{"matchId":"m-1","systemSeatId":2,"transactionId":"00000000-0000-0000-0000-000000000000"}"#;
        let cleaned = sanitize_line(line);
        assert!(cleaned.contains(r#""matchId":"m-1""#), "matchId 是回放必需键");
        assert!(cleaned.contains(r#""systemSeatId":2"#), "systemSeatId 是回放必需键");
        assert!(cleaned.contains("00000000-0000-0000-0000-000000000000"));
    }

    #[test]
    fn whitelist_keeps_only_match_lines() {
        assert!(is_replay_line(r#"{"greToClientEvent":{}}"#));
        assert!(is_replay_line(r#"{"matchGameRoomStateChangedEvent":{}}"#));
        assert!(!is_replay_line("[UnityCrossThreadLogger]some unrelated line"));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("replay-archive-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create replay archive test dir");
        dir
    }

    fn archive_with_prefs(dir: &Path, max_matches: u32, max_bytes: u64) -> ReplayArchive {
        let db = Arc::new(Database::open_in_memory().expect("in-memory db"));
        let prefs = AppPreferences {
            replay_auto_archive: true,
            replay_archive_dir: Some(dir.to_string_lossy().into_owned()),
            replay_max_matches: max_matches,
            replay_max_bytes: max_bytes,
            ..AppPreferences::default()
        };
        store_app_preferences(&db, &prefs).expect("store app preferences");
        ReplayArchive::new(db, dir.to_path_buf())
    }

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
                                { "userId": "acct-123", "playerName": "Alice", "screenName": "alice#1", "systemSeatId": 1, "teamId": 1, "eventId": "Traditional_Ladder", "note": "mail alice@example.com at C:\\Users\\Alice\\Player.log" },
                                { "userId": "acct-456", "playerName": "Bob", "systemSeatId": 2, "teamId": 2, "eventId": "Traditional_Ladder" }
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
        let mut gsm = if game_over {
            json!({
                "turnInfo": { "turnNumber": turn, "activePlayer": 1 },
                "zones": [],
                "gameObjects": [],
            })
        } else {
            // 含手牌：验证归档保留 player_hand 所需的 ZoneType_Hand 数据。
            json!({
                "turnInfo": { "turnNumber": turn, "activePlayer": 1 },
                "zones": [
                    { "zoneId": 2, "type": "ZoneType_Hand", "ownerSeatId": 1, "objectInstanceIds": [5000] },
                    { "zoneId": 3, "type": "ZoneType_Hand", "ownerSeatId": 2, "objectInstanceIds": [6000, 6001] }
                ],
                "gameObjects": [
                    { "instanceId": 5000, "grpId": 98501, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                    { "instanceId": 6000, "grpId": 98502, "ownerSeatId": 2, "type": "GameObjectType_Card" },
                    { "instanceId": 6001, "grpId": 98503, "ownerSeatId": 2, "type": "GameObjectType_Card" }
                ],
            })
        };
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

    #[test]
    fn restart_reset_happens_before_buffering_new_match_lines() {
        let dir = temp_dir("restart-order");
        let mut archive = archive_with_prefs(&dir, 30, 50 * 1024 * 1024);
        let mut pump = ReplayEngine::new();

        let old = batch(vec![room_line("m-old"), connect_line()]);
        let old_outcome = pump.ingest(&old);
        archive.observe_outcome(&old, &old_outcome);
        assert_eq!(archive.match_id.as_deref(), Some("m-old"));

        let restarted = PollBatch {
            lines: vec![room_line("m-new"), connect_line()],
            restarted: true,
            dropped_lines: 0,
        };
        let outcome = pump.ingest(&restarted);
        assert!(outcome.restarted);
        archive.observe_outcome(&restarted, &outcome);

        assert_eq!(
            archive.match_id.as_deref(),
            Some("m-new"),
            "restart 批次应归属新局"
        );
        assert!(
            !archive.buffer.is_empty(),
            "restart 批次的新局开局行不能被随后的 reset 抹掉"
        );
        assert!(archive.buffer.iter().all(|line| !line.contains("m-old")));
    }

    #[test]
    fn archived_log_is_sanitized_and_replayable() {
        let dir = temp_dir("e2e");
        let mut archive = archive_with_prefs(&dir, 30, 50 * 1024 * 1024);
        let mut pump = ReplayEngine::new();

        let first = batch(vec![room_line("m-e2e"), connect_line(), gre_line(1, false)]);
        let first_outcome = pump.ingest(&first);
        assert_eq!(first_outcome.match_id.as_deref(), Some("m-e2e"));
        archive.observe_outcome(&first, &first_outcome);

        // 完赛批次：引擎已清空 match_id，归档必须回退 CompletedMatch.match_id 才能收下最后一批行。
        let finish = batch(vec![gre_line(3, true)]);
        let finish_outcome = pump.ingest(&finish);
        assert_eq!(
            finish_outcome.match_id, None,
            "完赛批次引擎会清空 current match id"
        );
        assert_eq!(finish_outcome.completed.len(), 1);
        archive.observe_outcome(&finish, &finish_outcome);
        for completed in &finish_outcome.completed {
            archive
                .archive_completed(completed)
                .expect("archive completed match");
        }

        let log_path = fs::read_dir(&dir)
            .expect("read archive dir")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
            .expect("archive log file");
        let archived = fs::read_to_string(&log_path).expect("read archive log");

        assert!(archived.contains("m-e2e"), "归档必须保留 matchId");
        assert!(
            archived.contains("MatchState_MatchComplete"),
            "归档必须包含完赛批次（P1 回归）"
        );
        assert!(
            archived.contains("ZoneType_Hand") && archived.contains("98501"),
            "含手牌的 GRE 数据必须保留在脱敏归档中"
        );
        for marker in ["<redacted>", "<redacted-path>", "<redacted-email>"] {
            assert!(archived.contains(marker), "缺少脱敏占位符: {marker}");
        }
        for secret in ["Alice", "Bob", "acct-123", "alice@example.com", r"C:\Users"] {
            assert!(!archived.contains(secret), "归档仍包含敏感值: {secret}");
        }

        let meta_path = log_path.with_extension("meta.json");
        let meta: serde_json::Value =
            serde_json::from_slice(&fs::read(&meta_path).expect("read meta")).expect("meta json");
        assert!(meta["bytes"].as_u64().unwrap_or_default() > 0);
        assert_eq!(meta["result"], "win");

        // 闭环：把脱敏后的归档重新喂给新引擎，必须复现到 MatchCompleted。
        let mut replay_pump = ReplayEngine::new();
        replay_pump.ingest(&PollBatch::default());
        let replayed = batch(
            archived
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>(),
        );
        let replay_outcome = replay_pump.ingest(&replayed);
        assert_eq!(
            replay_outcome.completed.len(),
            1,
            "脱敏归档必须可重放到完赛"
        );
        assert_eq!(
            replay_outcome.completed[0].match_id.as_deref(),
            Some("m-e2e")
        );
    }

    #[test]
    fn single_batch_match_is_archived() {
        // Neon P1 场景：整局（开局 + 完赛）落在同一批日志里，完赛批次的 match_id 已被清空。
        let dir = temp_dir("single-batch");
        let mut archive = archive_with_prefs(&dir, 30, 50 * 1024 * 1024);
        let mut pump = ReplayEngine::new();
        pump.ingest(&PollBatch::default()); // 历史回放批次，避免完赛被 initial_replay_done 丢弃

        let whole = batch(vec![
            room_line("m-fast"),
            connect_line(),
            gre_line(3, true),
        ]);
        let outcome = pump.ingest(&whole);
        assert_eq!(
            outcome.match_id, None,
            "单批完赛时 match_id 已清空，只能靠 completed 回退"
        );
        assert_eq!(outcome.completed.len(), 1);
        archive.observe_outcome(&whole, &outcome);
        for completed in &outcome.completed {
            archive
                .archive_completed(completed)
                .expect("archive single-batch match");
        }

        let log_path = fs::read_dir(&dir)
            .expect("read archive dir")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("log"))
            .expect("single-batch archive log");
        let archived = fs::read_to_string(&log_path).expect("read archive");
        assert!(archived.contains("m-fast"));
        assert!(archived.contains("MatchState_MatchComplete"));
    }

    #[test]
    fn prune_keeps_newest_when_limits_are_zero() {
        let dir = temp_dir("prune-clamp");
        let log_path = dir.join("keep.log");
        fs::write(&log_path, b"greToClientEvent").expect("write log");
        fs::write(dir.join("keep.meta.json"), b"{}").expect("write meta");

        prune_archive(&dir, 0, 0);

        assert!(log_path.exists(), "下限钳制必须保留最新归档");
        assert!(dir.join("keep.meta.json").exists());
    }
}
