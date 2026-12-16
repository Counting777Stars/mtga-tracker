//! Issue #82 PR 82-2：回放服务 IPC 载荷类型。
//!
//! 独立成模块，避免 `replay_session.rs` 因 DTO 膨胀突破 Rust 650 行上限。

use serde::{Deserialize, Serialize};

use crate::models::MatchLiveSnapshot;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayArchiveEntry {
    pub file_name: String,
    pub event_name: String,
    pub format_category: String,
    pub result: String,
    pub turns: i32,
    pub created_at: i64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayArchiveOverview {
    pub dir: String,
    pub entries: Vec<ReplayArchiveEntry>,
    pub total_bytes: u64,
    pub count: usize,
    pub auto_archive: bool,
    pub max_matches: u32,
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayMatchSummary {
    pub index: usize,
    pub match_id: Option<String>,
    pub event_name: String,
    pub result: String,
    pub turns: i32,
    pub line_start: usize,
    pub line_end: usize,
    pub byte_len: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayImportOverview {
    pub source: String,
    pub matches: Vec<ReplayMatchSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFrameSummary {
    pub index: usize,
    pub turn: i32,
    pub label: String,
    /// Issue #91：GRE `turnInfo.phase`（如 `Phase_Combat`），Room/完赛帧为空。
    pub phase: String,
    /// Issue #91：GRE `turnInfo.step`（如 `Step_DeclareAttack`），主阶段为空。
    pub step: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStartResult {
    pub source: String,
    pub match_label: String,
    pub frames: Vec<ReplayFrameSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFrame {
    pub snapshot: MatchLiveSnapshot,
    pub frame_index: usize,
    pub frame_total: usize,
    pub turn: i32,
    pub label: String,
    /// Issue #91：真实阶段/步骤（枚举字符串；空表示无，前端做本地化与兜底）。
    pub phase: String,
    pub step: String,
    pub match_label: String,
    pub source: String,
    pub playing: bool,
    pub speed: f64,
    pub sync_overlay: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayControl {
    pub active: bool,
    pub playing: bool,
    pub frame_index: usize,
    pub frame_total: usize,
    pub speed: f64,
    pub source: String,
    pub match_label: String,
    pub sync_overlay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayArchiveSettings {
    pub auto_archive: bool,
    pub archive_dir: Option<String>,
    pub max_matches: u32,
    pub max_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveMetaFile {
    pub event_name: String,
    pub format_category: String,
    pub result: String,
    pub turns: i32,
    pub created_at: i64,
    #[serde(default)]
    pub bytes: Option<u64>,
}
