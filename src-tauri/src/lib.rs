pub mod commands;
pub mod config;
pub mod db;
pub mod engine;
pub mod error;
pub mod log_parser;
pub mod logging;
pub mod migration;
pub mod models;
pub mod models_prefs;
pub mod overlay;
pub mod services;
pub mod state;
pub mod sync;
pub mod traits;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_shell::ShellExt;
use tracing::{info, warn};

use crate::commands::{
    dispatch_overlay_mock_control, exit_app, get_app_preferences, get_db_stats,
    get_draft_calibration, get_live_match_snapshot, get_limited_ratings_status,
    get_match_deck_view, get_meta_snapshot_status,
    get_export_dir, get_overlay_appearance, get_overlay_layout,
    lookup_card, lookup_cards_batch, open_export_dir, preview_draft_log_replay,
    replay_archive_overview, replay_clear_archive, replay_control_state, replay_current_frame,
    replay_delete_entry, replay_get_settings, replay_import_log, replay_open_archive_dir,
    replay_pause, replay_play, replay_save_settings, replay_seek, replay_set_speed,
    replay_set_sync_overlay, replay_start_archive, replay_start_import, replay_step, replay_stop,
    replay_toggle_play,
    request_overlay_match_autoshow,
    retry_missing_card_images,
    run_health_check, save_draft_calibration,
    save_export_file,
    save_overlay_appearance, save_overlay_layout,
    set_app_preferences, set_export_dir, set_interactive_hotzones, set_manual_open_mana,
    set_match_deck_view, set_meta_snapshot_url,
    set_selected_archetype,
    set_overlay_edit_mode, set_overlay_follow_focus, show_dashboard_window, sync_limited_set,
    sync_local_and_mtgch, sync_meta_snapshot,
    toggle_overlay_window,
};
use crate::config::AppPaths;
use crate::db::repo;
use crate::db::Database;
use crate::logging::init_logging;
use crate::overlay::manager::{
    apply_click_through_to_window, apply_edit_mode_and_notify, load_overlay_layout,
    show_and_align_overlay, OverlayController,
};
use crate::overlay::poll_loop::spawn_overlay_polling_loop;
use crate::overlay::win32::create_overlay_platform;
use crate::services::{
    LimitedRatingsService, MatchService, MetaSnapshotService, ReplayService, ThreatService,
};
use crate::state::AppState;
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, LocalHeuristicInferenceProvider, OverlayPlatform};

#[cfg(debug_assertions)]
fn dev_seed_dir() -> Option<PathBuf> {
    Some(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("seed"),
    )
}

