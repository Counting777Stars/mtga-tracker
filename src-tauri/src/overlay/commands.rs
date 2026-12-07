use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::config::{run_health_check_sync, AppPaths};
use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::{
    AppPreferences, CardMeta, DbStats, DraftGridCalibration, HealthCheckStatus, InteractiveHotzone,
    ManualOpenManaPayload, MockControlEvent, OverlayLayoutConfig, SyncSummary,
};
use crate::overlay::manager::{
    apply_edit_mode_and_notify, hide_overlay_and_reset, load_app_preferences,
    load_draft_calibration, load_overlay_layout, sanitize_hotzones, show_and_align_overlay,
    store_app_preferences, store_draft_calibration, store_overlay_layout,
    store_overlay_layout_preserving_follow_focus, OverlayController,
};
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, OverlayPlatform};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub sync_service: Arc<CardSyncService>,
    pub overlay_platform: Arc<dyn OverlayPlatform>,
    pub overlay_controller: Arc<OverlayController>,
    pub inference_provider: Arc<dyn InferenceProvider>,
}

#[tauri::command]
pub async fn run_health_check() -> Result<HealthCheckStatus, AppError> {
    Ok(run_health_check_sync(None, None))
}

#[tauri::command]
pub async fn get_db_stats(state: State<'_, AppState>) -> Result<DbStats, AppError> {
    repo::get_db_stats(&state.db)
}

#[tauri::command]
pub async fn sync_local_and_mtgch(
    state: State<'_, AppState>,
    set_code: Option<String>,
) -> Result<SyncSummary, AppError> {
    state
        .sync_service
        .sync_local_and_mtgch(set_code.as_deref())
        .await
}

#[tauri::command]
pub async fn lookup_card(
    state: State<'_, AppState>,
    arena_id: i64,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
) -> Result<CardMeta, AppError> {
    let lang = preferred_lang.unwrap_or_else(|| "zh".to_string());
    let fetch = fetch_images.unwrap_or(true);
    state
        .sync_service
        .resolve_card(arena_id, &lang, fetch)
        .await
}

#[tauri::command]
pub async fn toggle_overlay_window(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: Option<bool>,
) -> Result<bool, AppError> {
    let window = app
        .get_webview_window("overlay")
        .ok_or_else(|| AppError::not_found("overlay window not registered"))?;
    let currently_visible = window
        .is_visible()
        .map_err(|e| AppError::io(e.to_string()))?;
    let next = visible.unwrap_or(!currently_visible);
    if next {
        show_and_align_overlay(
            &app,
            &window,
            &state.overlay_controller,
            state.overlay_platform.as_ref(),
        )?;
    } else {
        hide_overlay_and_reset(&app, &window, &state.overlay_controller, false)?;
    }
    Ok(next)
}

#[tauri::command]
pub async fn set_interactive_hotzones(
    state: State<'_, AppState>,
    zones: Vec<InteractiveHotzone>,
) -> Result<(), AppError> {
    let clean = sanitize_hotzones(zones)?;
    state.overlay_controller.set_hotzones(clean);
    Ok(())
}

#[tauri::command]
pub async fn set_manual_open_mana(
    state: State<'_, AppState>,
    mana_state: ManualOpenManaPayload,
) -> Result<ManualOpenManaPayload, AppError> {
    state
        .overlay_controller
        .set_manual_open_mana(mana_state.clone());
    Ok(mana_state)
}

#[tauri::command]
pub async fn get_draft_calibration(
    state: State<'_, AppState>,
) -> Result<DraftGridCalibration, AppError> {
    load_draft_calibration(&state.db)
}

#[tauri::command]
pub async fn save_draft_calibration(
    app: AppHandle,
    state: State<'_, AppState>,
    calibration: DraftGridCalibration,
) -> Result<DraftGridCalibration, AppError> {
    let saved = store_draft_calibration(&state.db, &calibration)?;
    let _ = app.emit("overlay:draft_calibration_saved", saved.clone());
    Ok(saved)
}

#[tauri::command]
pub async fn get_overlay_layout(
    state: State<'_, AppState>,
) -> Result<OverlayLayoutConfig, AppError> {
    load_overlay_layout(&state.db)
}

#[tauri::command]
pub async fn save_overlay_layout(
    app: AppHandle,
    state: State<'_, AppState>,
    layout: OverlayLayoutConfig,
) -> Result<OverlayLayoutConfig, AppError> {
    let saved = store_overlay_layout_preserving_follow_focus(&state.db, &layout)?;
    let _ = app.emit("overlay:layout_saved", saved.clone());
    Ok(saved)
}

#[tauri::command]
pub async fn set_overlay_follow_focus(
    app: AppHandle,
    state: State<'_, AppState>,
    follow_focus: bool,
) -> Result<OverlayLayoutConfig, AppError> {
    let mut layout = load_overlay_layout(&state.db)?;
    layout.follow_focus = follow_focus;
    let saved = store_overlay_layout(&state.db, &layout)?;
    let was_auto_hidden = state.overlay_controller.set_follow_focus(follow_focus);
    if !follow_focus && was_auto_hidden {
        if let Some(overlay) = app.get_webview_window("overlay") {
            let _ = show_and_align_overlay(
                &app,
                &overlay,
                &state.overlay_controller,
                state.overlay_platform.as_ref(),
            );
        }
    }
    let _ = app.emit("overlay:layout_saved", saved.clone());
    Ok(saved)
}

#[tauri::command]
pub async fn set_overlay_edit_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    is_edit_mode: bool,
) -> Result<bool, AppError> {
    apply_edit_mode_and_notify(
        &app,
        &state.overlay_controller,
        state.overlay_platform.as_ref(),
        is_edit_mode,
    );
    Ok(is_edit_mode)
}

#[tauri::command]
pub async fn dispatch_overlay_mock_control(
    app: AppHandle,
    state: State<'_, AppState>,
    event: MockControlEvent,
) -> Result<(), AppError> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        if !overlay.is_visible().unwrap_or(false) {
            show_and_align_overlay(
                &app,
                &overlay,
                &state.overlay_controller,
                state.overlay_platform.as_ref(),
            )?;
        }
        overlay
            .emit("overlay:mock_control", event)
            .map_err(|e| AppError::io(e.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn show_dashboard_window(app: AppHandle) -> Result<(), AppError> {
    let window = app
        .get_webview_window("dashboard")
        .ok_or_else(|| AppError::not_found("dashboard window not registered"))?;
    window.show().map_err(|e| AppError::io(e.to_string()))?;
    window
        .set_focus()
        .map_err(|e| AppError::io(e.to_string()))?;
    Ok(())
}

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
    let _ = app.emit("app:preferences_changed", saved.clone());
    Ok(saved)
}
