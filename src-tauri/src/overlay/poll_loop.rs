//! 33ms overlay polling loop: game-rect sync, cursor hit-testing, click-through toggling.
//!
//! Split out of `manager.rs` to keep that file inside the `SIZE-002` line budget; the loop is the
//! only part that needs the `shutdown` signal, the rest of `manager.rs` stays window/DPI plumbing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tracing::{debug, info, warn};

use crate::models::{
    CursorPosEvent, GameRectEvent, GameWindowMetrics, InteractiveHotzone, LogicalRect,
};
use crate::traits::OverlayPlatform;

use super::manager::{
    align_overlay_physical, apply_click_through_reason, compute_overlay_relative_cursor,
    decide_focus_visibility, game_rect_differs, hide_overlay_and_reset, overlay_hwnd_as_isize,
    show_and_align_overlay, snapshot_window_game_rect, FocusVisibilityAction, MtgaFocusState,
    OverlayController,
};

/// 连续 8 个 33ms tick（≈250ms）失焦才自动隐藏，避免焦点乒乓导致闪烁（Phase 3d H0）。
const UNFOCUS_HIDE_TICKS: u8 = 8;
/// Hotzone exit hysteresis（滞回）边距：进入热区后，光标要再移出 4px 才恢复穿透，
/// 避免 WS_EX_TRANSPARENT 在热区边界反复切换造成的闪烁（Phase 3e R5）。
const HOTZONE_EXIT_MARGIN: f64 = 4.0;
/// 退出热区后再等 5 个 33ms tick（≈150ms）才恢复穿透，彻底消除边缘 1px 抖动。
const HOTZONE_EXIT_DEBOUNCE_TICKS: u8 = 5;

/// 点击穿透判定（Batch 1.5，纯函数便于单测）。
///
/// 编辑态必须恒为可交互（`false`），否则 33ms 后重新打开 `WS_EX_TRANSPARENT`，
/// 鼠标穿透导致无法拖拽；非编辑态则按光标可见性/热区/退出防抖决定。
pub(crate) fn compute_loop_click_through(
    is_edit_mode: bool,
    visible: bool,
    in_hotzone: bool,
    was_interactive: bool,
    hotzone_exit_ticks: u8,
) -> bool {
    if is_edit_mode {
        return false;
    }
    if !visible {
        return true;
    }
    if in_hotzone {
        return false;
    }
    if was_interactive && hotzone_exit_ticks < HOTZONE_EXIT_DEBOUNCE_TICKS {
        return false;
    }
    true
}

/// Batch 2A / Issue #58：前台状态分类（纯函数，便于单测）。
///
/// `app_is_foreground` = 前台窗口属于本应用（overlay 或 Dashboard）。MTGA 未最小化时视为
/// focused；**MTGA 最小化时也允许本应用前台保持显示**（用户在 Dashboard 调试/设置时不隐藏）。
/// `NotFound` 仍绝对优先（不自动现身），由调用方决定是否跳过自动隐藏。
pub(crate) fn classify_mtga_focus(
    mtga: Option<&GameWindowMetrics>,
    app_is_foreground: bool,
) -> MtgaFocusState {
    match mtga {
        None => MtgaFocusState::NotFound,
        Some(m) if m.minimized && !app_is_foreground => MtgaFocusState::Minimized,
        Some(m) if m.focused || app_is_foreground => MtgaFocusState::VisibleFocused,
        Some(_) => MtgaFocusState::VisibleUnfocused,
    }
}

/// 前台窗口是否属于本应用（overlay 自身或 Dashboard）。
pub(crate) fn is_app_window_foreground(
    foreground_hwnd: isize,
    overlay_hwnd: isize,
    dashboard_hwnd: isize,
) -> bool {
    foreground_hwnd != 0 && (foreground_hwnd == overlay_hwnd || foreground_hwnd == dashboard_hwnd)
}

fn in_hotzone_with_margin(
    x: f64,
    y: f64,
    zones: &[InteractiveHotzone],
    margin: f64,
) -> bool {
    zones.iter().any(|zone| {
        let rect = &zone.rect;
        x >= rect.x - margin
            && x <= rect.x + rect.width + margin
            && y >= rect.y - margin
            && y <= rect.y + rect.height + margin
    })
}

