use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::config::AppPaths;
use crate::db::Database;
use crate::engine::deck_builder::BuiltLimitedDeck;
use crate::overlay::manager::OverlayController;
use crate::services::{
    DraftLiveService, LimitedRatingsService, MatchService, MetaSnapshotService, ReplayService,
    ThreatService,
};
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, OverlayPlatform};
use crate::tray_menu::TrayMenuController;

pub struct AppState {
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub sync_service: Arc<CardSyncService>,
    /// Phase 4A：17Lands 限制赛评分缓存（TTL/单飞/失败节流都在服务内部）。
    pub limited_ratings: Arc<LimitedRatingsService>,
    /// Phase 4A-2：威胁/开放费用互动预测缓存（只读本地 SQLite，零网络）。
    pub threat_service: Arc<ThreatService>,
    /// Phase 4B-1：构筑/争锋 Meta 静态快照缓存（manifest-first，启动静默检查）。
    pub meta_snapshot: Arc<MetaSnapshotService>,
    /// Phase 5A-1：live 轮抓态（只读日志；不读历史 DB session）。
    pub draft_live: Arc<DraftLiveService>,
    pub overlay_platform: Arc<dyn OverlayPlatform>,
    pub overlay_controller: Arc<OverlayController>,
    pub inference_provider: Arc<dyn InferenceProvider>,
    /// Owner of the live match state (engine tail, snapshot broadcast, completed-match upsert).
    pub match_service: Arc<MatchService>,
    /// Issue #82 PR 82-2：调试台离线回放（归档列表/导入/帧重建/抢占 live）。
    pub replay_service: Arc<ReplayService>,
    /// Phase 5C-2：最近一次推荐牌组快照（供 overlay 后启水合）。
    pub limited_deck: Mutex<Option<BuiltLimitedDeck>>,
    /// Issue #184：托盘右键菜单状态与文案刷新控制器。
    pub tray_menu: Arc<TrayMenuController>,
    /// Set once when the dashboard window is closing; background loops exit on it.
    pub shutdown: Arc<AtomicBool>,
}