/// 发行版不允许把构建机绝对路径编入二进制（Issue #14-B6）：release 下无源码树回退。
#[cfg(not(debug_assertions))]
fn dev_seed_dir() -> Option<PathBuf> {
    None
}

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
    dev_seed_dir().unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    {
        // H1：阻止 Chromium 对透明置顶 overlay 做原生遮挡降频/暂停（Phase 3d 闪烁兜底）。
        let key = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
        let flag = "--disable-features=CalculateNativeWinOcclusion";
        let current = std::env::var(key).unwrap_or_default();
        if !current.contains("CalculateNativeWinOcclusion") {
            let merged = if current.trim().is_empty() {
                flag.to_string()
            } else {
                format!("{current} {flag}")
            };
            std::env::set_var(key, merged);
        }
    }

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
        .plugin(tauri_plugin_dialog::init())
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
            // Issue #40：标识改名后，在 DB/日志初始化前把旧 %APPDATA% 目录幂等迁移到新目录。
            let migration_outcome = migration::migrate_legacy_app_data(&app_data_dir);
            let seed_dir = resolve_seed_dir(app);
            let paths = AppPaths::from_base_dir(app_data_dir, seed_dir);

            init_logging(&paths.logs_dir);
            info!("MTGA Tracker booting");
            migration::log_migration_outcome(&migration_outcome);
            if paths.seed_dir.as_os_str().is_empty() {
                warn!("seed dir unavailable in release build; skipping bundled seed import");
            }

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
            // Phase 4A-1：17Lands 评分缓存服务（不自动联网；由命令/后续阶段触发）。
            let limited_ratings =
                Arc::new(LimitedRatingsService::new(Arc::clone(&db)).map_err(|e| e.message)?);
            // Phase 4A-2：威胁/开放费用互动预测缓存（只读 SQLite，跟随对局线程）。
            let threat_service = Arc::new(ThreatService::new(Arc::clone(&db)));
            // Phase 4B-1：Meta 静态快照缓存（启动静默检查；无网络时保留 stale 缓存）。
            let meta_snapshot =
                Arc::new(MetaSnapshotService::new(Arc::clone(&db)).map_err(|e| e.message)?);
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
            // Issue #82 PR 82-2：调试台回放服务（只读，独立于 live 通道）。
            let replay_service = Arc::new(ReplayService::new(
                app.handle().clone(),
                Arc::clone(&db),
                paths.app_data_dir.join("replays"),
                Arc::clone(&threat_service),
                Arc::clone(&shutdown),
            ));
            let match_service = Arc::new(MatchService::new(
                app.handle().clone(),
                Arc::clone(&db),
                Arc::clone(&shutdown),
                player_log,
                paths.app_data_dir.join("replays"),
                Arc::clone(&replay_service),
                Arc::clone(&threat_service),
                Arc::clone(&meta_snapshot),
            ));
            match_service.start();

            spawn_overlay_polling_loop(
                app.handle().clone(),
                Arc::clone(&overlay_controller),
                Arc::clone(&overlay_platform),
                Arc::clone(&shutdown),
            );

            // D-Q4：启动即显示（默认关闭）；编辑态/MTGA 聚焦会另行自动显示。
            let show_overlay_on_start = repo::get_setting(&db, "app_preferences")
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str::<crate::models::AppPreferences>(&raw).ok())
                .map(|prefs| prefs.show_overlay_on_start)
                .unwrap_or(false);
            overlay_controller.set_show_overlay_on_start(show_overlay_on_start);
            if show_overlay_on_start {
                if let Some(overlay) = app.get_webview_window("overlay") {
                    let _ = show_and_align_overlay(
                        app.handle(),
                        &overlay,
                        &overlay_controller,
                        overlay_platform.as_ref(),
                    );
                }
            }

            // D6/Q1：关窗 = 最小化到托盘；真正退出走托盘菜单或 Dashboard 顶栏按钮。
            // 托盘创建失败时退回"关窗即退出"，避免用户把窗口藏起来后无法唤回。
            let tray_zh = repo::get_setting(&db, "app_preferences")
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str::<crate::models::AppPreferences>(&raw).ok())
                .map(|prefs| prefs.locale.starts_with("zh"))
                .unwrap_or(true);
            let tray_ready = match build_tray(
                app.handle(),
                Arc::clone(&shutdown),
                Arc::clone(&overlay_controller),
                Arc::clone(&overlay_platform),
                tray_zh,
            ) {
                Ok(()) => true,
                Err(err) => {
                    warn!(error = %err, "failed to create tray icon; falling back to exit-on-close");
                    false
                }
            };
            if let Some(dashboard) = app.get_webview_window("dashboard") {
                let app_handle = app.handle().clone();
                let close_shutdown = Arc::clone(&shutdown);
                dashboard.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        if tray_ready {
                            api.prevent_close();
                            if let Some(window) = app_handle.get_webview_window("dashboard") {
                                let _ = window.hide();
                            }
                        } else {
                            close_shutdown.store(true, Ordering::Release);
                            app_handle.exit(0);
                        }
                    }
                });
            }

            app.manage(AppState {
                paths,
                db,
                sync_service,
                limited_ratings,
                threat_service,
                meta_snapshot: Arc::clone(&meta_snapshot),
                overlay_platform,
                overlay_controller,
                inference_provider,
                match_service,
                replay_service,
                shutdown,
            });
            // Phase 4B-1：后台静默检查 manifest，不阻塞窗口显示；失败只落状态。
            let meta_startup = Arc::clone(&meta_snapshot);
            tauri::async_runtime::spawn(async move {
                meta_startup.silent_check().await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            run_health_check,
            get_db_stats,
            sync_local_and_mtgch,
            get_limited_ratings_status,
            sync_limited_set,
            get_meta_snapshot_status,
            sync_meta_snapshot,
            set_meta_snapshot_url,
            set_selected_archetype,
            retry_missing_card_images,
            lookup_card,
            lookup_cards_batch,
            preview_draft_log_replay,
            replay_archive_overview,
            replay_delete_entry,
            replay_clear_archive,
            replay_import_log,
            replay_start_archive,
            replay_start_import,
            replay_play,
            replay_pause,
            replay_toggle_play,
            replay_step,
            replay_seek,
            replay_set_speed,
            replay_set_sync_overlay,
            replay_stop,
            replay_control_state,
            replay_current_frame,
            replay_get_settings,
            replay_save_settings,
            replay_open_archive_dir,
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
            request_overlay_match_autoshow,
            dispatch_overlay_mock_control,
            show_dashboard_window,
            get_app_preferences,
            set_app_preferences,
            get_overlay_appearance,
            save_overlay_appearance,
            get_export_dir,
            set_export_dir,
            save_export_file,
            open_export_dir,
            exit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}


/// System tray (D6): left click opens the dashboard, right click shows the menu, and the only
/// ways to actually exit are the tray "退出应用" item or the Dashboard quit button.
fn build_tray(
    app: &tauri::AppHandle,
    shutdown: Arc<AtomicBool>,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
    zh: bool,
) -> tauri::Result<()> {
    // D6：菜单文案按启动时 locale 固定，不做运行期热重建。
    let labels = if zh {
        [
            "打开主面板",
            "显示 / 隐藏悬浮窗",
            "锁定 / 解锁编辑态 (Alt+L)",
            "打开数据目录",
            "打开日志目录",
            "退出应用",
        ]
    } else {
        [
            "Open dashboard",
            "Show / hide overlay",
            "Lock / unlock edit mode (Alt+L)",
            "Open data folder",
            "Open logs folder",
            "Quit",
        ]
    };
    let open_dashboard = MenuItem::with_id(app, "open_dashboard", labels[0], true, None::<&str>)?;
    let toggle_overlay =
        MenuItem::with_id(app, "toggle_overlay", labels[1], true, None::<&str>)?;
    let toggle_edit = MenuItem::with_id(app, "toggle_edit", labels[2], true, None::<&str>)?;
    let open_data = MenuItem::with_id(app, "open_data", labels[3], true, None::<&str>)?;
    let open_logs = MenuItem::with_id(app, "open_logs", labels[4], true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", labels[5], true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open_dashboard,
            &toggle_overlay,
            &toggle_edit,
            &open_data,
            &open_logs,
            &quit,
        ],
    )?;

    let menu_shutdown = Arc::clone(&shutdown);
    let menu_controller = Arc::clone(&controller);
    let menu_platform = Arc::clone(&platform);
    let mut builder = TrayIconBuilder::with_id("mtga-tracker-tray")
        .tooltip("MTGA Tracker")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open_dashboard" => focus_dashboard(app),
            "toggle_overlay" => toggle_overlay_visibility(app, &menu_controller),
            "toggle_edit" => {
                let next = !menu_controller.is_edit_mode();
                apply_edit_mode_and_notify(app, &menu_controller, menu_platform.as_ref(), next);
            }
            "open_data" => open_app_dir(app, false),
            "open_logs" => open_app_dir(app, true),
            "quit" => {
                menu_shutdown.store(true, Ordering::Release);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_dashboard(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn focus_dashboard(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("dashboard") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_overlay_visibility(app: &tauri::AppHandle, controller: &Arc<OverlayController>) {
    if let Some(window) = app.get_webview_window("overlay") {
        if window.is_visible().unwrap_or(false) {
            controller.set_user_manually_hidden(true);
            let _ = window.hide();
        } else {
            controller.set_user_manually_hidden(false);
            let _ = show_and_align_overlay(
                app,
                &window,
                controller,
                // 托盘没有 platform 句柄：直接用窗口 show 兜底。
                app.state::<AppState>().overlay_platform.as_ref(),
            );
        }
    }
}

// plugin-shell `open` is deprecated upstream in favour of tauri-plugin-opener;
// keeping it avoids adding a new permission surface just to open two folders.
#[allow(deprecated)]
fn open_app_dir(app: &tauri::AppHandle, logs: bool) {
    let Ok(base) = app.path().app_data_dir() else {
        return;
    };
    let target = if logs { base.join("logs") } else { base };
    let _ = app.shell().open(target.to_string_lossy().to_string(), None);
}
