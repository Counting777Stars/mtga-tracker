use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tracing::{debug, warn};

use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::{
    AppPreferences, CursorPosEvent, DraftGridCalibration, DraftLayoutParams, EditModeEvent,
    GameRectEvent, GameWindowMetrics, InteractiveHotzone, LogicalRect, ManualOpenManaPayload,
    OverlayLayoutConfig, PhysicalRect, VisibilityEvent,
};
use crate::traits::OverlayPlatform;

pub const SETTINGS_KEY_DRAFT_CALIBRATION: &str = "draft_grid_calibration";
pub const SETTINGS_KEY_OVERLAY_LAYOUT: &str = "overlay_layout_config";
pub const SETTINGS_KEY_APP_PREFERENCES: &str = "app_preferences";
pub const MAX_HOTZONES: usize = 16;
pub const MAX_HOTZONE_WIDTH: f64 = 420.0;
pub const MAX_HOTZONE_HEIGHT: f64 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MtgaFocusState {
    VisibleFocused,
    VisibleUnfocused,
    Minimized,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusVisibilityAction {
    NoChange,
    Show,
    HideAndMarkAutoHidden,
}

#[derive(Debug)]
struct OverlayRuntimeState {
    is_edit_mode: bool,
    hotzones: Vec<InteractiveHotzone>,
    manual_open_mana: ManualOpenManaPayload,
    follow_focus: bool,
    last_ignore_cursor: Option<bool>,
    last_applied_physical_rect: Option<PhysicalRect>,
    last_game_rect: Option<GameRectEvent>,
    last_cursor: Option<CursorPosEvent>,
    auto_hidden_by_focus: bool,
    saw_mtga_window: bool,
    last_alt_l_toggle: Option<Instant>,
}

impl Default for OverlayRuntimeState {
    fn default() -> Self {
        Self {
            is_edit_mode: false,
            hotzones: Vec::new(),
            manual_open_mana: ManualOpenManaPayload::default(),
            follow_focus: false,
            last_ignore_cursor: None,
            last_applied_physical_rect: None,
            last_game_rect: None,
            last_cursor: None,
            auto_hidden_by_focus: false,
            saw_mtga_window: false,
            last_alt_l_toggle: None,
        }
    }
}

pub struct OverlayController {
    state: Mutex<OverlayRuntimeState>,
}

impl OverlayController {
    pub fn new(follow_focus: bool) -> Self {
        let state = OverlayRuntimeState {
            follow_focus,
            ..Default::default()
        };
        Self {
            state: Mutex::new(state),
        }
    }

    pub fn is_edit_mode(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.is_edit_mode)
            .unwrap_or(false)
    }

    pub fn set_edit_mode(&self, edit_mode: bool) -> bool {
        if let Ok(mut s) = self.state.lock() {
            s.is_edit_mode = edit_mode;
            s.last_ignore_cursor = None;
            return s.is_edit_mode;
        }
        edit_mode
    }

    pub fn toggle_edit_mode(&self) -> bool {
        let next = !self.is_edit_mode();
        self.set_edit_mode(next)
    }

    /// Toggles edit mode only when `min_gap` has elapsed since the previous hotkey trigger
    /// so Windows key auto-repeat while holding `Alt+L` cannot rapid-fire toggle.
    pub fn try_toggle_edit_mode_debounced(&self, min_gap: Duration) -> Option<bool> {
        let now = Instant::now();
        if let Ok(mut s) = self.state.lock() {
            if let Some(prev) = s.last_alt_l_toggle {
                if now.saturating_duration_since(prev) < min_gap {
                    return None;
                }
            }
            s.last_alt_l_toggle = Some(now);
            s.is_edit_mode = !s.is_edit_mode;
            s.last_ignore_cursor = None;
            return Some(s.is_edit_mode);
        }
        None
    }

    pub fn set_hotzones(&self, zones: Vec<InteractiveHotzone>) {
        if let Ok(mut s) = self.state.lock() {
            s.hotzones = zones;
        }
    }

    pub fn get_hotzones(&self) -> Vec<InteractiveHotzone> {
        self.state
            .lock()
            .map(|s| s.hotzones.clone())
            .unwrap_or_default()
    }

    pub fn set_manual_open_mana(&self, payload: ManualOpenManaPayload) {
        if let Ok(mut s) = self.state.lock() {
            s.manual_open_mana = payload;
        }
    }

    pub fn get_manual_open_mana(&self) -> ManualOpenManaPayload {
        self.state
            .lock()
            .map(|s| s.manual_open_mana.clone())
            .unwrap_or_default()
    }

    pub fn set_follow_focus(&self, follow: bool) -> bool {
        if let Ok(mut s) = self.state.lock() {
            s.follow_focus = follow;
            return s.auto_hidden_by_focus;
        }
        false
    }

    pub fn was_auto_hidden(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.auto_hidden_by_focus)
            .unwrap_or(false)
    }
}

