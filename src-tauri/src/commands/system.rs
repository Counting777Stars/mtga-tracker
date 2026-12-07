use crate::config::run_health_check_sync;
use crate::error::AppError;
use crate::models::HealthCheckStatus;

#[tauri::command]
pub async fn run_health_check() -> Result<HealthCheckStatus, AppError> {
    Ok(run_health_check_sync(None, None))
}
