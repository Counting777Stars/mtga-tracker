use tauri::{AppHandle, Emitter, State};

use crate::error::AppError;
use crate::models::{AppPreferences, OverlayAppearance};
use crate::overlay::appearance::{load_overlay_appearance, store_overlay_appearance};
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

#[tauri::command]
pub async fn get_overlay_appearance(
    state: State<'_, AppState>,
) -> Result<OverlayAppearance, AppError> {
    load_overlay_appearance(&state.db)
}

#[tauri::command]
pub async fn save_overlay_appearance(
    app: AppHandle,
    state: State<'_, AppState>,
    appearance: OverlayAppearance,
) -> Result<OverlayAppearance, AppError> {
    let saved = store_overlay_appearance(&state.db, &appearance)?;
    let _ = app.emit("app:appearance_changed", saved.clone());
    Ok(saved)
}
