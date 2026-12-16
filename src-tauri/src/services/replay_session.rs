//! Issue #82 PR 82-2：调试台离线回放服务。
//!
//! 与 `ReplayEngine`（live 尾追复用）互补：本模块把「单局脱敏归档 `.log`」或「外部
//! `Player.log` 中的某一局」按事件边界切成帧，逐帧重建 `MatchLiveSnapshot`（复用真实
//! `MatchEngine` + `ThreatService` + 只读 SQLite），并广播给 Dashboard 回放 Tab 与真实悬浮窗。
//!
//! 边界（Neon #82 Mutual Go）：
//! - 只读：绝不写正式 DB；不读游戏内存；
//! - 回放事件独立于 `overlay:match_update`，不混用 live 通道；
//! - 真实对局开始时由 `MatchService` 调用 [`ReplayService::force_stop`] 抢占；
//! - 回放帧只在内存中生成，退出即丢弃（归档文件本身由 `ReplayArchive` 负责落盘）。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tracing::{info, warn};

use crate::db::Database;
use crate::engine::MatchEngine;
use crate::error::AppError;
use crate::log_parser::events::{parse_line, LogEvent};
use crate::models::{ManualOpenManaPayload, MatchLiveSnapshot};
use crate::models_prefs::AppPreferences;
use crate::overlay::manager::{load_app_preferences, store_app_preferences};
use crate::services::match_service::effective_remaining;
use crate::services::match_snapshot::build_snapshot;
use crate::services::replay_archive_fs::{
    read_log_lines, read_meta, remove_quietly, scan_archive_dir, validate_archive_stem,
};
use crate::services::replay_frames::{build_frames, detect_match_id, segment_matches, FrameMeta};
use crate::services::replay_types::{
    ReplayArchiveOverview, ReplayArchiveSettings, ReplayControl, ReplayFrame, ReplayFrameSummary,
    ReplayImportOverview, ReplayStartResult,
};
use crate::services::threat_service::ThreatService;

pub const REPLAY_FRAME_EVENT: &str = "overlay:replay_frame";
pub const REPLAY_CONTROL_EVENT: &str = "overlay:replay_control";
pub const REPLAY_FORCE_STOP_EVENT: &str = "replay_force_stop";

/// 回放帧间隔（1x 速度 = 1 秒/帧）；倍速在 0.25x–8x 之间钳制（Issue #87 用户口径）。
const BASE_FRAME_INTERVAL_MS: f64 = 1000.0;

#[derive(Debug, Clone)]
struct Session {
    source: String,
    match_label: String,
    match_id: Option<String>,
    lines: Vec<String>,
    frames: Vec<FrameMeta>,
    frame_index: usize,
    last_snapshot: Option<MatchLiveSnapshot>,
}

#[derive(Debug)]
struct Shared {
    session: Option<Session>,
    playing: bool,
    speed: f64,
    sync_overlay: bool,
    generation: u64,
}

pub struct ReplayService {
    app: AppHandle,
    db: Arc<Database>,
    default_dir: PathBuf,
    threat: Arc<ThreatService>,
    shutdown: Arc<AtomicBool>,
    shared: Mutex<Shared>,
}

impl ReplayService {
    pub fn new(
        app: AppHandle,
        db: Arc<Database>,
        default_dir: PathBuf,
        threat: Arc<ThreatService>,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        Self {
            app,
            db,
            default_dir,
            threat,
            shutdown,
            shared: Mutex::new(Shared {
                session: None,
                playing: false,
                speed: 1.0,
                sync_overlay: true,
                generation: 0,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 归档目录：用户自定义目录优先，否则 app_data/replays。
    fn archive_dir(&self, prefs: &AppPreferences) -> PathBuf {
        prefs
            .replay_archive_dir
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_dir.clone())
    }

    pub fn archive_overview(&self) -> Result<ReplayArchiveOverview, AppError> {
        let prefs = load_app_preferences(&self.db)?;
        let dir = self.archive_dir(&prefs);
        let entries = scan_archive_dir(&dir)?;
        Ok(ReplayArchiveOverview {
            dir: dir.display().to_string(),
            total_bytes: entries.iter().map(|entry| entry.bytes).sum(),
            count: entries.len(),
            entries,
            auto_archive: prefs.replay_auto_archive,
            max_matches: prefs.replay_max_matches,
            max_bytes: prefs.replay_max_bytes,
        })
    }

    pub fn delete_entry(&self, file_name: &str) -> Result<ReplayArchiveOverview, AppError> {
        let stem = validate_archive_stem(file_name)?;
        let prefs = load_app_preferences(&self.db)?;
        let dir = self.archive_dir(&prefs);
        let log_path = dir.join(format!("{stem}.log"));
        if !log_path.is_file() {
            return Err(AppError::invalid_input("replay archive entry not found"));
        }
        remove_quietly(&log_path);
        remove_quietly(&dir.join(format!("{stem}.meta.json")));
        self.archive_overview()
    }

    pub fn clear_archive(&self) -> Result<ReplayArchiveOverview, AppError> {
        let prefs = load_app_preferences(&self.db)?;
        let dir = self.archive_dir(&prefs);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                let removable = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext == "log" || ext == "json");
                if removable {
                    remove_quietly(&path);
                }
            }
        }
        self.archive_overview()
    }