pub fn point_in_rect(x: f64, y: f64, rect: &LogicalRect) -> bool {
    if !x.is_finite() || !y.is_finite() || rect.width <= 0.0 || rect.height <= 0.0 {
        return false;
    }
    x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
}

pub fn is_in_any_hotzone(x: f64, y: f64, zones: &[InteractiveHotzone]) -> bool {
    zones.iter().any(|zone| point_in_rect(x, y, &zone.rect))
}

pub fn compute_effective_click_through(is_edit_mode: bool, cursor_in_hotzone: bool) -> bool {
    !is_edit_mode && !cursor_in_hotzone
}

/// Validates & rejects degenerate, oversized, or runaway interactive hotzone arrays
/// so an anomalous UI state cannot accidentally swallow full-screen mouse input.
pub fn sanitize_hotzones(
    zones: Vec<InteractiveHotzone>,
) -> Result<Vec<InteractiveHotzone>, AppError> {
    if zones.len() > MAX_HOTZONES {
        return Err(AppError::invalid_input(format!(
            "too many hotzones (max {MAX_HOTZONES})"
        )));
    }
    for z in &zones {
        if z.id.trim().is_empty() {
            return Err(AppError::invalid_input("hotzone id must not be empty"));
        }
        let r = &z.rect;
        if !r.x.is_finite() || !r.y.is_finite() || !r.width.is_finite() || !r.height.is_finite() {
            return Err(AppError::invalid_input("hotzone coordinates must be finite"));
        }
        if r.width < 0.0 || r.height < 0.0 {
            return Err(AppError::invalid_input(
                "hotzone dimensions must be non-negative",
            ));
        }
        if r.width > MAX_HOTZONE_WIDTH || r.height > MAX_HOTZONE_HEIGHT {
            return Err(AppError::invalid_input(format!(
                "hotzone {} exceeds maximum allowed bounds ({MAX_HOTZONE_WIDTH}x{MAX_HOTZONE_HEIGHT})",
                z.id
            )));
        }
    }
    Ok(zones
        .into_iter()
        .filter(|z| z.rect.width > 0.0 && z.rect.height > 0.0)
        .collect())
}

/// Converts a screen-space logical cursor coordinate `(x, y)` into overlay-local logical pixels.
pub fn compute_overlay_relative_cursor(
    cursor_screen_logical: (f64, f64),
    overlay_rect_logical: LogicalRect,
) -> (f64, f64, bool) {
    let local_x = cursor_screen_logical.0 - overlay_rect_logical.x;
    let local_y = cursor_screen_logical.1 - overlay_rect_logical.y;
    let inside = overlay_rect_logical.width > 0.0
        && overlay_rect_logical.height > 0.0
        && local_x >= 0.0
        && local_x <= overlay_rect_logical.width
        && local_y >= 0.0
        && local_y <= overlay_rect_logical.height;
    (local_x, local_y, inside)
}

