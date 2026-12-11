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

const MAX_MATCH_BUFFER_BYTES: usize = 8 * 1024 * 1024;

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

fn sanitize_regexes() -> &'static (Regex, Regex) {
    static REGEXES: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    REGEXES.get_or_init(|| {
        let fields = Regex::new(
            r#"(?i)"(accountId|userId|email|screenName|displayName|playerName|userName|sessionId)"\s*:\s*"[^"]*""#,
        )
        .expect("replay redaction regex");
        let paths = Regex::new(r#"[A-Za-z]:\\[^"\s,}]+"#).expect("replay path regex");
        (fields, paths)
    })
}

fn sanitize_line(line: &str) -> String {
    let (fields, paths) = sanitize_regexes();
    let redacted = fields.replace_all(line, |caps: &regex::Captures| {
        format!("\"{}\":\"<redacted>\"", &caps[1])
    });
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

    #[test]
    fn redacts_sensitive_fields_and_windows_paths() {
        let line = r#"{"playerName":"Alice","accountId":"abc","path":"C:\Users\Alice\Player.log","greToClientEvent":1}"#;
        let cleaned = sanitize_line(line);
        assert!(!cleaned.contains("Alice"));
        assert!(!cleaned.contains(r"C:\Users"));
        assert!(cleaned.contains("greToClientEvent"));
    }

    #[test]
    fn whitelist_keeps_only_match_lines() {
        assert!(is_replay_line(r#"{"greToClientEvent":{}}"#));
        assert!(is_replay_line(r#"{"matchGameRoomStateChangedEvent":{}}"#));
        assert!(!is_replay_line("[UnityCrossThreadLogger]some unrelated line"));
    }
}