    pub fn settings(&self) -> Result<ReplayArchiveSettings, AppError> {
        let prefs = load_app_preferences(&self.db)?;
        Ok(ReplayArchiveSettings {
            auto_archive: prefs.replay_auto_archive,
            archive_dir: prefs.replay_archive_dir.clone(),
            max_matches: prefs.replay_max_matches,
            max_bytes: prefs.replay_max_bytes,
        })
    }

    pub fn save_settings(
        &self,
        settings: ReplayArchiveSettings,
    ) -> Result<ReplayArchiveSettings, AppError> {
        let mut prefs = load_app_preferences(&self.db)?;
        prefs.replay_auto_archive = settings.auto_archive;
        prefs.replay_archive_dir = settings
            .archive_dir
            .map(|dir| dir.trim().to_string())
            .filter(|dir| !dir.is_empty());
        prefs.replay_max_matches = settings.max_matches.max(1);
        prefs.replay_max_bytes = settings.max_bytes.max(1024 * 1024);
        store_app_preferences(&self.db, &prefs)?;
        Ok(ReplayArchiveSettings {
            auto_archive: prefs.replay_auto_archive,
            archive_dir: prefs.replay_archive_dir,
            max_matches: prefs.replay_max_matches,
            max_bytes: prefs.replay_max_bytes,
        })
    }

    /// 扫描外部 `Player.log`，按真实对局分段返回场次列表（不启动回放）。
    pub fn import_log(&self, path: &str) -> Result<ReplayImportOverview, AppError> {
        let lines = read_log_lines(Path::new(path))?;
        Ok(ReplayImportOverview {
            source: path.to_string(),
            matches: segment_matches(&lines),
        })
    }

    /// 回放一条自动归档对局。
    pub fn start_archive(
        self: &Arc<Self>,
        file_name: &str,
    ) -> Result<ReplayStartResult, AppError> {
        let stem = validate_archive_stem(file_name)?;
        let prefs = load_app_preferences(&self.db)?;
        let dir = self.archive_dir(&prefs);
        let path = dir.join(format!("{stem}.log"));
        let lines = read_log_lines(&path)?;
        let meta = read_meta(&dir, &stem);
        let label = meta
            .as_ref()
            .map(|meta| format!("{} · {} · T{}", meta.event_name, meta.result, meta.turns))
            .unwrap_or_else(|| stem.clone());
        let match_id = detect_match_id(&lines).or_else(|| {
            segment_matches(&lines)
                .last()
                .and_then(|summary| summary.match_id.clone())
        });
        self.start_session(lines, match_id, label, path.display().to_string())
    }

    /// 回放外部 `Player.log` 中选中的一局。
    pub fn start_import(
        self: &Arc<Self>,
        path: &str,
        match_index: usize,
    ) -> Result<ReplayStartResult, AppError> {
        let lines = read_log_lines(Path::new(path))?;
        let matches = segment_matches(&lines);
        let summary = matches
            .get(match_index)
            .ok_or_else(|| AppError::invalid_input("replay match index out of range"))?;
        let line_start = summary.line_start;
        let line_end = (summary.line_end + 1).min(lines.len());
        let match_lines: Vec<String> = lines[line_start..line_end].to_vec();
        let label = format!(
            "{} · {} · T{}",
            summary.event_name, summary.result, summary.turns
        );
        let source = format!("{}#{}", path, summary.index);
        self.start_session(match_lines, summary.match_id.clone(), label, source)
    }

