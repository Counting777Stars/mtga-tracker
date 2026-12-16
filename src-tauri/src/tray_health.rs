use crate::overlay::manager::OverlayController;
use crate::traits::OverlayPlatform;
use crate::tray_menu::{self, TrayMenuController};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::AppHandle;
use tracing::warn;

pub(super) const ID: &str = "mtga-tracker-tray";

fn update(state: &AtomicBool, result: Option<bool>) -> bool {
    let ready = result.unwrap_or(false);
    state.store(ready, Ordering::Release);
    ready
}

// A previous success cannot establish that Explorer still owns this icon.
pub(super) fn probe(app: &AppHandle, state: &AtomicBool) -> bool {
    let result = app
        .tray_by_id(ID)
        .zip(app.default_window_icon())
        .map(|(tray, icon)| tray.set_icon(Some(icon.clone())).is_ok());
    update(state, result)
}

pub(super) fn start(
    app: AppHandle,
    shutdown: Arc<AtomicBool>,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
    tray_menu: Arc<TrayMenuController>,
) -> Arc<AtomicBool> {
    let state = tray_menu.ready_flag();
    let status = state.clone();
    let attempt = Arc::new(move |app: &AppHandle| {
        if shutdown.load(Ordering::Acquire) || status.load(Ordering::Acquire) {
            return;
        }
        if app.tray_by_id(ID).is_none() {
            if let Err(err) = tray_menu::build_tray(
                app,
                shutdown.clone(),
                controller.clone(),
                platform.clone(),
                tray_menu.clone(),
            ) {
                warn!(error = %err, "tray registration failed");
                return;
            }
        }
        if !probe(app, &status) {
            warn!("tray probe failed; close will exit unless the tray recovers");
        }
        tray_menu::refresh(app);
    });
    attempt(&app);
    if !state.load(Ordering::Acquire) {
        tauri::async_runtime::spawn(async move {
            for delay in [300, 900, 1800] {
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                let handle = app.clone();
                let retry = attempt.clone();
                if app.run_on_main_thread(move || retry(&handle)).is_err() {
                    break;
                }
            }
        });
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_requires_fresh_success() {
        let ready = AtomicBool::new(true);
        assert!(!update(&ready, Some(false)));
        assert!(update(&ready, Some(true)));
        assert!(!update(&ready, None));
        assert!(!ready.load(Ordering::Acquire));
    }
}