pub fn spawn_overlay_polling_loop(
    app: AppHandle,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
    shutdown: Arc<AtomicBool>,
) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(33));
        let mut unfocused_ticks: u8 = 0;
        let mut hotzone_exit_ticks: u8 = 0;
        let mut last_focus_log: Option<(MtgaFocusState, bool, bool, bool)> = None;
        while !shutdown.load(Ordering::Acquire) {
            ticker.tick().await;
            let Some(overlay) = app.get_webview_window("overlay") else {
                continue;
            };

            let mtga_opt = platform.find_mtga_window_metrics();
            let overlay_hwnd = overlay_hwnd_as_isize(&overlay);
            let dashboard_hwnd = app
                .get_webview_window("dashboard")
                .map(|window| overlay_hwnd_as_isize(&window))
                .unwrap_or(0);
            // Phase 3d H0 / Issue #58：overlay 自身或 Dashboard 持有前台焦点时，都不算"MTGA 失焦"。
            let app_is_foreground = is_app_window_foreground(
                platform.foreground_window(),
                overlay_hwnd,
                dashboard_hwnd,
            );
            let mtga_state = classify_mtga_focus(mtga_opt.as_ref(), app_is_foreground);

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

            // D-Q4/B 修正：hidden 状态下只要 MTGA 聚焦且非用户主动隐藏，就自动现身。
            if !is_vis
                && !is_edit_mode
                && !controller.user_manually_hidden()
                && matches!(mtga_state, MtgaFocusState::VisibleFocused)
            {
                debug!("overlay hidden while MTGA focused: showing automatically");
                let _ = show_and_align_overlay(&app, &overlay, &controller, platform.as_ref());
                crate::tray_menu::refresh(&app);
                continue;
            }

            // Issue #58：本应用前台时保持显示；MTGA 窗口已不存在（NotFound）也不因
            // “曾见过 MTGA”而自动隐藏。
            let mut action = if app_is_foreground && matches!(mtga_state, MtgaFocusState::NotFound) {
                FocusVisibilityAction::NoChange
            } else {
                decide_focus_visibility(
                    follow_focus,
                    is_edit_mode,
                    mtga_state,
                    saw_mtga,
                    is_vis,
                    was_auto_hidden,
                )
            };
            if matches!(action, FocusVisibilityAction::HideAndMarkAutoHidden) {
                unfocused_ticks = unfocused_ticks.saturating_add(1);
                if unfocused_ticks < UNFOCUS_HIDE_TICKS {
                    action = FocusVisibilityAction::NoChange;
                } else {
                    unfocused_ticks = 0;
                }
            } else {
                unfocused_ticks = 0;
            }

            // Batch 2A：仅在焦点相关四元组变化时输出 1 行 info，禁止每 tick 刷屏。
            let focus_tuple = (mtga_state, is_edit_mode, follow_focus, is_vis);
            if last_focus_log != Some(focus_tuple) {
                last_focus_log = Some(focus_tuple);
                info!(
                    action = match action {
                        FocusVisibilityAction::HideAndMarkAutoHidden => "hide",
                        FocusVisibilityAction::Show => "show",
                        FocusVisibilityAction::NoChange => "none",
                    },
                    fg_hwnd = platform.foreground_window(),
                    overlay_hwnd,
                    mtga_focused = mtga_opt.as_ref().map(|m| m.focused).unwrap_or(false),
                    mtga_present = mtga_opt.is_some(),
                    edit = is_edit_mode,
                    follow = follow_focus,
                    visible = is_vis,
                    "overlay focus state changed"
                );
            }

            match action {
                FocusVisibilityAction::HideAndMarkAutoHidden => {
                    let result = hide_overlay_and_reset(
                        &app,
                        &overlay,
                        &controller,
                        platform.as_ref(),
                        true,
                    );
                    let is_vis_after = overlay.is_visible().unwrap_or(true);
                    match result {
                        Ok(()) => info!(
                            is_vis_after,
                            mtga_state = ?mtga_state,
                            edit = is_edit_mode,
                            follow = follow_focus,
                            "auto-hide executed"
                        ),
                        Err(err) => warn!(
                            error = %err.message,
                            is_vis_after,
                            "auto-hide failed"
                        ),
                    }
                    crate::tray_menu::refresh(&app);
                    continue;
                }
                FocusVisibilityAction::Show => {
                    let _ = show_and_align_overlay(&app, &overlay, &controller, platform.as_ref());
                    crate::tray_menu::refresh(&app);
                    let is_vis_after = overlay.is_visible().unwrap_or(false);
                    info!(
                        is_vis_after,
                        mtga_state = ?mtga_state,
                        edit = is_edit_mode,
                        follow = follow_focus,
                        "auto-show executed"
                    );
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
                    active_game_event =
                        snapshot_window_game_rect(&overlay, platform.as_ref(), mtga.focused)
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
                controller.state.lock().ok().and_then(|s| {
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
                // 已经处于可交互状态时扩大判定边界（hysteresis），否则用精确边界进入。
                let was_interactive = controller
                    .state
                    .lock()
                    .ok()
                    .and_then(|state| state.last_ignore_cursor)
                    .is_some_and(|ignored| !ignored);
                let margin = if was_interactive { HOTZONE_EXIT_MARGIN } else { 0.0 };
                let in_hotzone =
                    visible && in_hotzone_with_margin(rel_x, rel_y, &zones, margin);
                if in_hotzone {
                    hotzone_exit_ticks = 0;
                } else if was_interactive {
                    hotzone_exit_ticks = hotzone_exit_ticks.saturating_add(1);
                } else {
                    hotzone_exit_ticks = 0;
                }
                let should_ignore = compute_loop_click_through(
                    is_edit_mode,
                    visible,
                    in_hotzone,
                    was_interactive,
                    hotzone_exit_ticks,
                );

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
                    // Batch 2C-2：reason 标签用于把「谁触发了穿透切换」和 EXSTYLE 自证日志对上：
                    // 编辑态 / 进入热区（互斥）/ 离开热区恢复穿透。
                    let reason = if is_edit_mode {
                        "edit_mode"
                    } else if should_ignore {
                        "exit"
                    } else {
                        "hotzone"
                    };
                    debug!(
                        should_ignore,
                        foreground = platform.foreground_window(),
                        reason,
                        "overlay click-through transition"
                    );
                    apply_click_through_reason(&overlay, should_ignore, reason);
                }

                // F3：MTGA 不在前台（且非编辑态）时禁止向上层推送 hover 光标，
                // 否则玩家在浏览器/桌面经过牌库坐标也会弹出大卡图（外部闪烁）。
                let hover_visible =
                    visible && (is_edit_mode || matches!(mtga_state, MtgaFocusState::VisibleFocused));
                let cursor_ev = CursorPosEvent {
                    x: rel_x,
                    y: rel_y,
                    visible: hover_visible,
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

fn cursor_differs(prev: &Option<CursorPosEvent>, next: &CursorPosEvent) -> bool {
    let Some(p) = prev else {
        return true;
    };
    p.visible != next.visible || (p.x - next.x).abs() >= 1.0 || (p.y - next.y).abs() >= 1.0
}

#[cfg(test)]
mod click_through_tests {
    use super::{compute_loop_click_through, HOTZONE_EXIT_DEBOUNCE_TICKS};

    #[test]
    fn edit_mode_never_click_through() {
        assert!(!compute_loop_click_through(true, false, false, false, 0));
        assert!(!compute_loop_click_through(true, true, false, true, 0));
        assert!(!compute_loop_click_through(true, true, true, true, 0));
        assert!(!compute_loop_click_through(
            true,
            true,
            false,
            true,
            HOTZONE_EXIT_DEBOUNCE_TICKS,
        ));
    }

    #[test]
    fn invisible_or_outside_hotzone_keeps_click_through() {
        assert!(compute_loop_click_through(false, false, false, false, 0));
        assert!(compute_loop_click_through(false, false, true, true, 0));
        assert!(compute_loop_click_through(false, true, false, false, 0));
    }

    #[test]
    fn hotzone_and_exit_debounce_stay_interactive() {
        assert!(!compute_loop_click_through(false, true, true, false, 0));
        for ticks in 0..HOTZONE_EXIT_DEBOUNCE_TICKS {
            assert!(!compute_loop_click_through(false, true, false, true, ticks));
        }
        assert!(compute_loop_click_through(
            false,
            true,
            false,
            true,
            HOTZONE_EXIT_DEBOUNCE_TICKS,
        ));
    }
}

#[cfg(test)]
mod focus_classify_tests {
    use super::{classify_mtga_focus, is_app_window_foreground, MtgaFocusState};
    use crate::models::{GameWindowMetrics, LogicalRect, PhysicalRect};

    fn metrics(focused: bool, minimized: bool) -> GameWindowMetrics {
        GameWindowMetrics {
            rect: LogicalRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 },
            physical_rect: PhysicalRect { x: 0, y: 0, width: 3840, height: 2160 },
            safe_viewport: LogicalRect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 },
            scale_factor: 1.75,
            focused,
            minimized,
        }
    }

    #[test]
    fn missing_mtga_is_not_found_even_when_app_is_foreground() {
        assert_eq!(classify_mtga_focus(None, true), MtgaFocusState::NotFound);
        assert_eq!(classify_mtga_focus(None, false), MtgaFocusState::NotFound);
    }

    #[test]
    fn minimized_mtga_with_app_foreground_keeps_focused() {
        let minimized = metrics(false, true);
        assert_eq!(
            classify_mtga_focus(Some(&minimized), true),
            MtgaFocusState::VisibleFocused,
            "Dashboard/overlay focused must keep the overlay visible even if MTGA is minimized"
        );
        assert_eq!(
            classify_mtga_focus(Some(&minimized), false),
            MtgaFocusState::Minimized
        );
    }

    #[test]
    fn app_window_foreground_matches_overlay_or_dashboard_only() {
        assert!(is_app_window_foreground(100, 100, 200));
        assert!(is_app_window_foreground(200, 100, 200));
        assert!(!is_app_window_foreground(300, 100, 200));
        assert!(!is_app_window_foreground(0, 100, 200));
        assert!(!is_app_window_foreground(100, 0, 0));
    }

    #[test]
    fn app_foreground_keeps_unminimized_mtga_focused() {
        let unfocused = metrics(false, false);
        assert_eq!(
            classify_mtga_focus(Some(&unfocused), true),
            MtgaFocusState::VisibleFocused
        );
    }

    #[test]
    fn focused_and_unfocused_states() {
        let focused = metrics(true, false);
        assert_eq!(
            classify_mtga_focus(Some(&focused), false),
            MtgaFocusState::VisibleFocused
        );
        let unfocused = metrics(false, false);
        assert_eq!(
            classify_mtga_focus(Some(&unfocused), false),
            MtgaFocusState::VisibleUnfocused
        );
    }
}