    fn start_session(
        self: &Arc<Self>,
        lines: Vec<String>,
        match_id: Option<String>,
        match_label: String,
        source: String,
    ) -> Result<ReplayStartResult, AppError> {
        if lines.is_empty() {
            return Err(AppError::invalid_input("replay log has no lines"));
        }
        let frames = build_frames(&lines);
        if frames.is_empty() {
            return Err(AppError::invalid_input("replay log has no engine events"));
        }
        let summaries: Vec<ReplayFrameSummary> = frames
            .iter()
            .enumerate()
            .map(|(index, frame)| ReplayFrameSummary {
                index,
                turn: frame.turn,
                label: frame.label.clone(),
                phase: frame.phase.clone(),
                step: frame.step.clone(),
            })
            .collect();
        let session = Session {
            source: source.clone(),
            match_label: match_label.clone(),
            match_id,
            lines,
            frames,
            frame_index: 0,
            last_snapshot: None,
        };
        {
            let mut shared = self.lock();
            shared.session = Some(session);
            // Issue #87：默认暂停，由用户显式点播放（避免一进回放就自动跑）。
            shared.playing = false;
            shared.speed = 1.0;
            shared.generation = shared.generation.wrapping_add(1);
        }
        info!(source = %source, frames = summaries.len(), "replay session started");
        let _ = self.emit_current_frame();
        self.emit_control();
        self.spawn_ticker();
        Ok(ReplayStartResult {
            source,
            match_label,
            frames: summaries,
        })
    }

    pub fn play(self: &Arc<Self>) {
        {
            let mut shared = self.lock();
            if shared.session.is_none() {
                return;
            }
            shared.playing = true;
            shared.generation = shared.generation.wrapping_add(1);
        }
        self.emit_control();
        self.spawn_ticker();
    }

    pub fn pause(&self) {
        {
            let mut shared = self.lock();
            shared.playing = false;
            shared.generation = shared.generation.wrapping_add(1);
        }
        self.emit_control();
    }

