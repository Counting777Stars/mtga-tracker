use std::time::Duration;

use mtga_tracker_lib::db::{repo, Database};
use mtga_tracker_lib::models::{
    AppPreferences, DraftGridCalibration, GameRectEvent, InteractiveHotzone, LogicalRect,
    ManualOpenManaPayload, OverlayLayoutConfig, PanelAnchor, PhysicalRect, VisibilityEvent,
    LimitedDeckPanelState,
};
use mtga_tracker_lib::overlay::manager::{
    compute_draft_card_rect, compute_effective_click_through, compute_overlay_relative_cursor,
    decide_focus_visibility, is_in_any_hotzone, load_app_preferences, load_draft_calibration,
    load_overlay_layout, point_in_rect, sanitize_hotzones, store_app_preferences,
    store_draft_calibration, store_overlay_layout, store_overlay_layout_preserving_follow_focus,
    validate_app_preferences, validate_draft_calibration, validate_overlay_layout,
    FocusVisibilityAction, MtgaFocusState, OverlayController, SETTINGS_KEY_APP_PREFERENCES,
    SETTINGS_KEY_DRAFT_CALIBRATION, SETTINGS_KEY_OVERLAY_LAYOUT,
};
use mtga_tracker_lib::overlay::win32::StubOverlayPlatform;
use mtga_tracker_lib::traits::OverlayPlatform;

/// 测试临时目录统一落在 `src-tauri/target/tmp`（已 gitignore），不依赖系统 %TEMP%。
fn test_tempdir() -> tempfile::TempDir {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("tmp")
        .join("tests");
    std::fs::create_dir_all(&root).expect("create target/tmp/tests");
    tempfile::Builder::new()
        .tempdir_in(root)
        .expect("create tempdir in target/tmp")
}

#[test]
fn test_click_through_four_state_matrix_and_hotzones() {
    assert!(compute_effective_click_through(false, false));
    assert!(!compute_effective_click_through(false, true));
    assert!(!compute_effective_click_through(true, false));
    assert!(!compute_effective_click_through(true, true));

    let zones = sanitize_hotzones(vec![InteractiveHotzone {
        id: "limited-tricks-controls".to_string(),
        rect: LogicalRect {
            x: 700.0,
            y: 472.0,
            width: 260.0,
            height: 30.0,
        },
    }])
    .expect("valid hotzone");

    assert!(point_in_rect(700.0, 472.0, &zones[0].rect));
    assert!(point_in_rect(960.0, 502.0, &zones[0].rect));
    assert!(!point_in_rect(699.9, 480.0, &zones[0].rect));
    assert!(!point_in_rect(800.0, 503.0, &zones[0].rect));
    assert!(is_in_any_hotzone(820.0, 488.0, &zones));
    assert!(!is_in_any_hotzone(100.0, 100.0, &zones));

    // Phase 3f：单条异常热区改为 warn + 跳过，不再整包拒收（避免一条坏热区
    // 连坐吞掉滚动条/坟场表头）；只有超过总数上限仍整体拒绝。
    let oversized = sanitize_hotzones(vec![InteractiveHotzone {
        id: "hijack".to_string(),
        rect: LogicalRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
    }]);
    assert_eq!(oversized.unwrap().len(), 0);

    let nan_zone = sanitize_hotzones(vec![InteractiveHotzone {
        id: "nan".to_string(),
        rect: LogicalRect {
            x: f64::NAN,
            y: 0.0,
            width: 100.0,
            height: 30.0,
        },
    }]);
    assert_eq!(nan_zone.unwrap().len(), 0);

    let too_many: Vec<InteractiveHotzone> = (0..17)
        .map(|i| InteractiveHotzone {
            id: format!("hz-{i}"),
            rect: LogicalRect {
                x: 10.0,
                y: 10.0,
                width: 40.0,
                height: 20.0,
            },
        })
        .collect();
    assert_eq!(sanitize_hotzones(too_many).unwrap_err().code, "INVALID_INPUT");
}

