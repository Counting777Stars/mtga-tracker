pub mod commands;
pub mod config;
pub mod db;
pub mod engine;
pub mod error;
pub mod log_parser;
pub mod logging;
pub mod models;
pub mod overlay;
pub mod services;
pub mod state;
pub mod sync;
pub mod traits;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tracing::{info, warn};

use crate::commands::{
    dispatch_overlay_mock_control, get_app_preferences, get_db_stats, get_draft_calibration,
    get_live_match_snapshot, get_match_deck_view, get_overlay_layout, lookup_card,
    lookup_cards_batch, run_health_check, set_match_deck_view,
    save_draft_calibration, save_overlay_layout, set_app_preferences, set_interactive_hotzones,
    set_manual_open_mana, set_overlay_edit_mode, set_overlay_follow_focus, show_dashboard_window,
    sync_local_and_mtgch, toggle_overlay_window,
};
use crate::config::AppPaths;
use crate::db::Database;
use crate::logging::init_logging;
use crate::overlay::manager::{
    apply_click_through_to_window, apply_edit_mode_and_notify, load_overlay_layout,
    OverlayController,
};
use crate::overlay::poll_loop::spawn_overlay_polling_loop;
use crate::overlay::win32::create_overlay_platform;
use crate::services::MatchService;
use crate::state::AppState;
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, LocalHeuristicInferenceProvider, OverlayPlatform};

fn resolve_seed_dir(app: &tauri::App) -> PathBuf {
    if let Ok(res_dir) = app.path().resource_dir() {
        let candidate = res_dir.join("resources").join("seed");
        if candidate.exists() {
            return candidate;
        }
        let direct = res_dir.join("seed");
        if direct.exists() {
            return direct;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("seed")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let overlay_platform: Arc<dyn OverlayPlatform> = Arc::from(create_overlay_platform());
    overlay_platform.enable_dpi_awareness();

    let mut builder = tauri::Builder::default()
        // 必须第一个注册：二次启动时聚焦已有 dashboard，而不是再开一个进程去抢 EBWebView。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("dashboard") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init());

    let platform_for_hotkey = Arc::clone(&overlay_platform);
    builder = builder.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, shortcut, event| {
                let alt_l = Shortcut::new(Some(Modifiers::ALT), Code::KeyL);
                if shortcut == &alt_l && event.state() == ShortcutState::Pressed {
                    let state = app.state::<AppState>();
                    if let Some(next) = state
                        .overlay_controller
                        .try_toggle_edit_mode_debounced(std::time::Duration::from_millis(250))
                    {
                        apply_edit_mode_and_notify(
                            app,
                            &state.overlay_controller,
                            platform_for_hotkey.as_ref(),
                            next,
                        );
                    }
                }
            })
            .build(),
    );

    builder
        .setup(move |app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| AppPaths::resolve_default_app_data());
            let seed_dir = resolve_seed_dir(app);
            let paths = AppPaths::from_base_dir(app_data_dir, seed_dir);

            init_logging(&paths.logs_dir);
            info!("MTGA Tracker booting");

            let db = Arc::new(Database::open(&paths.db_path).map_err(|e| e.message)?);
            match db.import_seed_dir(&paths.seed_dir) {
                Ok((sets, cards)) => {
                    info!(sets = sets, cards = cards, "Seed import finished");
                }
                Err(err) => {
                    warn!(error = %err.message, "Seed import warning");
                }
            }

            let initial_layout = load_overlay_layout(&db).unwrap_or_default();
            let overlay_controller = Arc::new(OverlayController::new(initial_layout.follow_focus));

            let sync_service =
                Arc::new(CardSyncService::new(paths.clone(), Arc::clone(&db)).map_err(|e| e.message)?);
            let inference_provider: Arc<dyn InferenceProvider> =
                Arc::new(LocalHeuristicInferenceProvider);

            if let Some(overlay) = app.get_webview_window("overlay") {
                apply_click_through_to_window(&overlay, overlay_platform.as_ref(), true);
            }

            let alt_l = Shortcut::new(Some(Modifiers::ALT), Code::KeyL);
            if let Err(err) = app.global_shortcut().register(alt_l) {
                warn!(error = %err, "Failed to register Alt+L global shortcut");
            }

            let shutdown = Arc::new(AtomicBool::new(false));

            let player_log = crate::config::find_player_log(None)
                .unwrap_or_else(|| paths.logs_dir.join("Player.log"));
            let match_service = Arc::new(MatchService::new(
                app.handle().clone(),
                Arc::clone(&db),
                Arc::clone(&shutdown),
                player_log,
            ));
            match_service.start();

            spawn_overlay_polling_loop(
                app.handle().clone(),
                Arc::clone(&overlay_controller),
                Arc::clone(&overlay_platform),
                Arc::clone(&shutdown),
            );

            // 暂无系统托盘：关主窗口即整体退出，避免残留进程锁死 EBWebView。
            if let Some(dashboard) = app.get_webview_window("dashboard") {
                let app_handle = app.handle().clone();
                let shutdown_flag = Arc::clone(&shutdown);
                dashboard.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                        shutdown_flag.store(true, Ordering::Release);
                        app_handle.exit(0);
                    }
                });
            }

            app.manage(AppState {
                paths,
                db,
                sync_service,
                overlay_platform,
                overlay_controller,
                inference_provider,
                match_service,
                shutdown,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            run_health_check,
            get_db_stats,
            sync_local_and_mtgch,
            lookup_card,
            lookup_cards_batch,
            get_live_match_snapshot,
            get_match_deck_view,
            set_match_deck_view,
            toggle_overlay_window,
            set_interactive_hotzones,
            set_manual_open_mana,
            get_draft_calibration,
            save_draft_calibration,
            get_overlay_layout,
            save_overlay_layout,
            set_overlay_edit_mode,
            set_overlay_follow_focus,
            dispatch_overlay_mock_control,
            show_dashboard_window,
            get_app_preferences,
            set_app_preferences,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
