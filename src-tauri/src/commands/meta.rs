//! Phase 4B-1 Meta snapshot IPC commands (status / explicit refresh / custom URL).

use tauri::State;

use crate::engine::meta_types::{MetaSnapshotStatus, MetaSnapshotSyncResult};
use crate::error::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn get_meta_snapshot_status(
    state: State<'_, AppState>,
) -> Result<MetaSnapshotStatus, AppError> {
    state.meta_snapshot.status()
}

#[tauri::command]
pub async fn sync_meta_snapshot(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<MetaSnapshotSyncResult, AppError> {
    // Explicit DevTools refresh: never respects the 24h silent-check interval or
    // the failure throttle. `force` only bypasses the per-format generatedAt check.
    let result = state
        .meta_snapshot
        .sync_now(force.unwrap_or(false))
        .await?;
    // 4B-2：新快照落地后，威胁引擎的构筑上下文必须重新解析。
    state.threat_service.invalidate();
    // Immediate refresh so an in-match manual update is visible before the next
    // Player.log GRE event arrives.
    state.match_service.broadcast_now();
    Ok(result)
}

/// 4B-2：同局手动锁定/解锁构筑原型候选；`None` 恢复自动 Top-1。
#[tauri::command]
pub fn set_selected_archetype(
    state: State<'_, AppState>,
    archetype_id: Option<String>,
) -> Result<(), AppError> {
    state.threat_service.set_selected_archetype(archetype_id);
    // The overlay must switch to the newly selected archetype's threat list
    // immediately; otherwise it waits for the next GRE event.
    state.match_service.broadcast_now();
    Ok(())
}

#[tauri::command]
pub async fn set_meta_snapshot_url(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<MetaSnapshotStatus, AppError> {
    state.meta_snapshot.set_custom_url(url)
}
