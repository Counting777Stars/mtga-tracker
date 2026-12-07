use crate::config::run_health_check_sync;
use crate::error::AppError;
use crate::models::HealthCheckStatus;

#[tauri::command]
pub async fn run_health_check() -> Result<HealthCheckStatus, AppError> {
    Ok(run_health_check_sync(None, None))
}

use std::sync::atomic::Ordering;

use tauri::{AppHandle, State};

use crate::state::AppState;

/// Explicit quit path (Q1): set the shutdown flag, then let Tauri exit cleanly.
#[tauri::command]
pub fn exit_app(app: AppHandle, state: State<'_, AppState>) {
    state.shutdown.store(true, Ordering::Release);
    app.exit(0);
}
