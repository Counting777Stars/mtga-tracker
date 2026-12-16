use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
#[allow(deprecated)]
use tauri_plugin_shell::ShellExt;

use crate::overlay::manager::{hide_overlay_and_reset, show_and_align_overlay, OverlayController};
use crate::state::AppState;
use crate::tray_health;
use crate::traits::OverlayPlatform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayActivity {
    Idle,
    Match,
    Draft,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayAccountSummary {
    pub display_name: Option<String>,
    pub tier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuState {
    pub zh: bool,
    pub account: TrayAccountSummary,
    pub activity: TrayActivity,
    pub dashboard_shown: bool,
    pub overlay_visible: bool,
    pub overlay_edit_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuLabels {
    pub account: String,
    pub status: String,
    pub dashboard: String,
    pub overlay: String,
    pub edit: String,
    pub open_data: String,
    pub open_logs: String,
    pub quit: String,
}

pub fn compute_labels(state: &TrayMenuState) -> TrayMenuLabels {
    let account = match state.account.display_name.as_deref() {
        Some(name) if !name.trim().is_empty() => match state.account.tier.as_deref() {
            Some(tier) if !tier.trim().is_empty() => {
                if state.zh {
                    format!("账号：{name} ({tier})")
                } else {
                    format!("Account: {name} ({tier})")
                }
            }
            _ => {
                if state.zh {
                    format!("账号：{name}")
                } else {
                    format!("Account: {name}")
                }
            }
        },
        _ => {
            if state.zh {
                "账号：游客模式（本地）".to_string()
            } else {
                "Account: Guest (Local)".to_string()
            }
        }
    };

    let status = match (state.zh, state.activity) {
        (true, TrayActivity::Idle) => "状态：等待 MTGA",
        (true, TrayActivity::Match) => "状态：对局追踪中",
        (true, TrayActivity::Draft) => "状态：轮抓选牌中",
        (false, TrayActivity::Idle) => "Status: Waiting for MTGA",
        (false, TrayActivity::Match) => "Status: Tracking match",
        (false, TrayActivity::Draft) => "Status: Tracking draft",
    }
    .to_string();

    let dashboard = match (state.zh, state.dashboard_shown) {
        (true, true) => "隐藏主面板",
        (true, false) => "显示主面板",
        (false, true) => "Hide dashboard",
        (false, false) => "Show dashboard",
    }
    .to_string();

    let overlay = match (state.zh, state.overlay_visible) {
        (true, true) => "隐藏悬浮窗",
        (true, false) => "显示悬浮窗",
        (false, true) => "Hide overlay",
        (false, false) => "Show overlay",
    }
    .to_string();

    let edit = match (state.zh, state.overlay_edit_mode) {
        (true, true) => "锁定悬浮窗 (Alt+L)",
        (true, false) => "解锁悬浮窗编辑 (Alt+L)",
        (false, true) => "Lock overlay (Alt+L)",
        (false, false) => "Unlock overlay edit (Alt+L)",
    }
    .to_string();

    let (open_data, open_logs, quit) = if state.zh {
        ("打开数据目录", "打开日志目录", "退出应用")
    } else {
        ("Open data folder", "Open logs folder", "Quit")
    };

    TrayMenuLabels {
        account,
        status,
        dashboard,
        overlay,
        edit,
        open_data: open_data.to_string(),
        open_logs: open_logs.to_string(),
        quit: quit.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LabelDiff {
    account: Option<String>,
    status: Option<String>,
    dashboard: Option<String>,
    overlay: Option<String>,
    edit: Option<String>,
    open_data: Option<String>,
    open_logs: Option<String>,
    quit: Option<String>,
}

impl LabelDiff {
    fn between(prev: &TrayMenuLabels, next: &TrayMenuLabels) -> Option<Self> {
        let diff = Self {
            account: (prev.account != next.account).then(|| next.account.clone()),
            status: (prev.status != next.status).then(|| next.status.clone()),
            dashboard: (prev.dashboard != next.dashboard).then(|| next.dashboard.clone()),
            overlay: (prev.overlay != next.overlay).then(|| next.overlay.clone()),
            edit: (prev.edit != next.edit).then(|| next.edit.clone()),
            open_data: (prev.open_data != next.open_data).then(|| next.open_data.clone()),
            open_logs: (prev.open_logs != next.open_logs).then(|| next.open_logs.clone()),
            quit: (prev.quit != next.quit).then(|| next.quit.clone()),
        };
        if diff.account.is_none()
            && diff.status.is_none()
            && diff.dashboard.is_none()
            && diff.overlay.is_none()
            && diff.edit.is_none()
            && diff.open_data.is_none()
            && diff.open_logs.is_none()
            && diff.quit.is_none()
        {
            None
        } else {
            Some(diff)
        }
    }
}

struct TrayMenuHandles {
    account: MenuItem<tauri::Wry>,
    status: MenuItem<tauri::Wry>,
    dashboard: MenuItem<tauri::Wry>,
    overlay: MenuItem<tauri::Wry>,
    edit: MenuItem<tauri::Wry>,
    open_data: MenuItem<tauri::Wry>,
    open_logs: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    last_labels: TrayMenuLabels,
}

impl TrayMenuHandles {
    fn apply_diff(&self, diff: &LabelDiff) {
        if let Some(text) = diff.account.as_deref() {
            let _ = self.account.set_text(text);
        }
        if let Some(text) = diff.status.as_deref() {
            let _ = self.status.set_text(text);
        }
        if let Some(text) = diff.dashboard.as_deref() {
            let _ = self.dashboard.set_text(text);
        }
        if let Some(text) = diff.overlay.as_deref() {
            let _ = self.overlay.set_text(text);
        }
        if let Some(text) = diff.edit.as_deref() {
            let _ = self.edit.set_text(text);
        }
        if let Some(text) = diff.open_data.as_deref() {
            let _ = self.open_data.set_text(text);
        }
        if let Some(text) = diff.open_logs.as_deref() {
            let _ = self.open_logs.set_text(text);
        }
        if let Some(text) = diff.quit.as_deref() {
            let _ = self.quit.set_text(text);
        }
    }
}

pub struct TrayMenuController {
    zh: AtomicBool,
    tray_ready: Arc<AtomicBool>,
    handles: Mutex<Option<TrayMenuHandles>>,
}

impl TrayMenuController {
    pub fn new(zh: bool) -> Self {
        Self {
            zh: AtomicBool::new(zh),
            tray_ready: Arc::new(AtomicBool::new(false)),
            handles: Mutex::new(None),
        }
    }

    pub fn ready_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.tray_ready)
    }

    pub fn is_zh(&self) -> bool {
        self.zh.load(Ordering::Acquire)
    }

    pub fn set_zh(&self, zh: bool) {
        self.zh.store(zh, Ordering::Release);
    }
}

pub fn build_tray(
    app: &AppHandle,
    shutdown: Arc<AtomicBool>,
    controller: Arc<OverlayController>,
    platform: Arc<dyn OverlayPlatform>,
    tray_menu: Arc<TrayMenuController>,
) -> tauri::Result<()> {
    let initial_state = TrayMenuState {
        zh: tray_menu.is_zh(),
        account: TrayAccountSummary::default(),
        activity: TrayActivity::Idle,
        dashboard_shown: app
            .get_webview_window("dashboard")
            .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
            .unwrap_or(true),
        overlay_visible: app
            .get_webview_window("overlay")
            .map(|w| w.is_visible().unwrap_or(false))
            .unwrap_or(false),
        overlay_edit_mode: controller.is_edit_mode(),
    };
    let labels = compute_labels(&initial_state);

    let account = MenuItem::with_id(app, "account_info", &labels.account, false, None::<&str>)?;
    let status = MenuItem::with_id(app, "tracker_status", &labels.status, false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_dashboard =
        MenuItem::with_id(app, "toggle_dashboard", &labels.dashboard, true, None::<&str>)?;
    let toggle_overlay =
        MenuItem::with_id(app, "toggle_overlay", &labels.overlay, true, None::<&str>)?;
    let toggle_edit = MenuItem::with_id(app, "toggle_edit", &labels.edit, true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let open_data = MenuItem::with_id(app, "open_data", &labels.open_data, true, None::<&str>)?;
    let open_logs = MenuItem::with_id(app, "open_logs", &labels.open_logs, true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", &labels.quit, true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &account,
            &status,
            &sep1,
            &toggle_dashboard,
            &toggle_overlay,
            &toggle_edit,
            &sep2,
            &open_data,
            &open_logs,
            &sep3,
            &quit,
        ],
    )?;

    if let Ok(mut guard) = tray_menu.handles.lock() {
        *guard = Some(TrayMenuHandles {
            account,
            status,
            dashboard: toggle_dashboard,
            overlay: toggle_overlay,
            edit: toggle_edit,
            open_data,
            open_logs,
            quit,
            last_labels: labels,
        });
    }

    let menu_shutdown = Arc::clone(&shutdown);
    let menu_controller = Arc::clone(&controller);
    let menu_platform = Arc::clone(&platform);
    let menu_tray = Arc::clone(&tray_menu);
    let mut builder = TrayIconBuilder::with_id(tray_health::ID)
        .tooltip("MTGA Tracker")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "toggle_dashboard" => {
                toggle_dashboard_visibility(app, &menu_tray);
                refresh(app);
            }
            "toggle_overlay" => {
                toggle_overlay_visibility(app, &menu_controller, menu_platform.as_ref());
                refresh(app);
            }
            "toggle_edit" => {
                let next = !menu_controller.is_edit_mode();
                crate::overlay::manager::apply_edit_mode_and_notify(
                    app,
                    &menu_controller,
                    menu_platform.as_ref(),
                    next,
                );
                refresh(app);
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
                refresh(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn refresh(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let activity = if state.draft_live.is_active() {
        TrayActivity::Draft
    } else if state.match_service.is_in_match() {
        TrayActivity::Match
    } else {
        TrayActivity::Idle
    };
    let dashboard_shown = app
        .get_webview_window("dashboard")
        .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false);
    let overlay_visible = app
        .get_webview_window("overlay")
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false);
    let menu_state = TrayMenuState {
        zh: state.tray_menu.is_zh(),
        account: TrayAccountSummary::default(),
        activity,
        dashboard_shown,
        overlay_visible,
        overlay_edit_mode: state.overlay_controller.is_edit_mode(),
    };
    let next = compute_labels(&menu_state);
    let diff = {
        let Ok(mut guard) = state.tray_menu.handles.lock() else {
            return;
        };
        let Some(handles) = guard.as_mut() else {
            return;
        };
        let Some(diff) = LabelDiff::between(&handles.last_labels, &next) else {
            return;
        };
        handles.last_labels = next;
        diff
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(app_state) = handle.try_state::<AppState>() {
            if let Ok(guard) = app_state.tray_menu.handles.lock() {
                if let Some(handles) = guard.as_ref() {
                    handles.apply_diff(&diff);
                }
            }
        }
    });
}

fn focus_dashboard(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("dashboard") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_dashboard_visibility(app: &AppHandle, tray_menu: &TrayMenuController) {
    let Some(window) = app.get_webview_window("dashboard") else {
        return;
    };
    let shown = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    if shown {
        // Guardrail #155: never hide the dashboard when tray icon availability probe fails.
        if tray_health::probe(app, &tray_menu.ready_flag()) {
            let _ = window.hide();
        }
    } else {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_overlay_visibility(
    app: &AppHandle,
    controller: &Arc<OverlayController>,
    platform: &dyn OverlayPlatform,
) {
    if let Some(window) = app.get_webview_window("overlay") {
        if window.is_visible().unwrap_or(false) {
            controller.set_user_manually_hidden(true);
            let _ = hide_overlay_and_reset(app, &window, controller, platform, false);
        } else {
            controller.set_user_manually_hidden(false);
            let _ = show_and_align_overlay(app, &window, controller, platform);
        }
    }
}

#[allow(deprecated)]
fn open_app_dir(app: &AppHandle, logs: bool) {
    let Ok(base) = app.path().app_data_dir() else {
        return;
    };
    let target = if logs { base.join("logs") } else { base };
    let _ = app.shell().open(target.to_string_lossy().to_string(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_state(zh: bool) -> TrayMenuState {
        TrayMenuState {
            zh,
            account: TrayAccountSummary::default(),
            activity: TrayActivity::Idle,
            dashboard_shown: true,
            overlay_visible: false,
            overlay_edit_mode: false,
        }
    }

    #[test]
    fn guest_placeholder_and_status_matrix_are_honest_and_bilingual() {
        let zh_idle = compute_labels(&base_state(true));
        assert_eq!(zh_idle.account, "账号：游客模式（本地）");
        assert_eq!(zh_idle.status, "状态：等待 MTGA");
        assert_eq!(zh_idle.dashboard, "隐藏主面板");
        assert_eq!(zh_idle.overlay, "显示悬浮窗");
        assert_eq!(zh_idle.edit, "解锁悬浮窗编辑 (Alt+L)");

        let mut zh_active = base_state(true);
        zh_active.activity = TrayActivity::Draft;
        zh_active.dashboard_shown = false;
        zh_active.overlay_visible = true;
        zh_active.overlay_edit_mode = true;
        let zh_draft = compute_labels(&zh_active);
        assert_eq!(zh_draft.status, "状态：轮抓选牌中");
        assert_eq!(zh_draft.dashboard, "显示主面板");
        assert_eq!(zh_draft.overlay, "隐藏悬浮窗");
        assert_eq!(zh_draft.edit, "锁定悬浮窗 (Alt+L)");

        let mut en_match = base_state(false);
        en_match.activity = TrayActivity::Match;
        en_match.dashboard_shown = false;
        en_match.overlay_visible = true;
        en_match.overlay_edit_mode = true;
        let en = compute_labels(&en_match);
        assert_eq!(en.account, "Account: Guest (Local)");
        assert_eq!(en.status, "Status: Tracking match");
        assert_eq!(en.dashboard, "Show dashboard");
        assert_eq!(en.overlay, "Hide overlay");
        assert_eq!(en.edit, "Lock overlay (Alt+L)");
        assert_eq!(en.quit, "Quit");
    }

    #[test]
    fn label_diff_skips_unchanged_and_tracks_only_changed_items() {
        let first = compute_labels(&base_state(true));
        assert!(LabelDiff::between(&first, &first).is_none());

        let mut next_state = base_state(true);
        next_state.overlay_visible = true;
        next_state.activity = TrayActivity::Match;
        let next = compute_labels(&next_state);
        let diff = LabelDiff::between(&first, &next).expect("expected diff");
        assert_eq!(diff.status.as_deref(), Some("状态：对局追踪中"));
        assert_eq!(diff.overlay.as_deref(), Some("隐藏悬浮窗"));
        assert!(diff.account.is_none());
        assert!(diff.dashboard.is_none());
        assert!(diff.edit.is_none());
        assert!(diff.quit.is_none());
    }
}
