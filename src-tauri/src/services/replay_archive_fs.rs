//! Issue #82 PR 82-2：归档目录文件系统访问（只读扫描 + 安全删除）。
//!
//! 从 `replay_session.rs` 拆出，使其专注于会话/线程/帧重建；本模块只做路径校验与目录读写。

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use tracing::warn;

use crate::error::AppError;
use crate::services::replay_types::{ArchiveMetaFile, ReplayArchiveEntry};

/// 外部日志导入上限（与 `preview_draft_log_replay` 保持同一安全口径）。
pub(crate) const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn read_log_lines(path: &Path) -> Result<Vec<String>, AppError> {
    let meta = fs::metadata(path).map_err(|err| AppError::io(err.to_string()))?;
    if meta.len() > MAX_IMPORT_BYTES {
        return Err(AppError::invalid_input(format!(
            "log file exceeds {MAX_IMPORT_BYTES} bytes"
        )));
    }
    let text = fs::read_to_string(path).map_err(|err| AppError::io(err.to_string()))?;
    Ok(text.lines().map(str::to_string).collect())
}

pub(crate) fn scan_archive_dir(dir: &Path) -> Result<Vec<ReplayArchiveEntry>, AppError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(AppError::io(err.to_string())),
    };
    let mut result = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("log") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let bytes = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let meta = read_meta(dir, stem);
        result.push(ReplayArchiveEntry {
            file_name: stem.to_string(),
            event_name: meta
                .as_ref()
                .map(|meta| meta.event_name.clone())
                .unwrap_or_else(|| stem.to_string()),
            format_category: meta
                .as_ref()
                .map(|meta| meta.format_category.clone())
                .unwrap_or_default(),
            result: meta
                .as_ref()
                .map(|meta| meta.result.clone())
                .unwrap_or_default(),
            turns: meta.as_ref().map(|meta| meta.turns).unwrap_or(0),
            created_at: meta.as_ref().map(|meta| meta.created_at).unwrap_or_else(|| {
                fs::metadata(&path)
                    .and_then(|file| file.modified())
                    .ok()
                    .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|elapsed| elapsed.as_millis() as i64)
                    .unwrap_or(0)
            }),
            bytes: meta.as_ref().and_then(|meta| meta.bytes).unwrap_or(bytes),
        });
    }
    result.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(result)
}

pub(crate) fn read_meta(dir: &Path, stem: &str) -> Option<ArchiveMetaFile> {
    let raw = fs::read_to_string(dir.join(format!("{stem}.meta.json"))).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(crate) fn validate_archive_stem(file_name: &str) -> Result<String, AppError> {
    let stem = file_name.trim();
    if stem.is_empty()
        || stem.contains('/')
        || stem.contains('\\')
        || stem.contains("..")
        || Path::new(stem).components().count() != 1
    {
        return Err(AppError::invalid_input("invalid replay archive file name"));
    }
    Ok(stem.to_string())
}

pub(crate) fn remove_quietly(path: &Path) {
    if let Err(err) = fs::remove_file(path) {
        if err.kind() != std::io::ErrorKind::NotFound {
            warn!(path = %path.display(), error = %err, "failed to remove replay archive file");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_archive_stem_is_rejected() {
        assert!(validate_archive_stem("1796-Traditional_Ladder").is_ok());
        assert!(validate_archive_stem("../secret").is_err());
        assert!(validate_archive_stem("a/b").is_err());
        assert!(validate_archive_stem("").is_err());
    }

    #[test]
    fn scan_archive_dir_sorts_newest_first_and_skips_other_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("replay-archive-fs-tests")
            .join(format!("scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(dir.join("new.log"), b"greToClientEvent").expect("write log");
        fs::write(
            dir.join("new.meta.json"),
            serde_json::json!({
                "eventName": "Traditional_Ladder",
                "formatCategory": "standard",
                "result": "win",
                "turns": 8,
                "createdAt": 200,
                "bytes": 16
            })
            .to_string(),
        )
        .expect("write meta");
        fs::write(dir.join("old.log"), b"greToClientEvent").expect("write log");
        fs::write(
            dir.join("old.meta.json"),
            serde_json::json!({
                "eventName": "Quick_Draft",
                "formatCategory": "limited",
                "result": "loss",
                "turns": 5,
                "createdAt": 100,
                "bytes": 16
            })
            .to_string(),
        )
        .expect("write meta");
        fs::write(dir.join("ignore.txt"), b"x").expect("write unrelated");

        let entries = scan_archive_dir(&dir).expect("scan");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file_name, "new");
        assert_eq!(entries[1].file_name, "old");
        assert_eq!(entries[0].result, "win");
        assert_eq!(entries[1].format_category, "limited");
        let _ = fs::remove_dir_all(&dir);
    }
}
