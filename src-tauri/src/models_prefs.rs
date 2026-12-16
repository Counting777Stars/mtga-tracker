//! Application preferences (moved out of `models.rs` to keep SIZE-002 healthy).

use serde::{Deserialize, Serialize};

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
    /// Issue #82：自动归档脱敏后的对局原始日志（默认开）。
    #[serde(default = "default_replay_auto_archive")]
    pub replay_auto_archive: bool,
    /// 归档目录；空/缺省使用 app data 下 `replays/`。
    #[serde(default)]
    pub replay_archive_dir: Option<String>,
    #[serde(default = "default_replay_max_matches")]
    pub replay_max_matches: u32,
    #[serde(default = "default_replay_max_bytes")]
    pub replay_max_bytes: u64,
    /// 开发者模式（默认 false；仅用于收纳 Mock/诊断 UI，不是安全边界）。
    #[serde(default)]
    pub developer_mode: bool,
}

fn default_replay_auto_archive() -> bool {
    true
}

fn default_replay_max_matches() -> u32 {
    30
}

fn default_replay_max_bytes() -> u64 {
    50 * 1024 * 1024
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
            replay_auto_archive: true,
            replay_archive_dir: None,
            replay_max_matches: 30,
            replay_max_bytes: 50 * 1024 * 1024,
            developer_mode: false,
        }
    }
}
