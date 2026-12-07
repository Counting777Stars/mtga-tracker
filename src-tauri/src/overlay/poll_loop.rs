//! 33ms overlay polling loop: game-rect sync, cursor hit-testing, click-through toggling.
//!
//! Split out of `manager.rs` to keep that file inside the `SIZE-002` line budget; the loop is the
//! only part that needs the `shutdown` signal, the rest of `manager.rs` stays window/DPI plumbing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tracing::warn;

use crate::models::{CursorPosEvent, GameRectEvent, LogicalRect};
use crate::traits::OverlayPlatform;

use super::manager::{
    align_overlay_physical, apply_click_through_to_window, compute_effective_click_through,
    compute_overlay_relative_cursor, decide_focus_visibility, game_rect_differs,
    hide_overlay_and_reset, is_in_any_hotzone, overlay_hwnd_as_isize, show_and_align_overlay,
    snapshot_window_game_rect, FocusVisibilityAction, MtgaFocusState, OverlayController,
};

pub fn spawn_overlay_polling_loop(
    app: AppHandle,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
    shutdown: Arc<AtomicBool>,
) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(33));
        while !shutdown.load(Ordering::Acquire) {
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

fn cursor_differs(prev: &Option<CursorPosEvent>, next: &CursorPosEvent) -> bool {
    let Some(p) = prev else {
        return true;
    };
    p.visible != next.visible || (p.x - next.x).abs() >= 1.0 || (p.y - next.y).abs() >= 1.0
}
