//! Phase 5B-1: AI inference server configuration/status IPC.

use tauri::State;

use crate::error::AppError;
use crate::state::AppState;
use crate::sync::ai_client::{
    client_from_config, load_ai_server_config, offline_status, save_ai_server_config,
    AiServerConfig, AiServerStatus,
};

#[tauri::command]
pub fn get_ai_server_config(state: State<'_, AppState>) -> Result<AiServerConfig, AppError> {
    load_ai_server_config(&state.db)
}

#[tauri::command]
pub fn set_ai_server_config(
    state: State<'_, AppState>,
    url: String,
) -> Result<AiServerConfig, AppError> {
    save_ai_server_config(&state.db, &url)
}

#[tauri::command]
pub async fn check_ai_server_status(
    state: State<'_, AppState>,
) -> Result<AiServerStatus, AppError> {
    let config = load_ai_server_config(&state.db)?;
    let Some(client) = client_from_config(&config)? else {
        return Ok(offline_status());
    };
    Ok(client.check_status().await)
}

#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct ReloadStatus {
    revision: u64,
    phase: &'static str,
}

static RELOAD: std::sync::Mutex<ReloadStatus> = std::sync::Mutex::new(ReloadStatus {
    revision: 0,
    phase: "idle",
});

#[tauri::command]
pub fn model_reload_status() -> ReloadStatus {
    *RELOAD.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub async fn reload_ai_models(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<ReloadStatus, String> {
    use std::sync::Arc;
    use tauri::Emitter;
    {
        let mut status = RELOAD.lock().unwrap_or_else(|e| e.into_inner());
        if status.phase == "busy" {
            return Ok(*status);
        }
        status.revision += 1;
        status.phase = "busy";
        let _ = app.emit("draft:reload", *status);
    }
    let draft_live = Arc::clone(&state.draft_live);
    let result = draft_live.reload_current().await;
    let mut status = RELOAD.lock().unwrap_or_else(|e| e.into_inner());
    status.revision += 1;
    status.phase = result.err().unwrap_or("done");
    let _ = app.emit("draft:reload", *status);
    Ok(*status)
}
