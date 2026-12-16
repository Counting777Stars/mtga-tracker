use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tracing::warn;

use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::{
    AppPreferences, CursorPosEvent, DraftGridCalibration, DraftLayoutParams, EditModeEvent,
    GameRectEvent, GameWindowMetrics, InteractiveHotzone, LogicalRect, OverlayLayoutConfig,
    PhysicalRect, VisibilityEvent,
};
use crate::traits::OverlayPlatform;

pub const SETTINGS_KEY_DRAFT_CALIBRATION: &str = "draft_grid_calibration";
pub const SETTINGS_KEY_OVERLAY_LAYOUT: &str = "overlay_layout_config";
pub const SETTINGS_KEY_APP_PREFERENCES: &str = "app_preferences";
pub const MAX_HOTZONES: usize = 16;
pub const MAX_HOTZONE_WIDTH: f64 = 420.0;
pub const MAX_HOTZONE_HEIGHT: f64 = 120.0;
/// 窄垂直滚动条热区（牌库右侧 16px）高度可到整块列表高度。
pub const MAX_HOTZONE_SCROLL_WIDTH: f64 = 32.0;
pub const MAX_HOTZONE_SCROLL_HEIGHT: f64 = 1400.0;
/// Issue #89：整块可滚动牌库列表热区（锁定态在列表任意位置滚轮可滚），宽度同常规上限。
pub const MAX_HOTZONE_SCROLL_AREA_WIDTH: f64 = 420.0;
pub const MAX_HOTZONE_SCROLL_AREA_HEIGHT: f64 = 1400.0;

/// Issue #89：前端用 `*-scroll` 命名的热区表示可滚动列表区域（如 `match-deck-scroll`）。
fn is_scroll_area_id(id: &str) -> bool {
    id.to_ascii_lowercase().ends_with("-scroll")
}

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
pub(super) struct OverlayRuntimeState {
    pub(super) is_edit_mode: bool,
    hotzones: Vec<InteractiveHotzone>,
    pub(super) follow_focus: bool,
    pub(super) last_ignore_cursor: Option<bool>,
    pub(super) last_applied_physical_rect: Option<PhysicalRect>,
    pub(super) last_game_rect: Option<GameRectEvent>,
    pub(super) last_cursor: Option<CursorPosEvent>,
    pub(super) auto_hidden_by_focus: bool,
    pub(super) saw_mtga_window: bool,
    /// 用户主动点了「隐藏悬浮窗」（区别于自动隐藏/初始未显示）。
    user_manually_hidden: bool,
    /// 启动即显示悬浮窗（app_preferences.showOverlayOnStart）。
    show_overlay_on_start: bool,
    last_alt_l_toggle: Option<Instant>,
}

impl Default for OverlayRuntimeState {
    fn default() -> Self {
        Self {
            is_edit_mode: false,
            hotzones: Vec::new(),
            follow_focus: false,
            last_ignore_cursor: None,
            last_applied_physical_rect: None,
            last_game_rect: None,
            last_cursor: None,
            auto_hidden_by_focus: false,
            saw_mtga_window: false,
            user_manually_hidden: false,
            show_overlay_on_start: false,
            last_alt_l_toggle: None,
        }
    }
}

pub struct OverlayController {
    pub(super) state: Mutex<OverlayRuntimeState>,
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