    pub fn toggle_play(self: &Arc<Self>) {
        if self.lock().playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn step(&self, delta: i32) {
        {
            let mut shared = self.lock();
            let Some(session) = shared.session.as_mut() else {
                return;
            };
            let last = session.frames.len().saturating_sub(1);
            let next =
                (session.frame_index as i64 + i64::from(delta)).clamp(0, last as i64) as usize;
            session.frame_index = next;
            session.last_snapshot = None;
        }
        let _ = self.emit_current_frame();
        self.emit_control();
    }

    pub fn seek(&self, index: usize) {
        {
            let mut shared = self.lock();
            let Some(session) = shared.session.as_mut() else {
                return;
            };
            let last = session.frames.len().saturating_sub(1);
            session.frame_index = index.min(last);
            session.last_snapshot = None;
        }
        let _ = self.emit_current_frame();
        self.emit_control();
    }

    pub fn set_speed(&self, speed: f64) {
        {
            let mut shared = self.lock();
            shared.speed = speed.clamp(0.25, 8.0);
        }
        self.emit_control();
    }

    pub fn set_sync_overlay(&self, enabled: bool) {
        {
            let mut shared = self.lock();
            shared.sync_overlay = enabled;
        }
        let _ = self.emit_current_frame();
        self.emit_control();
    }

    pub fn stop(&self) {
        let had_session = {
            let mut shared = self.lock();
            let had = shared.session.is_some();
            shared.session = None;
            shared.playing = false;
            shared.generation = shared.generation.wrapping_add(1);
            had
        };
        if had_session {
            self.emit_control();
        }
    }

    /// 真实对局开始：立即退出回放并把控制权交还 live（双端监听 `replay_force_stop`）。
    pub fn force_stop(&self, reason: &str) {
        let had_session = {
            let mut shared = self.lock();
            let had = shared.session.is_some();
            shared.session = None;
            shared.playing = false;
            shared.generation = shared.generation.wrapping_add(1);
            had
        };
        if had_session {
            info!(reason, "replay session preempted by live match");
            let _ = self.app.emit(
                REPLAY_FORCE_STOP_EVENT,
                serde_json::json!({ "reason": reason }),
            );
            self.emit_control();
        }
    }

    pub fn current_frame(&self) -> Option<ReplayFrame> {
        let mut shared = self.lock();
        self.build_frame_locked(&mut shared)
    }

    fn emit_current_frame(&self) -> Option<()> {
        let frame = self.current_frame()?;
        let _ = self.app.emit(REPLAY_FRAME_EVENT, &frame);
        Some(())
    }

    pub fn control_payload(&self) -> ReplayControl {
        let shared = self.lock();
        let (active, frame_index, frame_total, source, match_label) =
            match shared.session.as_ref() {
                Some(session) => (
                    true,
                    session.frame_index,
                    session.frames.len(),
                    session.source.clone(),
                    session.match_label.clone(),
                ),
                None => (false, 0, 0, String::new(), String::new()),
            };
        ReplayControl {
            active,
            playing: shared.playing && active,
            frame_index,
            frame_total,
            speed: shared.speed,
            source,
            match_label,
            sync_overlay: shared.sync_overlay,
        }
    }

    fn emit_control(&self) {
        let _ = self.app.emit(REPLAY_CONTROL_EVENT, self.control_payload());
    }

    fn spawn_ticker(self: &Arc<Self>) {
        let service = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("replay-ticker".to_string())
            .spawn(move || service.ticker());
        if let Err(err) = spawned {
            warn!(error = %err, "failed to spawn replay ticker");
        }
    }

    fn ticker(self: Arc<Self>) {
        let generation = self.lock().generation;
        loop {
            if self.shutdown.load(Ordering::Acquire) {
                return;
            }
            let interval = {
                let shared = self.lock();
                if shared.generation != generation || !shared.playing || shared.session.is_none() {
                    return;
                }
                let speed = shared.speed.clamp(0.25, 8.0);
                Duration::from_millis((BASE_FRAME_INTERVAL_MS / speed).max(40.0) as u64)
            };
            std::thread::sleep(interval);
            let mut finished = false;
            {
                let mut shared = self.lock();
                if shared.generation != generation || !shared.playing {
                    return;
                }
                let Some(session) = shared.session.as_mut() else {
                    return;
                };
                if session.frame_index + 1 >= session.frames.len() {
                    shared.playing = false;
                    finished = true;
                } else {
                    session.frame_index += 1;
                    session.last_snapshot = None;
                }
            }
            let _ = self.emit_current_frame();
            self.emit_control();
            if finished {
                return;
            }
        }
    }

    fn build_frame_locked(&self, shared: &mut Shared) -> Option<ReplayFrame> {
        let (frame_index, frames_len) = {
            let session = shared.session.as_ref()?;
            (session.frame_index, session.frames.len())
        };
        let mut engine = MatchEngine::new();
        let session = shared.session.as_mut()?;
        let frame_meta = session.frames.get(frame_index)?.clone();
        let lines = &session.lines;
        let full_lines = frame_meta.line_end.saturating_sub(1).min(lines.len());
        for line in &lines[..full_lines] {
            if let Some(event) = parse_line(line) {
                engine.feed(&event);
            }
        }
        // Issue #91：阶段帧可能指向行内第 N 条 GRE message（板面按该 message 截断重放）。
        if frame_meta.line_end > 0 && frame_meta.line_end <= lines.len() {
            if let Some(event) = parse_line(&lines[frame_meta.line_end - 1]) {
                if frame_meta.message_end > 0 {
                    if let LogEvent::Gre(mut batch) = event {
                        batch
                            .messages
                            .truncate(frame_meta.message_end.min(batch.messages.len()));
                        engine.feed(&LogEvent::Gre(batch));
                    } else {
                        engine.feed(&event);
                    }
                } else {
                    engine.feed(&event);
                }
            }
        }
        let state = engine.state();
        let remaining = effective_remaining(&self.db, state);
        let manual = ManualOpenManaPayload::default();
        let match_id = session.match_id.clone();
        let prediction = self.threat.predict(state, &manual, match_id.as_deref());
        let snapshot = build_snapshot(
            &self.db,
            state,
            &remaining,
            match_id,
            manual,
            session.last_snapshot.as_ref(),
            Some(prediction),
        );
        session.last_snapshot = Some(snapshot.clone());
        Some(ReplayFrame {
            snapshot,
            frame_index,
            frame_total: frames_len,
            turn: frame_meta.turn,
            label: frame_meta.label.clone(),
            phase: frame_meta.phase.clone(),
            step: frame_meta.step.clone(),
            match_label: session.match_label.clone(),
            source: session.source.clone(),
            playing: shared.playing,
            speed: shared.speed,
            sync_overlay: shared.sync_overlay,
        })
    }
}

#[cfg(test)]
#[path = "replay_session_tests.rs"]
mod session_tests;
