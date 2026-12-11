use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::engine::threat_types::ThreatPredictionSnapshot;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CardRarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
}

impl CardRarity {
    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "uncommon" => Self::Uncommon,
            "rare" => Self::Rare,
            "mythic" => Self::Mythic,
            _ => Self::Common,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Uncommon => "uncommon",
            Self::Rare => "rare",
            Self::Mythic => "mythic",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FrontImgLang {
    Zh,
    En,
}

impl FrontImgLang {
    pub fn parse_lossy(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckStatus {
    pub mtga_installed_detected: bool,
    pub mtga_card_db_path: Option<String>,
    pub bepinex_detected: bool,
    pub player_log_found: bool,
    pub detailed_logs_enabled: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameWindowMetrics {
    pub rect: LogicalRect,
    pub physical_rect: PhysicalRect,
    pub safe_viewport: LogicalRect,
    pub scale_factor: f64,
    pub focused: bool,
    pub minimized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitedRating {
    pub gih_wr: Option<f64>,
    pub iwd: Option<f64>,
    pub alsa: Option<f64>,
    pub grade: Option<String>,
}

/// Phase 4A：17Lands 评分缓存里单个赛制的状态（DevTools 只读观察）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitedRatingsFormatStatus {
    pub format: String,
    pub cards: i64,
    pub fetched_at: Option<i64>,
    pub stale: bool,
}

/// Phase 4A：17Lands 评分缓存状态。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitedRatingsStatus {
    pub set_code: String,
    pub ttl_seconds: i64,
    pub in_flight: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub formats: Vec<LimitedRatingsFormatStatus>,
}

/// Phase 4A：`sync_limited_set` 的结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitedRatingsSyncResult {
    pub set_code: String,
    pub formats_synced: Vec<String>,
    pub rows: i64,
    pub skipped: bool,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardMeta {
    pub arena_id: i64,
    pub set_code: String,
    pub name_en: String,
    pub name_zh: Option<String>,
    pub mana_cost: String,
    pub cmc: f64,
    pub colors: Vec<String>,
    pub types: Vec<String>,
    pub type_line_zh: Option<String>,
    pub rarity: CardRarity,
    pub order_mythic: i64,
    pub order_color: i64,
    pub en_text: String,
    pub zh_text: String,
    pub is_dfc: bool,
    pub back_zh_name: Option<String>,
    pub back_zh_text: Option<String>,
    pub local_art_crop_path: Option<String>,
    pub local_front_img_path: Option<String>,
    pub local_back_img_path: Option<String>,
    pub front_img_lang: FrontImgLang,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limited_rating: Option<LimitedRating>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbStats {
    pub schema_version: i64,
    pub sets_count: i64,
    pub cards_count: i64,
    pub alt_mappings_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncWarning {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    pub sets_synced: usize,
    pub local_cards_loaded: usize,
    pub alt_mappings_loaded: usize,
    pub mtgch_cards_synced: usize,
    pub warnings: Vec<SyncWarning>,
}

/// Normalized card payload emitted by any `CardDataProvider` implementation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCardData {
    pub arena_id: i64,
    pub scryfall_id: Option<String>,
    pub oracle_id: Option<String>,
    pub set_code: String,
    pub name_en: String,
    pub name_zh: Option<String>,
    pub mana_cost: String,
    pub cmc: f64,
    pub colors: Vec<String>,
    pub types: Vec<String>,
    pub type_line_zh: Option<String>,
    pub rarity: String,
    pub power: Option<f64>,
    pub toughness: Option<f64>,
    pub order_mythic: i64,
    pub order_color: i64,
    pub en_text: String,
    pub zh_text: String,
    pub is_dfc: bool,
    pub back_zh_name: Option<String>,
    pub back_zh_text: Option<String>,
    pub art_crop_url: Option<String>,
    pub zhs_img_url: Option<String>,
    pub en_img_url: Option<String>,
    pub back_zhs_url: Option<String>,
    pub back_en_url: Option<String>,
    pub zhs_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftScoreRequest {
    pub set_code: String,
    pub pack_arena_ids: Vec<i64>,
    pub picked_arena_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftScoreItem {
    pub arena_id: i64,
    pub score: f64,
    pub synergy_delta: f64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckBuildRequest {
    pub set_code: String,
    pub pool_arena_ids: Vec<i64>,
    pub target_lands: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckBuildResult {
    pub archetype_label: String,
    pub colors: Vec<String>,
    pub overall_score: f64,
    pub main_spell_ids: Vec<i64>,
    pub sideboard_ids: Vec<i64>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckGuideRequest {
    pub set_code: String,
    pub main_arena_ids: Vec<i64>,
    pub locale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveHotzone {
    pub id: String,
    pub rect: LogicalRect,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameRectEvent {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub safe_viewport: LogicalRect,
    pub scale_factor: f64,
    pub focused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CursorPosEvent {
    pub x: f64,
    pub y: f64,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditModeEvent {
    pub is_edit_mode: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VisibilityEvent {
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ManualOpenManaPayload {
    pub enabled: bool,
    pub total: u8,
    pub colors: BTreeMap<String, u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftLayoutParams {
    pub cols: u8,
    pub x0: f64,
    pub y0: f64,
    pub card_w: f64,
    pub card_h: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DraftGridCalibrationLayouts {
    #[serde(rename = "bottom_deck")]
    pub bottom_deck: DraftLayoutParams,
    #[serde(rename = "right_deck")]
    pub right_deck: DraftLayoutParams,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftGridCalibration {
    pub active_mode: String,
    pub frame_highlight_mode: String,
    pub layouts: DraftGridCalibrationLayouts,
}

impl Default for DraftGridCalibration {
    fn default() -> Self {
        Self {
            active_mode: "bottom_deck".to_string(),
            frame_highlight_mode: "top3".to_string(),
            layouts: DraftGridCalibrationLayouts {
                bottom_deck: DraftLayoutParams {
                    cols: 8,
                    x0: 0.171,
                    y0: 0.163,
                    card_w: 0.071,
                    card_h: 0.1753,
                    dx: 0.0835,
                    dy: 0.1875,
                },
                right_deck: DraftLayoutParams {
                    cols: 5,
                    x0: 0.1426,
                    y0: 0.1665,
                    card_w: 0.0967,
                    card_h: 0.2363,
                    dx: 0.1028,
                    dy: 0.2485,
                },
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelAnchor {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayLayoutConfig {
    /// DEPRECATED（Phase 3d-3 起）：`OverlayAppearance.card_scale` 是唯一事实源。
    /// 仅保留用于旧 JSON 反序列化兼容与一次性迁移读取，禁止新代码写入/消费。
    #[serde(default = "default_card_scale")]
    pub card_scale: f64,
    pub follow_focus: bool,
    pub player_deck: PanelAnchor,
    pub opponent: PanelAnchor,
    pub draft_brief: PanelAnchor,
    #[serde(default = "default_waiting_status_anchor")]
    pub waiting_status: PanelAnchor,
}

/// Phase 3d-3：overlay 外观自定义（`app_settings.overlay_appearance`）。
/// `card_scale` 是唯一事实源（0.80~1.35）；旧 `OverlayLayoutConfig.card_scale` 仅作迁移初值。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayAppearance {
    pub preset: String,
    pub card_scale: f64,
    pub font_scale: f64,
    pub panel_width: f64,
    pub panel_opacity: f64,
    pub theme: String,
    pub font_color: String,
    pub accent_color: String,
}

fn default_card_scale() -> f64 {
    1.0
}

impl Default for OverlayAppearance {
    fn default() -> Self {
        Self {
            preset: "standard".to_string(),
            card_scale: 1.0,
            font_scale: 1.0,
            panel_width: 270.0,
            panel_opacity: 0.82,
            theme: "dark-glass".to_string(),
            font_color: "#F8FAFC".to_string(),
            accent_color: "#38BDF8".to_string(),
        }
    }
}

fn default_waiting_status_anchor() -> PanelAnchor {
    PanelAnchor { x: 16.0, y: 68.0 }
}

impl Default for OverlayLayoutConfig {
    fn default() -> Self {
        Self {
            card_scale: 1.0,
            follow_focus: false,
            player_deck: PanelAnchor { x: 990.0, y: 56.0 },
            opponent: PanelAnchor { x: 16.0, y: 56.0 },
            draft_brief: PanelAnchor { x: 16.0, y: 56.0 },
            waiting_status: default_waiting_status_anchor(),
        }
    }
}

impl OverlayLayoutConfig {
    /// Issue #65：仅把旧默认 `waitingStatus (150,44)` 精确迁移到新的安全区默认 `(16,68)`；
    /// 用户自定义/其他坐标原样保留。
    pub fn migrate_legacy_waiting_status(mut self) -> Self {
        if self.waiting_status == (PanelAnchor { x: 150.0, y: 44.0 }) {
            self.waiting_status = default_waiting_status_anchor();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MockControlEvent {
    pub action: String,
    /// Phase A2：共享场景预设 ID（`src/mock/matchScenarios.ts` 双端查表）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Phase A2：`live` / `mock` 跨窗口数据模式同步（「切回实时」）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    pub locale: String,
    pub preferred_art_lang: String,
    /// 启动即显示悬浮窗（默认 false：无 MTGA 时不打扰）。
    #[serde(default)]
    pub show_overlay_on_start: bool,
    /// 新对局自动唤醒悬浮窗（默认 true；尊重手动隐藏/编辑态/前台判定）。
    #[serde(default = "default_auto_show_on_match")]
    pub auto_show_on_match: bool,
    /// 开发者模式（默认 false；仅用于收纳 Mock/诊断 UI，不是安全边界）。
    #[serde(default)]
    pub developer_mode: bool,
}

fn default_auto_show_on_match() -> bool {
    true
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            locale: "zh-CN".to_string(),
            preferred_art_lang: "zh".to_string(),
            show_overlay_on_start: false,
            auto_show_on_match: true,
            developer_mode: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplayPickSample {
    pub pack_number: i64,
    pub pick_number: i64,
    pub picked_arena_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySessionSummary {
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub pick_count: i64,
    pub pool_count: usize,
    pub sample_picks: Vec<DraftReplayPickSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySummary {
    pub sessions: Vec<DraftReplaySessionSummary>,
    pub idempotent_ok: bool,
    pub no_draft_sessions: bool,
    pub line_count: usize,
    pub official_session_count: i64,
    pub official_pick_count: i64,
}

/// Per-card live counter pushed to the overlay.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchLiveCardCount {
    pub arena_id: i64,
    pub initial_count: i32,
    pub remaining_count: i32,
    /// 0.0 ..= 1.0; the frontend formats it as a percentage.
    pub draw_probability: f64,
    /// `"drawn"` / `"played"` for one frame after the change, so the bar can flash (`CardBar`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub just_changed: Option<String>,
}

/// `overlay:match_update` payload. Carries ids, i18n keys and numbers only — never localized text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchLiveSnapshot {
    pub in_match: bool,
    pub match_id: Option<String>,
    pub format_category: String,
    pub format_key: String,
    pub set_code: Option<String>,
    pub game_number: i32,
    pub turn_number: i32,
    pub on_play: Option<bool>,
    pub opponent_name: String,
    pub player_library_count: i32,
    pub player_lands_remaining: i32,
    pub player_deck: Vec<MatchLiveCardCount>,
    pub opponent_played: Vec<MatchLiveCardCount>,
    pub player_graveyard: Vec<MatchLiveCardCount>,
    pub player_exile: Vec<MatchLiveCardCount>,
    pub opponent_graveyard: Vec<MatchLiveCardCount>,
    pub opponent_exile: Vec<MatchLiveCardCount>,
    pub opponent_hand_count: i32,
    pub opponent_revealed_hand_grp_ids: Vec<i32>,
    pub opponent_open_mana_total: i32,
    pub opponent_open_mana_land_grp_ids: Vec<i32>,
    /// Rust-authoritative WUBRG availability for the open-mana indicator (basic lands are
    /// matched by name, other lands heuristically by their `en_text` mana production).
    pub opponent_open_mana_colors: BTreeMap<String, u32>,
    pub manual_open_mana: ManualOpenManaPayload,
    pub last_result: String,
    /// Phase 4A-2/ADR-004: lightweight threat/tricks prediction envelope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threat_prediction: Option<ThreatPredictionSnapshot>,
}

/// One-shot `overlay:calibration_state` payload emitted while the overlay is in edit mode.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationState {
    pub mtga_detected: bool,
    /// Overlay window target in physical pixels (MTGA client area, or the primary work area).
    pub physical: PhysicalRect,
    pub logical: LogicalRect,
    pub dpr: f64,
    pub target_rect: LogicalRect,
    pub safe_viewport: LogicalRect,
}

/// Persisted overlay deck-view preference (sort key + land grouping).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchDeckViewPrefs {
    /// `cmc` / `type` / `color` / `name`.
    pub sort_key: String,
    /// Keep lands at the bottom of the list.
    pub lands_last: bool,
}

impl Default for MatchDeckViewPrefs {
    fn default() -> Self {
        Self {
            sort_key: "cmc".to_string(),
            lands_last: true,
        }
    }
}

/// One resolved card (or a `None` placeholder) returned by `lookup_cards_batch`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardLookupItem {
    pub arena_id: i64,
    pub card: Option<CardMeta>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_overlay_layout_json_gets_new_anchor_defaults() {
        // Shape persisted by Phase 2 before the 3c anchors existed.
        let legacy = r#"{"cardScale":1.0,"followFocus":false,"playerDeck":{"x":990.0,"y":56.0},"opponent":{"x":16.0,"y":56.0},"limitedTricks":{"x":700.0,"y":472.0},"draftBrief":{"x":16.0,"y":56.0}}"#;
        let layout: OverlayLayoutConfig =
            serde_json::from_str(legacy).expect("legacy layout must keep loading");
        assert_eq!(layout.waiting_status, default_waiting_status_anchor());
    }

    #[test]
    fn legacy_waiting_status_is_migrated_only_when_exactly_old_default() {
        let mut legacy = OverlayLayoutConfig::default();
        legacy.waiting_status = PanelAnchor { x: 150.0, y: 44.0 };
        assert_eq!(
            legacy.migrate_legacy_waiting_status().waiting_status,
            PanelAnchor { x: 16.0, y: 68.0 }
        );

        let mut custom = OverlayLayoutConfig::default();
        custom.waiting_status = PanelAnchor { x: 300.0, y: 120.0 };
        assert_eq!(
            custom.migrate_legacy_waiting_status().waiting_status,
            PanelAnchor { x: 300.0, y: 120.0 }
        );
    }

    #[test]
    fn legacy_app_preferences_default_the_capsule_toggle_on() {
        let legacy = r#"{"locale":"zh-CN","preferredArtLang":"zh"}"#;
        let prefs: AppPreferences =
            serde_json::from_str(legacy).expect("legacy prefs must keep loading");
        assert!(!prefs.show_overlay_on_start);
        assert!(prefs.auto_show_on_match);
    }
}