#[test]
fn test_high_dpi_and_multi_monitor_cursor_normalization() {
    let rect_125 = LogicalRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let (rx, ry, inside) = compute_overlay_relative_cursor((960.0, 540.0), rect_125);
    assert!(inside);
    assert!((rx - 960.0).abs() < 0.001);
    assert!((ry - 540.0).abs() < 0.001);

    let secondary_rect = LogicalRect {
        x: 1920.0,
        y: 120.0,
        width: 1706.67,
        height: 960.0,
    };
    let (sx, sy, s_inside) = compute_overlay_relative_cursor((2120.0, 320.0), secondary_rect);
    assert!(s_inside);
    assert!((sx - 200.0).abs() < 0.001);
    assert!((sy - 200.0).abs() < 0.001);

    let (_, _, out_inside) = compute_overlay_relative_cursor((1800.0, 320.0), secondary_rect);
    assert!(!out_inside);

    // Physical rect retains exact mixed-DPI Win32 device pixels independent of monitor scaling
    let phys = PhysicalRect {
        x: 2400,
        y: 0,
        width: 2880,
        height: 1620,
    };
    let phys_json = serde_json::to_string(&phys).expect("serialize phys");
    assert!(phys_json.contains("\"width\":2880"));
    assert!(phys_json.contains("\"height\":1620"));
}

#[test]
fn test_focus_follow_state_machine_minimized_exit_and_edit_mode() {
    // Offline Mock mode (saw_mtga_window == false): stays visible even with follow_focus=true
    assert_eq!(
        decide_focus_visibility(true, false, MtgaFocusState::NotFound, false, true, false),
        FocusVisibilityAction::NoChange
    );

    // Focusing away from MTGA auto-hides overlay
    assert_eq!(
        decide_focus_visibility(true, false, MtgaFocusState::VisibleUnfocused, true, true, false),
        FocusVisibilityAction::HideAndMarkAutoHidden
    );

    // Minimizing MTGA auto-hides overlay
    assert_eq!(
        decide_focus_visibility(true, false, MtgaFocusState::Minimized, true, true, false),
        FocusVisibilityAction::HideAndMarkAutoHidden
    );

    // MTGA exiting after previously seen auto-hides overlay
    assert_eq!(
        decide_focus_visibility(true, false, MtgaFocusState::NotFound, true, true, false),
        FocusVisibilityAction::HideAndMarkAutoHidden
    );

    // Alt+L edit mode while auto-hidden immediately restores overlay visibility
    assert_eq!(
        decide_focus_visibility(true, true, MtgaFocusState::VisibleUnfocused, true, false, true),
        FocusVisibilityAction::Show
    );

    // Disabling follow_focus while auto-hidden restores overlay visibility
    assert_eq!(
        decide_focus_visibility(false, false, MtgaFocusState::VisibleUnfocused, true, false, true),
        FocusVisibilityAction::Show
    );

    // Returning focus to MTGA while auto-hidden restores overlay visibility
    assert_eq!(
        decide_focus_visibility(true, false, MtgaFocusState::VisibleFocused, true, false, true),
        FocusVisibilityAction::Show
    );
}

#[test]
fn test_draft_pack_alignment_across_16_9_16_10_and_21_9() {
    let platform = StubOverlayPlatform;
    let cal = DraftGridCalibration::default();

    for (ratio_name, rect) in [
        (
            "16:9",
            LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
        ),
        (
            "16:10",
            LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1200.0,
            },
        ),
        (
            "21:9",
            LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 3440.0,
                height: 1440.0,
            },
        ),
    ] {
        let safe = platform.compute_16_9_safe_viewport(rect);
        let safe_ratio = safe.width / safe.height;
        assert!(
            (safe_ratio - 16.0 / 9.0).abs() < 0.01,
            "{ratio_name} safe_viewport must maintain 16:9 aspect"
        );

        for (mode_name, layout) in [
            ("bottom_deck", &cal.layouts.bottom_deck),
            ("right_deck", &cal.layouts.right_deck),
        ] {
            for idx in 0..15 {
                let slot = compute_draft_card_rect(safe, layout, idx);
                assert!(slot.width > 40.0 && slot.height > 80.0);
                assert!(
                    slot.x >= safe.x && slot.x + slot.width <= safe.x + safe.width + 1.0,
                    "{ratio_name} {mode_name} slot {idx} exceeded horizontal safe_viewport"
                );
                assert!(
                    slot.y >= safe.y && slot.y + slot.height <= safe.y + safe.height + 1.0,
                    "{ratio_name} {mode_name} slot {idx} exceeded vertical safe_viewport"
                );
            }
        }
    }
}

