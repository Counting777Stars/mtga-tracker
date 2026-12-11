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
    state
        .meta_snapshot
        .sync_now(force.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn set_meta_snapshot_url(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<MetaSnapshotStatus, AppError> {
    state.meta_snapshot.set_custom_url(url)
}