    pub fn user_manually_hidden(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.user_manually_hidden)
            .unwrap_or(false)
    }

    pub fn set_user_manually_hidden(&self, hidden: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.user_manually_hidden = hidden;
        }
    }

    pub fn show_overlay_on_start(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.show_overlay_on_start)
            .unwrap_or(false)
    }

    pub fn set_show_overlay_on_start(&self, enabled: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.show_overlay_on_start = enabled;
        }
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
    let mut accepted = Vec::with_capacity(zones.len());
    for zone in zones {
        if zone.id.trim().is_empty() {
            warn!("hotzone with empty id skipped");
            continue;
        }
        let r = &zone.rect;
        if !r.x.is_finite() || !r.y.is_finite() || !r.width.is_finite() || !r.height.is_finite() {
            warn!(id = %zone.id, "hotzone with non-finite coordinates skipped");
            continue;
        }
        if r.width < 0.0 || r.height < 0.0 {
            warn!(id = %zone.id, "hotzone with negative dimensions skipped");
            continue;
        }
        if r.width <= 0.0 || r.height <= 0.0 {
            continue;
        }
        // F4：常规按钮用 420×120 上限；窄垂直滚动条（<=32px 宽）允许到 1400px 高。
        // Issue #89：整块可滚动列表（`*-scroll` 热区）允许 420×1400，锁定态在列表任意位置滚轮可滚。
        // 以前固定 96px 会整包拒收「滚动条 + 坟场表头」，导致己方坟场永远点不出来。
        let regular = r.width <= MAX_HOTZONE_WIDTH && r.height <= MAX_HOTZONE_HEIGHT;
        let narrow_scroll =
            r.width <= MAX_HOTZONE_SCROLL_WIDTH && r.height <= MAX_HOTZONE_SCROLL_HEIGHT;
        let scroll_area = is_scroll_area_id(&zone.id)
            && r.width <= MAX_HOTZONE_SCROLL_AREA_WIDTH
            && r.height <= MAX_HOTZONE_SCROLL_AREA_HEIGHT;
        if !(regular || narrow_scroll || scroll_area) {
            warn!(
                id = %zone.id,
                width = r.width,
                height = r.height,
                "hotzone exceeds maximum bounds; skipped without rejecting the batch"
            );
            continue;
        }
        accepted.push(zone);
    }
    Ok(accepted)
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
        ("draftBrief", layout.draft_brief),
        ("limitedDeck", layout.limited_deck),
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
            Ok(layout) if validate_overlay_layout(&layout).is_ok() => {
                Ok(layout.migrate_legacy_waiting_status())
            }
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
    _platform: &dyn OverlayPlatform,
    ignore_cursor: bool,
) {
    // 启动期入口（lib.rs setup）保留原签名，reason 固定为 `startup`。
    apply_click_through_reason(window, ignore_cursor, "startup");
}

