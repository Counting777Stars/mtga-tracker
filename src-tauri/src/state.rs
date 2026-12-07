use std::sync::Arc;

use crate::config::AppPaths;
use crate::db::Database;
use crate::overlay::manager::OverlayController;
use crate::sync::CardSyncService;
use crate::traits::{InferenceProvider, OverlayPlatform};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub sync_service: Arc<CardSyncService>,
    pub overlay_platform: Arc<dyn OverlayPlatform>,
    pub overlay_controller: Arc<OverlayController>,
    pub inference_provider: Arc<dyn InferenceProvider>,
}
