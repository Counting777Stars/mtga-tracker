use tauri::{AppHandle, Emitter, State};

use crate::error::AppError;
use crate::models::AppPreferences;
use crate::overlay::manager::{load_app_preferences, store_app_preferences};
use crate::state::AppState;

#[tauri::command]
pub async fn get_app_preferences(state: State<'_, AppState>) -> Result<AppPreferences, AppError> {
    load_app_preferences(&state.db)
}

#[tauri::command]
pub async fn set_app_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    preferences: AppPreferences,
) -> Result<AppPreferences, AppError> {
    let saved = store_app_preferences(&state.db, &preferences)?;
    state
        .overlay_controller
        .set_show_overlay_on_start(saved.show_overlay_on_start);
    let _ = app.emit("app:preferences_changed", saved.clone());
    Ok(saved)
}
