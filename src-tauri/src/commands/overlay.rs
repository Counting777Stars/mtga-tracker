use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::AppError;
use crate::models::{
    DraftGridCalibration, InteractiveHotzone, ManualOpenManaPayload, MockControlEvent,
    OverlayLayoutConfig,
};
use crate::overlay::autoshow::{
    decide_auto_show, mark_autoshowed, was_autoshowed, AutoShowDecision,
};
use crate::overlay::manager::{
    apply_edit_mode_and_notify, hide_overlay_and_reset, load_app_preferences,
    load_draft_calibration,
    load_overlay_layout, overlay_hwnd_as_isize, sanitize_hotzones, show_and_align_overlay,
    store_draft_calibration, store_overlay_layout, store_overlay_layout_preserving_follow_focus,
    MtgaFocusState,
};
use crate::overlay::poll_loop::{classify_mtga_focus, is_app_window_foreground};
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
    crate::tray_menu::refresh(&app);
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

/// Issue #131 PR-2 / #234: one-shot client-area capture + draft grid detection on a blocking worker.
#[tauri::command]
pub async fn detect_draft_grid(
    pack_count: Option<u32>,
    preferred_mode: Option<String>,
) -> Result<Option<crate::overlay::draft_grid_detector::DetectedDraftGrid>, AppError> {
    tokio::task::spawn_blocking(move || {
        let Some((frame, phys_w, phys_h)) = crate::overlay::win32::capture_mtga_client_gray(1024)
        else {
            return None;
        };
        crate::overlay::draft_grid_detector::detect_draft_grid_with_pack(
            &frame,
            phys_w,
            phys_h,
            pack_count.map(|v| v as usize),
            preferred_mode.as_deref(),
        )
    })
    .await
    .map_err(|err| AppError::io(format!("draft grid detect join failed: {err}")))
}

/// Issue #221: on-demand in-memory artwork matching for tied draft pack slots.
#[tauri::command]
pub async fn match_draft_pack_slots(
    app: AppHandle,
    state: State<'_, AppState>,
    request: crate::services::draft_artwork_service::DraftSlotMatchRequest,
) -> Result<crate::services::draft_artwork_service::DraftSlotMatchResult, AppError> {
    let overlay_hwnd = app
        .get_webview_window("overlay")
        .map(|window| overlay_hwnd_as_isize(&window))
        .unwrap_or(0);
    let dashboard_hwnd = app
        .get_webview_window("dashboard")
        .map(|window| overlay_hwnd_as_isize(&window))
        .unwrap_or(0);
    crate::services::draft_artwork_service::run_match_draft_pack_slots(
        std::sync::Arc::clone(&state.draft_live),
        std::sync::Arc::clone(&state.sync_service),
        std::sync::Arc::clone(&state.overlay_platform),
        overlay_hwnd,
        dashboard_hwnd,
        request,
        Some(app),
    )
    .await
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

/// Phase 5C-2：Dashboard 的「显示悬浮牌组」开关；不改变其他布局字段。
#[tauri::command]
pub async fn set_limited_deck_panel_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<OverlayLayoutConfig, AppError> {
    let mut layout = load_overlay_layout(&state.db)?;
    layout.limited_deck_panel.visible = visible;
    let saved = store_overlay_layout_preserving_follow_focus(&state.db, &layout)?;
    let _ = app.emit("overlay:layout_saved", saved.clone());
    Ok(saved)
}

/// Issue #65 PR-B：新对局单次自动唤醒。
///
/// 仅当 `autoShowOnMatch` 开启、非编辑态、当前隐藏、前台属于 MTGA/本应用时执行一次；
/// 成功后记录 match_id，本局内用户再手动隐藏不会再次弹出。
#[tauri::command]
pub fn request_overlay_match_autoshow(
    app: AppHandle,
    state: State<'_, AppState>,
    match_id: String,
) -> Result<bool, AppError> {
    let match_id = match_id.trim().to_string();
    if match_id.is_empty() || was_autoshowed(&match_id) {
        return Ok(false);
    }
    let prefs = load_app_preferences(&state.db)?;
    let Some(overlay) = app.get_webview_window("overlay") else {
        return Ok(false);
    };
    let visible = overlay.is_visible().unwrap_or(false);
    let overlay_hwnd = overlay_hwnd_as_isize(&overlay);
    let dashboard_hwnd = app
        .get_webview_window("dashboard")
        .map(|window| overlay_hwnd_as_isize(&window))
        .unwrap_or(0);
    let app_foreground = is_app_window_foreground(
        state.overlay_platform.foreground_window(),
        overlay_hwnd,
        dashboard_hwnd,
    );
    let mtga = state.overlay_platform.find_mtga_window_metrics();
    let mtga_focused = matches!(
        classify_mtga_focus(mtga.as_ref(), app_foreground),
        MtgaFocusState::VisibleFocused
    );
    let decision = decide_auto_show(
        prefs.auto_show_on_match,
        state.overlay_controller.user_manually_hidden(),
        state.overlay_controller.is_edit_mode(),
        visible,
        app_foreground || mtga_focused,
        false,
    );
    match decision {
        AutoShowDecision::Skip => Ok(false),
        AutoShowDecision::Show { clear_manual_hide } => {
            if clear_manual_hide {
                state.overlay_controller.set_user_manually_hidden(false);
            }
            show_and_align_overlay(
                &app,
                &overlay,
                &state.overlay_controller,
                state.overlay_platform.as_ref(),
            )?;
            mark_autoshowed(&match_id);
            crate::tray_menu::refresh(&app);
            Ok(true)
        }
    }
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
    crate::tray_menu::refresh(&app);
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
    crate::tray_menu::refresh(&app);
    if let Some(page) = page {
        // Phase 3d-3：overlay 编辑态「打开外观设置」→ Dashboard 切到指定导航页。
        let _ = app.emit("app:navigate", page);
    }
    Ok(())
}
