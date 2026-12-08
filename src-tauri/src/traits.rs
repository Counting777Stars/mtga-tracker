use async_trait::async_trait;

use crate::db::Database;
use crate::error::AppError;
use crate::models::{
    DeckBuildRequest, DeckBuildResult, DeckGuideRequest, DraftScoreItem, DraftScoreRequest,
    GameWindowMetrics, LogicalRect, PhysicalRect, ProviderCardData,
};

/// Abstracts card metadata sources (local `.mtga`, `mtgch.com`, Scryfall, etc.)
/// so upstream sources can be swapped or extended without touching core business logic.
#[async_trait]
pub trait CardDataProvider: Send + Sync {
    fn provider_name(&self) -> &'static str;

    fn supports_arena_id_lookup(&self) -> bool {
        true
    }

    async fn fetch_card_by_arena_id(
        &self,
        arena_id: i64,
    ) -> Result<Option<ProviderCardData>, AppError>;

    async fn fetch_card_by_name(&self, en_name: &str) -> Result<Option<ProviderCardData>, AppError>;

    async fn fetch_set_cards(&self, set_code: &str) -> Result<Vec<ProviderCardData>, AppError>;
}

/// Abstracts localized set catalog synchronization (e.g. `mtgch.com /api/v2/sets`).
#[async_trait]
pub trait SetCatalogProvider: Send + Sync {
    async fn sync_sets(&self, db: &Database) -> Result<usize, AppError>;
}

/// Abstracts native OS overlay control (Win32 DPI / click-through / client rect tracking).
pub trait OverlayPlatform: Send + Sync {
    fn enable_dpi_awareness(&self);

    fn find_mtga_window_metrics(&self) -> Option<GameWindowMetrics>;

    /// Primary monitor work area in physical pixels (taskbar excluded); used as the edit-mode
    /// calibration fallback when no MTGA window is detected.
    fn primary_work_area(&self) -> Option<PhysicalRect> {
        None
    }

    /// Foreground window handle (0 when unavailable); the polling loop uses it so that showing the
    /// overlay or clicking one of its hotzones is not treated as "MTGA lost focus" (Phase 3d H0).
    fn foreground_window(&self) -> isize {
        0
    }

    /// Shows the overlay without stealing foreground focus (`SW_SHOWNA`); returns false when the
    /// platform cannot do it and the caller falls back to `WebviewWindow::show`.
    fn show_overlay_no_activate(&self, _overlay_hwnd: isize) -> bool {
        false
    }

    /// Hides the overlay via platform `SW_HIDE` so it stays symmetric with
    /// `show_overlay_no_activate`（否则 Tauri/tao 内部可见性缓存不一致，`overlay.hide()` 会 no-op）。
    fn hide_overlay_window(&self, _overlay_hwnd: isize) -> bool {
        false
    }

    /// One-line diagnostics after alignment: parent + child HWND physical bounds, DPI and
    /// `WS_EX_TRANSPARENT` bit（用于确认 WebView2 输入区是否跟随窗口放大）。
    fn log_overlay_window_bounds(
        &self,
        _overlay_hwnd: isize,
        _requested_width: u32,
        _requested_height: u32,
        _dpr: f64,
    ) {
    }

    fn set_click_through(&self, overlay_hwnd: isize, ignore: bool) -> Result<(), AppError>;

    fn get_cursor_logical(&self, reference_hwnd: isize) -> Option<(f64, f64)>;

    fn get_window_client_rect_logical(&self, _hwnd: isize) -> Option<(LogicalRect, f64)> {
        None
    }

    fn compute_16_9_safe_viewport(&self, rect: LogicalRect) -> LogicalRect {
        let target_ratio = 16.0 / 9.0;
        let current_ratio = if rect.height > 0.0 {
            rect.width / rect.height
        } else {
            target_ratio
        };

        if (current_ratio - target_ratio).abs() < 0.001 {
            rect
        } else if current_ratio > target_ratio {
            let safe_w = rect.height * target_ratio;
            let safe_x = rect.x + (rect.width - safe_w) / 2.0;
            LogicalRect {
                x: safe_x,
                y: rect.y,
                width: safe_w,
                height: rect.height,
            }
        } else {
            let safe_h = rect.width / target_ratio;
            let safe_y = rect.y + (rect.height - safe_h) / 2.0;
            LogicalRect {
                x: rect.x,
                y: safe_y,
                width: rect.width,
                height: safe_h,
            }
        }
    }
}

/// Abstracts AI inference engines (local heuristic, ONNX, or cloud FastAPI).
#[async_trait]
pub trait InferenceProvider: Send + Sync {
    fn engine_name(&self) -> &'static str;

    async fn score_draft_pack(
        &self,
        req: &DraftScoreRequest,
    ) -> Result<Vec<DraftScoreItem>, AppError>;

    async fn build_limited_deck(&self, req: &DeckBuildRequest) -> Result<DeckBuildResult, AppError>;

    async fn generate_deck_guide(&self, req: &DeckGuideRequest) -> Result<Vec<String>, AppError>;
}

pub struct LocalHeuristicInferenceProvider;

#[async_trait]
impl InferenceProvider for LocalHeuristicInferenceProvider {
    fn engine_name(&self) -> &'static str {
        "local_heuristic_stub"
    }

    async fn score_draft_pack(
        &self,
        req: &DraftScoreRequest,
    ) -> Result<Vec<DraftScoreItem>, AppError> {
        Ok(req
            .pack_arena_ids
            .iter()
            .map(|&arena_id| DraftScoreItem {
                arena_id,
                score: 50.0,
                synergy_delta: 0.0,
                reasons: vec!["Phase 1 stub".to_string()],
            })
            .collect())
    }

    async fn build_limited_deck(&self, req: &DeckBuildRequest) -> Result<DeckBuildResult, AppError> {
        Ok(DeckBuildResult {
            archetype_label: format!("{} Limited", req.set_code),
            colors: Vec::new(),
            overall_score: 0.0,
            main_spell_ids: req.pool_arena_ids.iter().copied().take(23).collect(),
            sideboard_ids: req.pool_arena_ids.iter().copied().skip(23).collect(),
            source: "local".to_string(),
        })
    }

    async fn generate_deck_guide(&self, _req: &DeckGuideRequest) -> Result<Vec<String>, AppError> {
        Ok(Vec::new())
    }
}
