//! Edit-mode calibration diagnostics (Phase 3c D7).
//!
//! When the overlay enters edit mode we either align it to the MTGA client area, or — when MTGA
//! is not running — to the primary monitor work area (taskbar excluded), then broadcast a
//! `overlay:calibration_state` frame so the HUD can show the real target instead of the stale
//! 1280×720 window default.

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

use crate::models::{CalibrationState, LogicalRect};
use crate::traits::OverlayPlatform;

use super::manager::OverlayController;

/// Aligns the overlay to the primary monitor work area (used when MTGA is absent).
pub fn align_overlay_to_work_area(app: &AppHandle, platform: &dyn OverlayPlatform) -> bool {
    let Some(overlay) = app.get_webview_window("overlay") else {
        return false;
    };
    let Some(work) = platform.primary_work_area() else {
        return false;
    };
    let _ = overlay.set_position(PhysicalPosition::new(work.x, work.y));
    let _ = overlay.set_size(PhysicalSize::new(work.width, work.height));
    true
}

/// Aligns the overlay for calibration and broadcasts the diagnostics frame.
pub fn enter_edit_mode(
    app: &AppHandle,
    _controller: &OverlayController,
    platform: &dyn OverlayPlatform,
) -> Option<CalibrationState> {
    let overlay = app.get_webview_window("overlay")?;

    let state = match platform.find_mtga_window_metrics() {
        Some(mtga) if !mtga.minimized => {
            let _ = overlay.set_position(PhysicalPosition::new(
                mtga.physical_rect.x,
                mtga.physical_rect.y,
            ));
            let _ = overlay.set_size(PhysicalSize::new(
                mtga.physical_rect.width,
                mtga.physical_rect.height,
            ));
            CalibrationState {
                mtga_detected: true,
                physical: mtga.physical_rect,
                logical: mtga.rect,
                dpr: mtga.scale_factor,
                target_rect: mtga.rect,
                safe_viewport: mtga.safe_viewport,
            }
        }
        _ => {
            let work = platform.primary_work_area()?;
            let dpr = overlay.scale_factor().unwrap_or(1.0).max(1.0);
            let _ = overlay.set_position(PhysicalPosition::new(work.x, work.y));
            let _ = overlay.set_size(PhysicalSize::new(work.width, work.height));
            let logical = LogicalRect {
                x: 0.0,
                y: 0.0,
                width: f64::from(work.width) / dpr,
                height: f64::from(work.height) / dpr,
            };
            CalibrationState {
                mtga_detected: false,
                physical: work,
                logical,
                dpr,
                target_rect: logical,
                safe_viewport: platform.compute_16_9_safe_viewport(logical),
            }
        }
    };

    let _ = app.emit("overlay:calibration_state", &state);
    Some(state)
}
