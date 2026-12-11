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
    // The command is only used by the explicit DevTools button. It must ignore the
    // 24h silent-check interval and failure throttle; `force` (default true) also
    // bypasses the generatedAt comparison for a full re-fetch.
    state
        .meta_snapshot
        .sync_now(force.unwrap_or(true))
        .await
}

#[tauri::command]
pub async fn set_meta_snapshot_url(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<MetaSnapshotStatus, AppError> {
    state.meta_snapshot.set_custom_url(url)
}