#[test]
fn test_calibration_and_layout_persistence_validation_and_camel_case_ipc() {
    let tmp = test_tempdir();
    let db = Database::open(&tmp.path().join("phase2.sqlite")).expect("open db");

    let def_cal = load_draft_calibration(&db).expect("load default cal");
    assert_eq!(def_cal.active_mode, "bottom_deck");
    assert_eq!(def_cal.layouts.bottom_deck.cols, 8);
    assert_eq!(def_cal.layouts.right_deck.cols, 5);

    let cal_json = serde_json::to_string(&def_cal).expect("serialize cal");
    assert!(cal_json.contains("\"activeMode\":\"bottom_deck\""));
    assert!(cal_json.contains("\"frameHighlightMode\":\"top3\""));
    assert!(cal_json.contains("\"bottom_deck\":{"));
    assert!(cal_json.contains("\"right_deck\":{"));
    assert!(cal_json.contains("\"cardW\":"));
    assert!(cal_json.contains("\"cardH\":"));

    let mut custom_cal = def_cal.clone();
    custom_cal.active_mode = "right_deck".to_string();
    custom_cal.frame_highlight_mode = "top1".to_string();
    custom_cal.layouts.right_deck.x0 = 0.145;
    store_draft_calibration(&db, &custom_cal).expect("save custom cal");
    let reloaded_cal = load_draft_calibration(&db).expect("reload custom cal");
    assert_eq!(reloaded_cal, custom_cal);

    // Corrupted JSON or invalid activeMode in DB must gracefully fall back to defaults on load
    repo::set_setting(&db, SETTINGS_KEY_DRAFT_CALIBRATION, "{\"activeMode\":\"bad\"}").unwrap();
    assert_eq!(
        load_draft_calibration(&db).expect("fallback cal"),
        DraftGridCalibration::default()
    );
    repo::set_setting(&db, SETTINGS_KEY_OVERLAY_LAYOUT, "not-valid-json").unwrap();
    assert_eq!(
        load_overlay_layout(&db).expect("fallback layout"),
        OverlayLayoutConfig::default()
    );

    let mut bad_cal = custom_cal.clone();
    bad_cal.active_mode = "unknown".to_string();
    assert_eq!(
        validate_draft_calibration(&bad_cal).unwrap_err().code,
        "INVALID_INPUT"
    );
    let mut nan_cal = custom_cal;
    nan_cal.layouts.bottom_deck.x0 = f64::NAN;
    assert_eq!(
        validate_draft_calibration(&nan_cal).unwrap_err().code,
        "INVALID_INPUT"
    );

    let custom_layout = OverlayLayoutConfig {
        card_scale: 1.15,
        follow_focus: true,
        player_deck: PanelAnchor { x: 1020.0, y: 64.0 },
        opponent: PanelAnchor { x: 24.0, y: 72.0 },
                draft_brief: PanelAnchor { x: 20.0, y: 60.0 },
                waiting_status: PanelAnchor { x: 151.0, y: 45.0 },
                limited_deck: PanelAnchor { x: 900.0, y: 100.0 },
                limited_deck_panel: LimitedDeckPanelState::default(),
    };
    store_overlay_layout(&db, &custom_layout).expect("save layout");
    assert_eq!(load_overlay_layout(&db).expect("reload layout"), custom_layout);

    // P2-1b: Full-snapshot layout save with stale `follow_focus: false` must preserve DB `follow_focus: true`
    let mut stale_snapshot = custom_layout.clone();
    stale_snapshot.follow_focus = false;
    stale_snapshot.player_deck = PanelAnchor { x: 1111.0, y: 88.0 };
    let merged_layout =
        store_overlay_layout_preserving_follow_focus(&db, &stale_snapshot).expect("preserve follow");
    assert!(
        merged_layout.follow_focus,
        "full-snapshot save must preserve DB follow_focus=true"
    );
    assert_eq!(merged_layout.player_deck, PanelAnchor { x: 1111.0, y: 88.0 });
    assert_eq!(load_overlay_layout(&db).expect("reload merged"), merged_layout);

    let mut bad_layout = custom_layout;
    bad_layout.card_scale = 2.0;
    assert_eq!(
        validate_overlay_layout(&bad_layout).unwrap_err().code,
        "INVALID_INPUT"
    );

    let controller = OverlayController::new(true);
    assert!(!controller.is_edit_mode());
    assert!(controller.toggle_edit_mode());
    assert!(controller.is_edit_mode());
    // P3-4: Debounced hotkey suppresses immediate repeat within 250ms, then allows after min_gap=0
    assert_eq!(
        controller.try_toggle_edit_mode_debounced(Duration::from_millis(250)),
        Some(false)
    );
    assert_eq!(
        controller.try_toggle_edit_mode_debounced(Duration::from_millis(250)),
        None
    );
    assert_eq!(
        controller.try_toggle_edit_mode_debounced(Duration::ZERO),
        Some(true)
    );

    let mut mana = ManualOpenManaPayload::default();
    mana.enabled = true;
    mana.total = 3;
    mana.colors.insert("U".to_string(), 2);
    mana.colors.insert("W".to_string(), 1);
    let mana_json = serde_json::to_value(&mana).expect("serialize mana payload");
    assert_eq!(mana_json["total"], 3);
    assert_eq!(mana_json["colors"]["U"], 2);
    assert_eq!(mana_json["enabled"], true);

    let gr = GameRectEvent {
        x: 0.0,
        y: 0.0,
        width: 2560.0,
        height: 1080.0,
        safe_viewport: LogicalRect {
            x: 320.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
        scale_factor: 1.25,
        focused: true,
    };
    let gr_json = serde_json::to_string(&gr).expect("serialize game rect");
    assert!(gr_json.contains("\"safeViewport\""));
    assert!(gr_json.contains("\"scaleFactor\":1.25"));

    let vis_json = serde_json::to_string(&VisibilityEvent { visible: true }).unwrap();
    assert_eq!(vis_json, "{\"visible\":true}");

    // AppPreferences persistence, validation, and corrupt-fallback tests
    let def_prefs = load_app_preferences(&db).expect("load default prefs");
    assert_eq!(def_prefs, AppPreferences::default());
    let custom_prefs = AppPreferences {
        locale: "en-US".to_string(),
        preferred_art_lang: "en".to_string(),
                show_overlay_on_start: false,
        auto_show_on_match: true,
            replay_auto_archive: true,
            replay_archive_dir: None,
            replay_max_matches: 30,
            replay_max_bytes: 50 * 1024 * 1024,
        developer_mode: false,
    };
    store_app_preferences(&db, &custom_prefs).expect("save custom prefs");
    assert_eq!(
        load_app_preferences(&db).expect("reload prefs"),
        custom_prefs
    );
    let prefs_json = serde_json::to_string(&custom_prefs).unwrap();
    assert!(prefs_json.contains("\"preferredArtLang\":\"en\""));

    assert_eq!(
        validate_app_preferences(&AppPreferences {
            locale: "fr-FR".to_string(),
            preferred_art_lang: "zh".to_string(),
                        show_overlay_on_start: false,
            auto_show_on_match: true,
            replay_auto_archive: true,
            replay_archive_dir: None,
            replay_max_matches: 30,
            replay_max_bytes: 50 * 1024 * 1024,
            developer_mode: false,
        })
        .unwrap_err()
        .code,
        "INVALID_INPUT"
    );
    assert_eq!(
        validate_app_preferences(&AppPreferences {
            locale: "zh-CN".to_string(),
            preferred_art_lang: "jp".to_string(),
                        show_overlay_on_start: false,
            auto_show_on_match: true,
            replay_auto_archive: true,
            replay_archive_dir: None,
            replay_max_matches: 30,
            replay_max_bytes: 50 * 1024 * 1024,
            developer_mode: false,
        })
        .unwrap_err()
        .code,
        "INVALID_INPUT"
    );
    repo::set_setting(&db, SETTINGS_KEY_APP_PREFERENCES, "{bad").unwrap();
    assert_eq!(
        load_app_preferences(&db).expect("corrupt prefs fallback"),
        AppPreferences::default()
    );
}