pub fn decide_focus_visibility(
    follow_focus: bool,
    is_edit_mode: bool,
    mtga_state: MtgaFocusState,
    saw_mtga_window: bool,
    is_visible: bool,
    was_auto_hidden: bool,
) -> FocusVisibilityAction {
    if !follow_focus || is_edit_mode {
        return if was_auto_hidden && !is_visible {
            FocusVisibilityAction::Show
        } else {
            FocusVisibilityAction::NoChange
        };
    }

    match mtga_state {
        MtgaFocusState::VisibleFocused => {
            if was_auto_hidden && !is_visible {
                FocusVisibilityAction::Show
            } else {
                FocusVisibilityAction::NoChange
            }
        }
        MtgaFocusState::VisibleUnfocused | MtgaFocusState::Minimized => {
            if is_visible {
                FocusVisibilityAction::HideAndMarkAutoHidden
            } else {
                FocusVisibilityAction::NoChange
            }
        }
        MtgaFocusState::NotFound => {
            if saw_mtga_window && is_visible {
                FocusVisibilityAction::HideAndMarkAutoHidden
            } else {
                FocusVisibilityAction::NoChange
            }
        }
    }
}

pub fn compute_draft_card_rect(
    safe_viewport: LogicalRect,
    layout: &DraftLayoutParams,
    index: usize,
) -> LogicalRect {
    let cols = usize::from(layout.cols.max(1));
    let col = (index % cols) as f64;
    let row = (index / cols) as f64;
    LogicalRect {
        x: safe_viewport.x + (layout.x0 + col * layout.dx) * safe_viewport.width,
        y: safe_viewport.y + (layout.y0 + row * layout.dy) * safe_viewport.height,
        width: layout.card_w * safe_viewport.width,
        height: layout.card_h * safe_viewport.height,
    }
}

fn validate_layout_params(name: &str, p: &DraftLayoutParams) -> Result<(), AppError> {
    if !(1..=12).contains(&p.cols) {
        return Err(AppError::invalid_input(format!(
            "{name}.cols must be within 1..=12"
        )));
    }
    for (field, val, min_v, max_v) in [
        ("x0", p.x0, -0.5, 1.5),
        ("y0", p.y0, -0.5, 1.5),
        ("cardW", p.card_w, 0.02, 0.5),
        ("cardH", p.card_h, 0.02, 0.6),
        ("dx", p.dx, 0.02, 0.5),
        ("dy", p.dy, 0.02, 0.6),
    ] {
        if !val.is_finite() || val < min_v || val > max_v {
            return Err(AppError::invalid_input(format!(
                "{name}.{field} out of valid bounds"
            )));
        }
    }
    Ok(())
}

pub fn validate_draft_calibration(cal: &DraftGridCalibration) -> Result<(), AppError> {
    if cal.active_mode != "bottom_deck" && cal.active_mode != "right_deck" {
        return Err(AppError::invalid_input(
            "activeMode must be bottom_deck or right_deck",
        ));
    }
    if !matches!(cal.frame_highlight_mode.as_str(), "top1" | "top3" | "off") {
        return Err(AppError::invalid_input(
            "frameHighlightMode must be top1, top3, or off",
        ));
    }
    validate_layout_params("layouts.bottom_deck", &cal.layouts.bottom_deck)?;
    validate_layout_params("layouts.right_deck", &cal.layouts.right_deck)?;
    Ok(())
}

pub fn validate_overlay_layout(layout: &OverlayLayoutConfig) -> Result<(), AppError> {
    if !layout.card_scale.is_finite() || !(0.85..=1.25).contains(&layout.card_scale) {
        return Err(AppError::invalid_input(
            "cardScale must be between 0.85 and 1.25",
        ));
    }
    for (name, anchor) in [
        ("playerDeck", layout.player_deck),
        ("opponent", layout.opponent),
        ("limitedTricks", layout.limited_tricks),
        ("draftBrief", layout.draft_brief),
    ] {
        if !anchor.x.is_finite()
            || !anchor.y.is_finite()
            || !(-2000.0..=8000.0).contains(&anchor.x)
            || !(-2000.0..=8000.0).contains(&anchor.y)
        {
            return Err(AppError::invalid_input(format!(
                "{name} anchor contains out-of-range coordinates"
            )));
        }
    }
    Ok(())
}

pub fn load_draft_calibration(db: &Database) -> Result<DraftGridCalibration, AppError> {
    match repo::get_setting(db, SETTINGS_KEY_DRAFT_CALIBRATION)? {
        Some(raw) => match serde_json::from_str::<DraftGridCalibration>(&raw) {
            Ok(cal) if validate_draft_calibration(&cal).is_ok() => Ok(cal),
            Ok(_) | Err(_) => {
                warn!("Invalid draft_grid_calibration in settings; falling back to defaults");
                Ok(DraftGridCalibration::default())
            }
        },
        None => Ok(DraftGridCalibration::default()),
    }
}

