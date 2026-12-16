//! 导出文件目录与落盘命令（Issue #31 / Neon 方案定稿）。
//!
//! - 默认目录：`<系统 Downloads>/MTGA-Tracker`，不可用时回退 `AppPaths.app_data_dir/exports`；
//! - 自定义目录持久化在 `app_settings.export_dir`（JSON `Option<String>`，`null` = 跟随默认）；
//! - 所有路径操作收口在 Rust：前端不直接写盘；`open_export_dir` 只允许打开当前生效目录；
//! - 严禁硬编码盘符/用户名（AGENTS 红线 4）。

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, State};

use crate::db::repo;
use crate::error::AppError;
use crate::state::AppState;

pub const SETTINGS_KEY_EXPORT_DIR: &str = "export_dir";
const EXPORT_SUBDIR: &str = "MTGA-Tracker";
const FALLBACK_SUBDIR: &str = "exports";
const MAX_FILE_NAME_LEN: usize = 120;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportDirInfo {
    pub path: String,
    pub is_custom: bool,
    pub default_path: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedExportFile {
    pub path: String,
    pub dir: String,
    pub file_name: String,
    pub bytes: usize,
}

/// 默认导出目录：系统 Downloads 下的专属子目录；不可用则回退 AppData/exports。
fn default_export_dir(app: &AppHandle, state: &AppState) -> PathBuf {
    app.path()
        .download_dir()
        .map(|dir| dir.join(EXPORT_SUBDIR))
        .unwrap_or_else(|_| state.paths.app_data_dir.join(FALLBACK_SUBDIR))
}

fn parse_stored_option(raw: &str) -> Option<String> {
    serde_json::from_str::<Option<String>>(raw).ok().flatten()
}

fn load_custom_dir(db: &crate::db::Database) -> Result<Option<String>, AppError> {
    match repo::get_setting(db, SETTINGS_KEY_EXPORT_DIR)? {
        Some(raw) => Ok(parse_stored_option(&raw)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())),
        None => Ok(None),
    }
}

fn store_custom_dir(db: &crate::db::Database, dir: Option<&str>) -> Result<(), AppError> {
    let encoded = serde_json::to_string(&dir)
        .map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_EXPORT_DIR, &encoded)
}

/// 解析当前生效目录：返回 (生效目录, 是否自定义, 默认目录)。
fn resolve_export_dir(
    app: &AppHandle,
    state: &AppState,
) -> Result<(PathBuf, bool, PathBuf), AppError> {
    let default_dir = default_export_dir(app, state);
    match load_custom_dir(&state.db)? {
        Some(custom) => Ok((PathBuf::from(custom), true, default_dir)),
        None => Ok((default_dir.clone(), false, default_dir)),
    }
}

/// 清洗文件名：只保留安全 basename，拒绝路径穿越/非法字符，仅放行 `.json` 与 `.txt` 白名单。
pub fn sanitize_file_name(input: &str) -> String {
    let base = Path::new(input)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let mut cleaned = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    let mut name = if trimmed.is_empty() {
        "export.json".to_string()
    } else {
        trimmed
    };
    if name.len() > MAX_FILE_NAME_LEN {
        let mut end = MAX_FILE_NAME_LEN;
        while end > 0 && !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
    }
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".json") && !lower.ends_with(".txt") {
        name.push_str(".json");
    }
    name
}

/// 校验目录可创建/可写（写入临时探针后删除，不污染目录）。
fn ensure_dir_writable(dir: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(dir).map_err(|e| {
        AppError::io(format!("无法创建导出目录 {}: {e}", dir.display()))
    })?;
    let probe = dir.join(".mtga-tracker-write-probe");
    std::fs::write(&probe, b"probe")
        .map_err(|e| AppError::io(format!("导出目录不可写 {}: {e}", dir.display())))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

fn save_to_dir(dir: &Path, file_name: &str, content: &str) -> Result<SavedExportFile, AppError> {
    ensure_dir_writable(dir)?;
    let target = dir.join(file_name);
    std::fs::write(&target, content.as_bytes()).map_err(|e| {
        tracing::warn!(
            dir = %dir.display(),
            file = %file_name,
            error = %e,
            "export file write failed"
        );
        AppError::io(format!("导出文件写入失败 {}: {e}", target.display()))
    })?;
    Ok(SavedExportFile {
        path: target.to_string_lossy().to_string(),
        dir: dir.to_string_lossy().to_string(),
        file_name: file_name.to_string(),
        bytes: content.len(),
    })
}

/// 判断 candidate 是否位于 dir 内（两者都必须能 canonicalize）。
fn resolve_within_dir(dir: &Path, candidate: &Path) -> Option<PathBuf> {
    let dir_canon = dir.canonicalize().ok()?;
    let candidate_canon = candidate.canonicalize().ok()?;
    candidate_canon
        .starts_with(&dir_canon)
        .then_some(candidate_canon)
}

#[cfg(windows)]
pub(crate) fn open_in_explorer(target: &Path, select: bool) -> Result<(), AppError> {
    // canonicalize() 在 Windows 返回 `\\?\C:\...` 扩展前缀；explorer 不识别该前缀，
    // 传下去会静默打开「文档」而不是目标位置（Neon PR #32 P1）。
    let raw = target.to_string_lossy();
    let clean: &str = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut cmd = std::process::Command::new("explorer");
    if select {
        cmd.arg(format!("/select,{clean}"));
    } else {
        cmd.arg(clean);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| AppError::io(format!("无法打开资源管理器: {e}")))
}

#[cfg(not(windows))]
pub(crate) fn open_in_explorer(target: &Path, _select: bool) -> Result<(), AppError> {
    std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| AppError::io(format!("无法打开文件管理器: {e}")))
}

