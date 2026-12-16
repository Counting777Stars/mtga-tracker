use tauri::{AppHandle, Emitter, State};

use crate::error::AppError;
use crate::models::{AppPreferences, OverlayAppearance};
use crate::overlay::appearance::{load_overlay_appearance, store_overlay_appearance};
use crate::overlay::manager::{load_app_preferences, store_app_preferences};
use crate::state::AppState;

#[tauri::command]
pub async fn get_app_preferences(state: State<'_, AppState>) -> Result<AppPreferences, AppError> {
    let mut prefs = load_app_preferences(&state.db)?;
    prefs.developer_mode = false;
    Ok(prefs)
}

#[tauri::command]
pub async fn set_app_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    preferences: AppPreferences,
) -> Result<AppPreferences, AppError> {
    // Player IPC never grants debug access or overwrites an existing developer preference.
    let preferences = AppPreferences {
        locale: preferences.locale,
        preferred_art_lang: preferences.preferred_art_lang,
        show_overlay_on_start: preferences.show_overlay_on_start,
        auto_show_on_match: preferences.auto_show_on_match,
        ..load_app_preferences(&state.db)?
    };
    let mut saved = store_app_preferences(&state.db, &preferences)?;
    saved.developer_mode = false;
    state
        .overlay_controller
        .set_show_overlay_on_start(saved.show_overlay_on_start);
    state
        .tray_menu
        .set_zh(saved.locale.starts_with("zh"));
    crate::tray_menu::refresh(&app);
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