/// Batch 2C-2 Amendment A：运行期穿透只走 Tauri/tao 原生 `set_ignore_cursor_events`。
/// 裸写 `GWL_EXSTYLE` 会绕过 tao 的 `WindowFlags` 缓存，之后的任何原生样式应用都可能把它覆盖掉；
/// 原生路径会同步缓存并保留 `WS_EX_TRANSPARENT` 的单一写入者。
///
/// 原生调用从非事件循环线程发起时是 `PostMessage`，因此 EXSTYLE 自证日志不能在调用线程同步读取
/// （会读到旧值）。这里把「补回 NOACTIVATE|LAYERED 不变量 + 读 EXSTYLE」排到同一事件循环线程，
/// 两条消息同队列 FIFO，保证读到真正生效后的位。
pub(crate) fn apply_click_through_reason(
    window: &WebviewWindow,
    ignore_cursor: bool,
    reason: &'static str,
) {
    if let Err(err) = window.set_ignore_cursor_events(ignore_cursor) {
        warn!(
            error = %err,
            ignore = ignore_cursor,
            reason,
            "set_ignore_cursor_events failed"
        );
    }
    let overlay_hwnd = overlay_hwnd_as_isize(window);
    if overlay_hwnd == 0 {
        return;
    }
    let app = window.app_handle().clone();
    if let Err(err) = app.run_on_main_thread(move || {
        super::win32::after_click_through_apply(overlay_hwnd, ignore_cursor, reason);
    }) {
        warn!(
            error = %err,
            reason,
            "click-through diagnostics scheduling failed"
        );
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

pub(crate) fn align_overlay_physical(overlay: &WebviewWindow, mtga: &GameWindowMetrics) {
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
    match mtga_opt.as_ref() {
        Some(mtga) if !mtga.minimized => align_overlay_physical(overlay, mtga),
        _ => {
            // 无 MTGA（或最小化）时按主显示器工作区预览，避免停在 1280×720 默认窗口。
            let _ = super::calibration::align_overlay_to_work_area(app, platform);
        }
    }

    let overlay_hwnd = overlay_hwnd_as_isize(overlay);
    // Batch 2C-2 Amendment A：show 主路径回到 Tauri 原生，把 tao 的 `WindowFlags::VISIBLE`
    // 缓存拉回 true —— 否则随后的原生 `set_ignore_cursor_events` 会在 `apply_diff` 里命中
    // `!new.contains(VISIBLE)` 分支并 `ShowWindow(SW_HIDE)`（约 30Hz 显隐闪烁）。
    // `tauri.conf` 的 `"focus": false` 让 tao 内部走 `SW_SHOWNOACTIVATE`，不抢 MTGA 焦点。
    if let Err(err) = overlay.show() {
        warn!(
            error = %err,
            "overlay.show failed; falling back to platform SW_SHOWNA"
        );
        if !platform.show_overlay_no_activate(overlay_hwnd) {
            return Err(AppError::io(err.to_string()));
        }
    }

    // Batch 2C：对齐后打印父/子 HWND 物理尺寸，确认 WebView2 输入区跟随窗口放大。
    {
        let (requested_w, requested_h) = match mtga_opt.as_ref() {
            Some(mtga) if !mtga.minimized => {
                (mtga.physical_rect.width, mtga.physical_rect.height)
            }
            _ => platform
                .primary_work_area()
                .map(|work| (work.width, work.height))
                .unwrap_or((0, 0)),
        };
        let dpr = overlay.scale_factor().unwrap_or(1.0);
        platform.log_overlay_window_bounds(overlay_hwnd, requested_w, requested_h, dpr);
    }

    let is_edit = controller.is_edit_mode();
    let zones = controller.get_hotzones();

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
    apply_click_through_reason(overlay, should_ignore, "show");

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
    platform: &dyn OverlayPlatform,
    mark_auto_hidden: bool,
) -> Result<(), AppError> {
    // Batch 2C：raw `SW_SHOWNA` 显示会绕过 Tauri 的可见性状态，导致 `overlay.hide()`
    // 可能 no-op；这里先走平台级 SW_HIDE，再调 Tauri hide（失败只告警，不中断状态清理）。
    let overlay_hwnd = overlay_hwnd_as_isize(overlay);
    let platform_hidden = overlay_hwnd != 0 && platform.hide_overlay_window(overlay_hwnd);
    if let Err(err) = overlay.hide() {
        warn!(
            error = %err,
            platform_hidden,
            "overlay.hide failed after platform SW_HIDE"
        );
    }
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
        if applied && !is_vis {
            // D-Q4/C：编辑态永远强制显示（无 MTGA 时按主屏工作区出现）并允许拖拽校准。
            controller.set_user_manually_hidden(false);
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
            let reason = if applied { "edit_on" } else { "edit_off" };
            apply_click_through_reason(&overlay, should_ignore, reason);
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
    if applied && is_edit_mode {
        let _ = super::calibration::enter_edit_mode(app, controller, platform);
    }
}

pub(crate) fn game_rect_differs(prev: &Option<GameRectEvent>, next: &GameRectEvent) -> bool {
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

#[cfg(test)]
mod hotzone_sanitize_tests {
    use super::*;

    fn zone(id: &str, width: f64, height: f64) -> InteractiveHotzone {
        InteractiveHotzone {
            id: id.to_string(),
            rect: LogicalRect {
                x: 20.0,
                y: 100.0,
                width,
                height,
            },
        }
    }

    #[test]
    fn full_deck_scroll_area_and_zone_headers_share_one_batch() {
        let zones = vec![
            zone("match-deck-scroll", 250.0, 720.0),
            zone("opponent-deck-scroll", 250.0, 280.0),
            zone("deck-sort-bar", 250.0, 24.0),
            zone("zone-player-graveyard", 250.0, 22.0),
        ];
        let sanitized = sanitize_hotzones(zones).expect("batch must be accepted");
        assert_eq!(sanitized.len(), 4);
    }

    #[test]
    fn tall_non_scroll_area_is_still_rejected() {
        let zones = vec![
            zone("overlay-section-playerHand", 250.0, 720.0),
            zone("deck-sort-bar", 250.0, 24.0),
        ];
        let sanitized = sanitize_hotzones(zones).expect("batch must not be rejected");
        assert_eq!(sanitized.len(), 1);
        assert_eq!(sanitized[0].id, "deck-sort-bar");
    }

    #[test]
    fn oversized_regular_zone_is_skipped_without_rejecting_batch() {
        let zones = vec![zone("too-wide", 900.0, 30.0), zone("deck-sort-bar", 250.0, 24.0)];
        let sanitized = sanitize_hotzones(zones).expect("batch must not be rejected");
        assert_eq!(sanitized.len(), 1);
        assert_eq!(sanitized[0].id, "deck-sort-bar");
    }

    #[test]
    fn legacy_draft_calibration_defaults_to_schema_v1() {
        let json = r#"{
            "activeMode":"bottom_deck",
            "frameHighlightMode":"top3",
            "layouts":{
                "bottom_deck":{"cols":8,"x0":0.171,"y0":0.163,"cardW":0.071,"cardH":0.1753,"dx":0.0835,"dy":0.1875},
                "right_deck":{"cols":5,"x0":0.1426,"y0":0.1665,"cardW":0.0967,"cardH":0.2363,"dx":0.1028,"dy":0.2485}
            }
        }"#;
        let parsed: DraftGridCalibration = serde_json::from_str(json).expect("legacy calibration");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(DraftGridCalibration::default().schema_version, 2);
        assert!((DraftGridCalibration::default().layouts.bottom_deck.x0 - 0.1747).abs() < 1e-9);
    }
}
