use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::config::AppPaths;
use crate::db::Database;
use crate::overlay::manager::OverlayController;
use crate::services::MatchService;
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, OverlayPlatform};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub sync_service: Arc<CardSyncService>,
    pub overlay_platform: Arc<dyn OverlayPlatform>,
    pub overlay_controller: Arc<OverlayController>,
    pub inference_provider: Arc<dyn InferenceProvider>,
    /// Owner of the live match state (engine tail, snapshot broadcast, completed-match upsert).
    pub match_service: Arc<MatchService>,
    /// Set once when the dashboard window is closing; background loops exit on it.
    pub shutdown: Arc<AtomicBool>,
}
