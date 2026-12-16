//! Overlay appearance：模型校验、持久化与 legacy 迁移（Phase 3d-3 / B1）。
//!
//! 按 Issue #20 Mutual Go：
//! - 本模块不添加 `manager.rs` 的行数（`manager.rs` 维持 832/910）；
//! - `OverlayAppearance.card_scale` 是唯一事实源（0.80~1.35）；
//! - 旧 `OverlayLayoutConfig.card_scale` 仅在 appearance 尚未持久化时作为初值读取，之后不再回写。

use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::OverlayAppearance;

pub const SETTINGS_KEY_OVERLAY_APPEARANCE: &str = "overlay_appearance";

const PRESETS: [&str; 4] = ["compact", "standard", "large", "custom"];
const THEMES: [&str; 3] = ["dark-glass", "pure-dark", "high-contrast"];
const DEFAULT_FONT_COLOR: &str = "#F8FAFC";
const DEFAULT_ACCENT_COLOR: &str = "#38BDF8";

fn clamp(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// 把任意输入规整为合法外观：数值 clamp、枚举回落、颜色校验。
pub fn normalize_overlay_appearance(appearance: &OverlayAppearance) -> OverlayAppearance {
    let defaults = OverlayAppearance::default();
    let preset = if PRESETS.contains(&appearance.preset.as_str()) {
        appearance.preset.clone()
    } else {
        defaults.preset
    };
    let theme = if THEMES.contains(&appearance.theme.as_str()) {
        appearance.theme.clone()
    } else {
        defaults.theme
    };
    let font_color = if is_hex_color(&appearance.font_color) {
        appearance.font_color.to_uppercase()
    } else {
        DEFAULT_FONT_COLOR.to_string()
    };
    let accent_color = if is_hex_color(&appearance.accent_color) {
        appearance.accent_color.to_uppercase()
    } else {
        DEFAULT_ACCENT_COLOR.to_string()
    };
    OverlayAppearance {
        preset,
        card_scale: clamp(appearance.card_scale, 0.80, 1.35, defaults.card_scale),
        font_scale: clamp(appearance.font_scale, 0.85, 1.30, defaults.font_scale),
        panel_width: clamp(appearance.panel_width, 230.0, 340.0, defaults.panel_width),
        panel_opacity: clamp(appearance.panel_opacity, 0.45, 0.96, defaults.panel_opacity),
        theme,
        font_color,
        accent_color,
    }
}

fn parse_stored(raw: &str) -> Option<OverlayAppearance> {
    serde_json::from_str::<OverlayAppearance>(raw).ok()
}

/// 读取外观设置；无记录时用旧 `cardScale` 作为初值（只读一次，不回写旧字段）。
pub fn load_overlay_appearance(db: &Database) -> Result<OverlayAppearance, AppError> {
    if let Some(raw) = repo::get_setting(db, SETTINGS_KEY_OVERLAY_APPEARANCE)? {
        if let Some(parsed) = parse_stored(&raw) {
            return Ok(normalize_overlay_appearance(&parsed));
        }
        tracing::warn!("Invalid overlay_appearance in settings; falling back to defaults");
    }
    let mut appearance = OverlayAppearance::default();
    if let Ok(layout) = crate::overlay::manager::load_overlay_layout(db) {
        appearance.card_scale = layout.card_scale.clamp(0.80, 1.35);
    }
    Ok(normalize_overlay_appearance(&appearance))
}

pub fn store_overlay_appearance(
    db: &Database,
    appearance: &OverlayAppearance,
) -> Result<OverlayAppearance, AppError> {
    let normalized = normalize_overlay_appearance(appearance);
    let encoded = serde_json::to_string(&normalized)
        .map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_OVERLAY_APPEARANCE, &encoded)?;
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let normalized = normalize_overlay_appearance(&OverlayAppearance::default());
        assert_eq!(normalized.preset, "standard");
        assert_eq!(normalized.theme, "dark-glass");
        assert_eq!(normalized.card_scale, 1.0);
        assert!(normalized.panel_width >= 230.0 && normalized.panel_width <= 340.0);
        assert!(normalized.panel_opacity >= 0.45 && normalized.panel_opacity <= 0.96);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let raw = OverlayAppearance {
            card_scale: 9.0,
            font_scale: 0.1,
            panel_width: 999.0,
            panel_opacity: 0.0,
            ..OverlayAppearance::default()
        };
        let normalized = normalize_overlay_appearance(&raw);
        assert_eq!(normalized.card_scale, 1.35);
        assert_eq!(normalized.font_scale, 0.85);
        assert_eq!(normalized.panel_width, 340.0);
        assert_eq!(normalized.panel_opacity, 0.45);
    }

    #[test]
    fn nan_falls_back_to_default_and_colors_are_sanitized() {
        let raw = OverlayAppearance {
            card_scale: f64::NAN,
            font_color: "red".to_string(),
            accent_color: "#12zz34".to_string(),
            preset: "huge".to_string(),
            theme: "neon".to_string(),
            ..OverlayAppearance::default()
        };
        let normalized = normalize_overlay_appearance(&raw);
        assert_eq!(normalized.card_scale, 1.0);
        assert_eq!(normalized.font_color, DEFAULT_FONT_COLOR);
        assert_eq!(normalized.accent_color, DEFAULT_ACCENT_COLOR);
        assert_eq!(normalized.preset, "standard");
        assert_eq!(normalized.theme, "dark-glass");
    }

    #[test]
    fn valid_hex_colors_are_uppercased() {
        let raw = OverlayAppearance {
            font_color: "#f8fafc".to_string(),
            accent_color: "#38bdf8".to_string(),
            ..OverlayAppearance::default()
        };
        let normalized = normalize_overlay_appearance(&raw);
        assert_eq!(normalized.font_color, "#F8FAFC");
        assert_eq!(normalized.accent_color, "#38BDF8");
    }

    #[test]
    fn legacy_json_without_new_fields_deserializes_with_defaults() {
        let legacy = r#"{"preset":"standard"}"#;
        let parsed = parse_stored(legacy).expect("legacy partial JSON should parse via serde defaults");
        assert_eq!(parsed.card_scale, 1.0);
        assert_eq!(parsed.panel_width, 270.0);
        assert_eq!(parsed.theme, "dark-glass");
    }
}