#[tauri::command]
pub async fn get_export_dir(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ExportDirInfo, AppError> {
    let (path, is_custom, default_dir) = resolve_export_dir(&app, &state)?;
    Ok(ExportDirInfo {
        path: path.to_string_lossy().to_string(),
        is_custom,
        default_path: default_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub async fn set_export_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: Option<String>,
) -> Result<ExportDirInfo, AppError> {
    match dir {
        None => store_custom_dir(&state.db, None)?,
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(AppError::invalid_input("导出目录不能为空"));
            }
            if trimmed.contains('\0') {
                return Err(AppError::invalid_input("导出目录包含非法字符"));
            }
            let target = PathBuf::from(trimmed);
            ensure_dir_writable(&target)?;
            store_custom_dir(&state.db, Some(trimmed))?;
        }
    }
    get_export_dir(app, state).await
}

#[tauri::command]
pub async fn save_export_file(
    app: AppHandle,
    state: State<'_, AppState>,
    filename: String,
    content: String,
) -> Result<SavedExportFile, AppError> {
    let (dir, _is_custom, _default_dir) = resolve_export_dir(&app, &state)?;
    let file_name = sanitize_file_name(&filename);
    let saved = save_to_dir(&dir, &file_name, &content)?;
    tracing::info!(
        path = %saved.path,
        bytes = saved.bytes,
        "devtools export saved"
    );
    Ok(saved)
}

#[tauri::command]
pub async fn open_export_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    select_file: Option<String>,
) -> Result<(), AppError> {
    let (dir, _is_custom, _default_dir) = resolve_export_dir(&app, &state)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::io(format!("导出目录不可用 {}: {e}", dir.display())))?;
    match select_file {
        Some(file) => {
            let candidate = PathBuf::from(file);
            let resolved = resolve_within_dir(&dir, &candidate)
                .ok_or_else(|| AppError::invalid_input("只能打开当前导出目录内的文件"))?;
            open_in_explorer(&resolved, true)
        }
        None => open_in_explorer(&dir, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export_tmp_root() -> PathBuf {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("tests");
        std::fs::create_dir_all(&root).expect("create target/tmp/tests");
        root
    }

    #[test]
    fn sanitize_strips_path_traversal_and_invalid_chars() {
        assert_eq!(sanitize_file_name("../../etc/passwd"), "passwd.json");
        assert_eq!(sanitize_file_name("a/b\\c:d*e?.json"), "c_d_e_.json");
        assert_eq!(sanitize_file_name("normal-name.json"), "normal-name.json");
        assert_eq!(sanitize_file_name("limited-deck.txt"), "limited-deck.txt");
        assert_eq!(sanitize_file_name("LIMITED-DECK.TXT"), "LIMITED-DECK.TXT");
        assert_eq!(sanitize_file_name("../../evil.txt"), "evil.txt");
        assert_eq!(sanitize_file_name("deck.exe"), "deck.exe.json");
        assert_eq!(sanitize_file_name(""), "export.json");
        assert_eq!(sanitize_file_name("...."), "export.json");
        assert_eq!(sanitize_file_name("no-ext"), "no-ext.json");
    }

    #[test]
    fn sanitize_enforces_length_limit() {
        let long = "x".repeat(300);
        let name = sanitize_file_name(&long);
        assert!(name.len() <= MAX_FILE_NAME_LEN + 5);
        assert!(name.ends_with(".json"));
    }

    #[test]
    fn save_to_dir_creates_directory_and_writes_file() {
        let dir = export_tmp_root().join(format!(
            "mtga-export-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let saved = save_to_dir(&dir, "unit-test.json", "{\"ok\":true}").expect("save");
        assert!(saved.path.ends_with("unit-test.json"));
        assert_eq!(saved.bytes, "{\"ok\":true}".len());
        let contents = std::fs::read_to_string(&saved.path).expect("read back");
        assert_eq!(contents, "{\"ok\":true}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_within_dir_rejects_outside_paths() {
        let root = export_tmp_root().join(format!(
            "mtga-export-within-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).expect("mkdir");
        let inside = root.join("a.json");
        std::fs::write(&inside, "x").expect("write");
        assert!(resolve_within_dir(&root, &inside).is_some());
        let outside = export_tmp_root().join(format!("mtga-export-outside-{}.json", std::process::id()));
        std::fs::write(&outside, "x").expect("write outside");
        assert!(resolve_within_dir(&root, &outside).is_none());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(outside);
    }
}