pub fn store_draft_calibration(
    db: &Database,
    cal: &DraftGridCalibration,
) -> Result<DraftGridCalibration, AppError> {
    validate_draft_calibration(cal)?;
    let encoded = serde_json::to_string(cal)
        .map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_DRAFT_CALIBRATION, &encoded)?;
    Ok(cal.clone())
}

pub fn load_overlay_layout(db: &Database) -> Result<OverlayLayoutConfig, AppError> {
    match repo::get_setting(db, SETTINGS_KEY_OVERLAY_LAYOUT)? {
        Some(raw) => match serde_json::from_str::<OverlayLayoutConfig>(&raw) {
            Ok(layout) if validate_overlay_layout(&layout).is_ok() => Ok(layout),
            Ok(_) | Err(_) => {
                warn!("Invalid overlay_layout_config in settings; falling back to defaults");
                Ok(OverlayLayoutConfig::default())
            }
        },
        None => Ok(OverlayLayoutConfig::default()),
    }
}

pub fn store_overlay_layout(
    db: &Database,
    layout: &OverlayLayoutConfig,
) -> Result<OverlayLayoutConfig, AppError> {
    validate_overlay_layout(layout)?;
    let encoded = serde_json::to_string(layout)
        .map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_OVERLAY_LAYOUT, &encoded)?;
    Ok(layout.clone())
}

/// Saves `cardScale` and panel anchors while preserving the authoritative DB `follow_focus`
/// value so full-snapshot saves from another WebView never clobber `set_overlay_follow_focus`.
pub fn store_overlay_layout_preserving_follow_focus(
    db: &Database,
    incoming: &OverlayLayoutConfig,
) -> Result<OverlayLayoutConfig, AppError> {
    validate_overlay_layout(incoming)?;
    let existing = load_overlay_layout(db)?;
    let merged = OverlayLayoutConfig {
        follow_focus: existing.follow_focus,
        ..incoming.clone()
    };
    store_overlay_layout(db, &merged)
}

pub fn validate_app_preferences(prefs: &AppPreferences) -> Result<(), AppError> {
    if prefs.locale != "zh-CN" && prefs.locale != "en-US" {
        return Err(AppError::invalid_input("locale must be zh-CN or en-US"));
    }
    if prefs.preferred_art_lang != "zh" && prefs.preferred_art_lang != "en" {
        return Err(AppError::invalid_input(
            "preferredArtLang must be zh or en",
        ));
    }
    Ok(())
}

pub fn load_app_preferences(db: &Database) -> Result<AppPreferences, AppError> {
    match repo::get_setting(db, SETTINGS_KEY_APP_PREFERENCES)? {
        Some(raw) => match serde_json::from_str::<AppPreferences>(&raw) {
            Ok(prefs) if validate_app_preferences(&prefs).is_ok() => Ok(prefs),
            Ok(_) | Err(_) => {
                warn!("Invalid app_preferences in settings; falling back to defaults");
                Ok(AppPreferences::default())
            }
        },
        None => Ok(AppPreferences::default()),
    }
}

pub fn store_app_preferences(
    db: &Database,
    prefs: &AppPreferences,
) -> Result<AppPreferences, AppError> {
    validate_app_preferences(prefs)?;
    let encoded = serde_json::to_string(prefs)
        .map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_APP_PREFERENCES, &encoded)?;
    Ok(prefs.clone())
}

pub fn overlay_hwnd_as_isize(window: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        window.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        0
    }
}

pub fn apply_click_through_to_window(
    window: &WebviewWindow,
    platform: &dyn OverlayPlatform,
    ignore_cursor: bool,
) {
    if let Err(err) = window.set_ignore_cursor_events(ignore_cursor) {
        debug!(error = %err, "set_ignore_cursor_events skipped");
    }
    let hwnd = overlay_hwnd_as_isize(window);
    if hwnd != 0 {
        if let Err(err) = platform.set_click_through(hwnd, ignore_cursor) {
            debug!(error = %err.message, "platform.set_click_through skipped");
        }
    }
}

