use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::AppError;
use crate::models::{
    DraftGridCalibration, InteractiveHotzone, ManualOpenManaPayload, MockControlEvent,
    OverlayLayoutConfig,
};
use crate::overlay::manager::{
    apply_edit_mode_and_notify, hide_overlay_and_reset, load_draft_calibration,
    load_overlay_layout, sanitize_hotzones, show_and_align_overlay, store_draft_calibration,
    store_overlay_layout, store_overlay_layout_preserving_follow_focus,
};
use crate::state::AppState;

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
        state.overlay_controller.set_user_manually_hidden(false);
        show_and_align_overlay(
            &app,
            &window,
            &state.overlay_controller,
            state.overlay_platform.as_ref(),
        )?;
    } else {
        state.overlay_controller.set_user_manually_hidden(true);
        hide_overlay_and_reset(
            &app,
            &window,
            &state.overlay_controller,
            state.overlay_platform.as_ref(),
            false,
        )?;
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
    // Single source of truth: `MatchService` also re-broadcasts one frame immediately.
    Ok(state.match_service.set_manual_open_mana(mana_state))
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
pub async fn show_dashboard_window(
    app: AppHandle,
    page: Option<String>,
) -> Result<(), AppError> {
    let window = app
        .get_webview_window("dashboard")
        .ok_or_else(|| AppError::not_found("dashboard window not registered"))?;
    window.show().map_err(|e| AppError::io(e.to_string()))?;
    window
        .set_focus()
        .map_err(|e| AppError::io(e.to_string()))?;
    if let Some(page) = page {
        // Phase 3d-3：overlay 编辑态「打开外观设置」→ Dashboard 切到指定导航页。
        let _ = app.emit("app:navigate", page);
    }
    Ok(())
}
