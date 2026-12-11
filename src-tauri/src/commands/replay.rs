//! Issue #82 PR 82-2：调试台历史对局回放 IPC 命令（薄包装，无业务逻辑）。
//!
//! 只做参数校验与 `AppState.replay_service` 转发；帧状态/线程归 `ReplayService` 所有。

use std::sync::Arc;

use tauri::State;

use crate::error::AppError;
use crate::services::replay_types::{
    ReplayArchiveOverview, ReplayArchiveSettings, ReplayControl, ReplayFrame, ReplayImportOverview,
    ReplayStartResult,
};
use crate::state::AppState;

use super::export::open_in_explorer;

#[tauri::command]
pub async fn replay_archive_overview(
    state: State<'_, AppState>,
) -> Result<ReplayArchiveOverview, AppError> {
    state.replay_service.archive_overview()
}

#[tauri::command]
pub async fn replay_delete_entry(
    state: State<'_, AppState>,
    file_name: String,
) -> Result<ReplayArchiveOverview, AppError> {
    state.replay_service.delete_entry(&file_name)
}

#[tauri::command]
pub async fn replay_clear_archive(
    state: State<'_, AppState>,
) -> Result<ReplayArchiveOverview, AppError> {
    state.replay_service.clear_archive()
}

#[tauri::command]
pub async fn replay_import_log(
    state: State<'_, AppState>,
    path: String,
) -> Result<ReplayImportOverview, AppError> {
    state.replay_service.import_log(&path)
}

#[tauri::command]
pub async fn replay_start_archive(
    state: State<'_, AppState>,
    file_name: String,
) -> Result<ReplayStartResult, AppError> {
    let service = Arc::clone(&state.replay_service);
    service.start_archive(&file_name)
}

#[tauri::command]
pub async fn replay_start_import(
    state: State<'_, AppState>,
    path: String,
    match_index: usize,
) -> Result<ReplayStartResult, AppError> {
    let service = Arc::clone(&state.replay_service);
    service.start_import(&path, match_index)
}

#[tauri::command]
pub async fn replay_play(state: State<'_, AppState>) -> Result<(), AppError> {
    let service = Arc::clone(&state.replay_service);
    service.play();
    Ok(())
}

#[tauri::command]
pub async fn replay_pause(state: State<'_, AppState>) -> Result<(), AppError> {
    state.replay_service.pause();
    Ok(())
}

#[tauri::command]
pub async fn replay_toggle_play(state: State<'_, AppState>) -> Result<(), AppError> {
    let service = Arc::clone(&state.replay_service);
    service.toggle_play();
    Ok(())
}

#[tauri::command]
pub async fn replay_step(state: State<'_, AppState>, delta: i32) -> Result<(), AppError> {
    state.replay_service.step(delta);
    Ok(())
}

#[tauri::command]
pub async fn replay_seek(state: State<'_, AppState>, index: usize) -> Result<(), AppError> {
    state.replay_service.seek(index);
    Ok(())
}

#[tauri::command]
pub async fn replay_set_speed(state: State<'_, AppState>, speed: f64) -> Result<(), AppError> {
    state.replay_service.set_speed(speed);
    Ok(())
}

#[tauri::command]
pub async fn replay_set_sync_overlay(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), AppError> {
    state.replay_service.set_sync_overlay(enabled);
    Ok(())
}

#[tauri::command]
pub async fn replay_stop(state: State<'_, AppState>) -> Result<(), AppError> {
    state.replay_service.stop();
    Ok(())
}

#[tauri::command]
pub async fn replay_control_state(
    state: State<'_, AppState>,
) -> Result<ReplayControl, AppError> {
    Ok(state.replay_service.control_payload())
}

#[tauri::command]
pub async fn replay_current_frame(
    state: State<'_, AppState>,
) -> Result<Option<ReplayFrame>, AppError> {
    Ok(state.replay_service.current_frame())
}

#[tauri::command]
pub async fn replay_get_settings(
    state: State<'_, AppState>,
) -> Result<ReplayArchiveSettings, AppError> {
    state.replay_service.settings()
}

#[tauri::command]
pub async fn replay_save_settings(
    state: State<'_, AppState>,
    settings: ReplayArchiveSettings,
) -> Result<ReplayArchiveSettings, AppError> {
    state.replay_service.save_settings(settings)
}

/// 打开归档目录（不存在则先创建）；路径来自后端，前端不传任意路径。
#[tauri::command]
pub async fn replay_open_archive_dir(state: State<'_, AppState>) -> Result<String, AppError> {
    let overview = state.replay_service.archive_overview()?;
    let dir = std::path::PathBuf::from(&overview.dir);
    std::fs::create_dir_all(&dir).map_err(|err| AppError::io(err.to_string()))?;
    open_in_explorer(&dir, false)?;
    Ok(overview.dir)
}