pub fn snapshot_window_game_rect(
    window: &WebviewWindow,
    platform: &dyn OverlayPlatform,
    focused: bool,
) -> Option<GameRectEvent> {
    let hwnd = overlay_hwnd_as_isize(window);
    if hwnd != 0 {
        if let Some((rect, scale)) = platform.get_window_client_rect_logical(hwnd) {
            let safe_viewport = platform.compute_16_9_safe_viewport(rect);
            return Some(GameRectEvent {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                safe_viewport,
                scale_factor: scale,
                focused,
            });
        }
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let inner = window.inner_size().ok()?;
    let width = f64::from(inner.width) / scale;
    let height = f64::from(inner.height) / scale;
    let rect = LogicalRect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    Some(GameRectEvent {
        x: 0.0,
        y: 0.0,
        width,
        height,
        safe_viewport: platform.compute_16_9_safe_viewport(rect),
        scale_factor: scale,
        focused,
    })
}

fn align_overlay_physical(overlay: &WebviewWindow, mtga: &GameWindowMetrics) {
    let _ = overlay.set_position(PhysicalPosition::new(
        mtga.physical_rect.x,
        mtga.physical_rect.y,
    ));
    let _ = overlay.set_size(PhysicalSize::new(
        mtga.physical_rect.width,
        mtga.physical_rect.height,
    ));
}

pub fn show_and_align_overlay(
    app: &AppHandle,
    overlay: &WebviewWindow,
    controller: &OverlayController,
    platform: &dyn OverlayPlatform,
) -> Result<(), AppError> {
    let mtga_opt = platform.find_mtga_window_metrics();
    if let Some(ref mtga) = mtga_opt {
        if !mtga.minimized {
            align_overlay_physical(overlay, mtga);
        }
    }

    overlay.show().map_err(|e| AppError::io(e.to_string()))?;

    let is_edit = controller.is_edit_mode();
    let zones = controller.get_hotzones();
    let overlay_hwnd = overlay_hwnd_as_isize(overlay);

    let rect_ev = match mtga_opt.as_ref().filter(|m| !m.minimized) {
        Some(mtga) => snapshot_window_game_rect(overlay, platform, mtga.focused).unwrap_or(
            GameRectEvent {
                x: mtga.rect.x,
                y: mtga.rect.y,
                width: mtga.rect.width,
                height: mtga.rect.height,
                safe_viewport: mtga.safe_viewport,
                scale_factor: mtga.scale_factor,
                focused: mtga.focused,
            },
        ),
        None => snapshot_window_game_rect(overlay, platform, true).unwrap_or(GameRectEvent {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
            safe_viewport: LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            },
            scale_factor: 1.0,
            focused: true,
        }),
    };

    let overlay_screen_rect = LogicalRect {
        x: rect_ev.x,
        y: rect_ev.y,
        width: rect_ev.width,
        height: rect_ev.height,
    };
    let in_hotzone = platform
        .get_cursor_logical(overlay_hwnd)
        .map(|cur| {
            let (rx, ry, vis) = compute_overlay_relative_cursor(cur, overlay_screen_rect);
            vis && is_in_any_hotzone(rx, ry, &zones)
        })
        .unwrap_or(false);

    let should_ignore = compute_effective_click_through(is_edit, in_hotzone);
    apply_click_through_to_window(overlay, platform, should_ignore);

    if let Ok(mut guard) = controller.state.lock() {
        guard.auto_hidden_by_focus = false;
        guard.last_ignore_cursor = Some(should_ignore);
        guard.last_applied_physical_rect = mtga_opt
            .as_ref()
            .filter(|m| !m.minimized)
            .map(|m| m.physical_rect);
        guard.last_game_rect = Some(rect_ev.clone());
    }

    let _ = overlay.emit("overlay:game_rect", rect_ev);
    let _ = overlay.emit(
        "overlay:edit_mode_changed",
        EditModeEvent {
            is_edit_mode: is_edit,
        },
    );
    let _ = app.emit("overlay:visibility_changed", VisibilityEvent { visible: true });
    Ok(())
}

pub fn hide_overlay_and_reset(
    app: &AppHandle,
    overlay: &WebviewWindow,
    controller: &OverlayController,
    mark_auto_hidden: bool,
) -> Result<(), AppError> {
    overlay.hide().map_err(|e| AppError::io(e.to_string()))?;
    if let Ok(mut guard) = controller.state.lock() {
        guard.auto_hidden_by_focus = mark_auto_hidden;
        guard.last_applied_physical_rect = None;
        guard.last_game_rect = None;
        guard.last_cursor = None;
    }
    let _ = app.emit(
        "overlay:visibility_changed",
        VisibilityEvent { visible: false },
    );
    Ok(())
}

pub fn apply_edit_mode_and_notify(
    app: &AppHandle,
    controller: &OverlayController,
    platform: &dyn OverlayPlatform,
    is_edit_mode: bool,
) {
    let applied = controller.set_edit_mode(is_edit_mode);
    if let Some(overlay) = app.get_webview_window("overlay") {
        let is_vis = overlay.is_visible().unwrap_or(false);
        let was_auto_hidden = controller.was_auto_hidden();
        if applied && !is_vis && was_auto_hidden {
            let _ = show_and_align_overlay(app, &overlay, controller, platform);
        } else if is_vis {
            let zones = controller.get_hotzones();
            let should_ignore = if applied {
                false
            } else {
                let in_hotzone = controller
                    .state
                    .lock()
                    .ok()
                    .and_then(|s| {
                        s.last_cursor
                            .as_ref()
                            .map(|c| c.visible && is_in_any_hotzone(c.x, c.y, &zones))
                    })
                    .unwrap_or(false);
                compute_effective_click_through(false, in_hotzone)
            };
            apply_click_through_to_window(&overlay, platform, should_ignore);
            if let Ok(mut guard) = controller.state.lock() {
                guard.last_ignore_cursor = Some(should_ignore);
            }
        }
    }
    let _ = app.emit(
        "overlay:edit_mode_changed",
        EditModeEvent {
            is_edit_mode: applied,
        },
    );
}

fn game_rect_differs(prev: &Option<GameRectEvent>, next: &GameRectEvent) -> bool {
    let Some(p) = prev else {
        return true;
    };
    (p.x - next.x).abs() > 0.5
        || (p.y - next.y).abs() > 0.5
        || (p.width - next.width).abs() > 0.5
        || (p.height - next.height).abs() > 0.5
        || (p.scale_factor - next.scale_factor).abs() > 0.01
        || p.focused != next.focused
}

fn cursor_differs(prev: &Option<CursorPosEvent>, next: &CursorPosEvent) -> bool {
    let Some(p) = prev else {
        return true;
    };
    p.visible != next.visible || (p.x - next.x).abs() >= 1.0 || (p.y - next.y).abs() >= 1.0
}

pub fn spawn_overlay_polling_loop(
    app: AppHandle,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(33));
        loop {
            ticker.tick().await;
            let Some(overlay) = app.get_webview_window("overlay") else {
                continue;
            };

            let mtga_opt = platform.find_mtga_window_metrics();
            let mtga_state = match &mtga_opt {
                Some(m) if m.minimized => MtgaFocusState::Minimized,
                Some(m) if m.focused => MtgaFocusState::VisibleFocused,
                Some(_) => MtgaFocusState::VisibleUnfocused,
                None => MtgaFocusState::NotFound,
            };

            let is_vis = overlay.is_visible().unwrap_or(false);
            let (follow_focus, is_edit_mode, was_auto_hidden, saw_mtga) = {
                match controller.state.lock() {
                    Ok(mut s) => {
                        if mtga_opt.is_some() {
                            s.saw_mtga_window = true;
                        }
                        (
                            s.follow_focus,
                            s.is_edit_mode,
                            s.auto_hidden_by_focus,
                            s.saw_mtga_window,
                        )
                    }
                    Err(e) => {
                        warn!(error = %e, "overlay state lock poisoned");
                        continue;
                    }
                }
            };

            match decide_focus_visibility(
                follow_focus,
                is_edit_mode,
                mtga_state,
                saw_mtga,
                is_vis,
                was_auto_hidden,
            ) {
                FocusVisibilityAction::HideAndMarkAutoHidden => {
                    let _ = hide_overlay_and_reset(&app, &overlay, &controller, true);
                    continue;
                }
                FocusVisibilityAction::Show => {
                    let _ = show_and_align_overlay(&app, &overlay, &controller, platform.as_ref());
                }
                FocusVisibilityAction::NoChange => {}
            }

            // While hidden, NEVER mutate `last_game_rect` or `last_applied_physical_rect`.
            if !overlay.is_visible().unwrap_or(false) {
                continue;
            }

            let mut active_game_event: Option<GameRectEvent> = None;

            if let Some(ref mtga) = mtga_opt {
                if !mtga.minimized {
                    let phys_differs = controller
                        .state
                        .lock()
                        .ok()
                        .map(|s| s.last_applied_physical_rect != Some(mtga.physical_rect))
                        .unwrap_or(true);
                    if phys_differs {
                        align_overlay_physical(&overlay, mtga);
                        if let Ok(mut s) = controller.state.lock() {
                            s.last_applied_physical_rect = Some(mtga.physical_rect);
                        }
                    }
                    active_game_event = snapshot_window_game_rect(
                        &overlay,
                        platform.as_ref(),
                        mtga.focused,
                    )
                    .or_else(|| {
                        Some(GameRectEvent {
                            x: mtga.rect.x,
                            y: mtga.rect.y,
                            width: mtga.rect.width,
                            height: mtga.rect.height,
                            safe_viewport: mtga.safe_viewport,
                            scale_factor: mtga.scale_factor,
                            focused: mtga.focused,
                        })
                    });
                }
            } else {
                active_game_event = snapshot_window_game_rect(&overlay, platform.as_ref(), true);
            }

            if let Some(event) = active_game_event {
                let changed = controller
                    .state
                    .lock()
                    .ok()
                    .map(|mut s| {
                        let diff = game_rect_differs(&s.last_game_rect, &event);
                        if diff {
                            s.last_game_rect = Some(event.clone());
                        }
                        diff
                    })
                    .unwrap_or(false);
                if changed {
                    let _ = overlay.emit("overlay:game_rect", event);
                }
            }

            let overlay_hwnd = overlay_hwnd_as_isize(&overlay);
            let screen_rect = if overlay_hwnd != 0 {
                platform
                    .get_window_client_rect_logical(overlay_hwnd)
                    .map(|(r, _)| r)
            } else {
                None
            }
            .or_else(|| {
                controller
                    .state
                    .lock()
                    .ok()
                    .and_then(|s| {
                        s.last_game_rect.as_ref().map(|g| LogicalRect {
                            x: g.x,
                            y: g.y,
                            width: g.width,
                            height: g.height,
                        })
                    })
            })
            .unwrap_or(LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            });

            if let Some(cursor_screen) = platform.get_cursor_logical(overlay_hwnd) {
                let (rel_x, rel_y, visible) =
                    compute_overlay_relative_cursor(cursor_screen, screen_rect);
                let zones = controller.get_hotzones();
                let in_hotzone = visible && is_in_any_hotzone(rel_x, rel_y, &zones);
                let should_ignore = compute_effective_click_through(is_edit_mode, in_hotzone);

                let ignore_changed = controller
                    .state
                    .lock()
                    .ok()
                    .map(|mut s| {
                        let changed = s.last_ignore_cursor != Some(should_ignore);
                        if changed {
                            s.last_ignore_cursor = Some(should_ignore);
                        }
                        changed
                    })
                    .unwrap_or(false);

                if ignore_changed {
                    apply_click_through_to_window(&overlay, platform.as_ref(), should_ignore);
                }

                let cursor_ev = CursorPosEvent {
                    x: rel_x,
                    y: rel_y,
                    visible,
                };
                let emit_cursor = controller
                    .state
                    .lock()
                    .ok()
                    .map(|mut s| {
                        let diff = cursor_differs(&s.last_cursor, &cursor_ev);
                        if diff {
                            s.last_cursor = Some(cursor_ev.clone());
                        }
                        diff
                    })
                    .unwrap_or(false);
                if emit_cursor {
                    let _ = overlay.emit("overlay:cursor_pos", cursor_ev);
                }
            }
        }
    });
}
