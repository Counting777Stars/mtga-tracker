//! Issue #82 PR 82-2：回放日志的帧/对局分段（纯函数，独立于 Tauri/DB）。
//!
//! `replay_session.rs` 只负责服务与线程；这里保持可单测的纯解析逻辑，避免主服务膨胀。

use crate::engine::{CompletedMatch, MatchEngine};
use crate::log_parser::events::{parse_line, LogEvent};
use crate::services::replay_types::ReplayMatchSummary;

#[derive(Debug, Clone)]
pub(crate) struct FrameMeta {
    pub(crate) line_end: usize,
    pub(crate) turn: i32,
    pub(crate) label: String,
}

/// 帧序号到「喂到第几行」的映射：每个使引擎状态变化的行作为一帧。
pub(crate) fn build_frames(lines: &[String]) -> Vec<FrameMeta> {
    let mut engine = MatchEngine::new();
    let mut frames = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(event) = parse_line(line) else {
            continue;
        };
        let label = match &event {
            LogEvent::Room(room) => {
                if room.state_type.contains("MatchCompleted") {
                    "MatchCompleted".to_string()
                } else {
                    "Room".to_string()
                }
            }
            LogEvent::Gre(_) => "GameState".to_string(),
        };
        let changed = engine.feed(&event).is_some();
        let completed = !engine.drain_completed_matches().is_empty();
        if changed || completed {
            frames.push(FrameMeta {
                line_end: index + 1,
                turn: engine.state().turn_number,
                label,
            });
        }
    }
    if frames.is_empty() {
        frames.push(FrameMeta {
            line_end: lines.len(),
            turn: 0,
            label: "Start".to_string(),
        });
    }
    frames
}

/// 把整份 `Player.log` 按真实完赛边界切成多局；未完成尾局也保留一份摘要。
pub(crate) fn segment_matches(lines: &[String]) -> Vec<ReplayMatchSummary> {
    let mut engine = MatchEngine::new();
    let mut matches: Vec<ReplayMatchSummary> = Vec::new();
    let mut line_start = 0usize;
    for (index, line) in lines.iter().enumerate() {
        if let Some(event) = parse_line(line) {
            engine.feed(&event);
        }
        for completed_match in engine.drain_completed_matches() {
            matches.push(summary_from_completed(
                matches.len(),
                &completed_match,
                line_start,
                index,
                lines,
            ));
            line_start = index + 1;
        }
    }
    if line_start < lines.len() && matches.is_empty() {
        matches.push(ReplayMatchSummary {
            index: 0,
            match_id: detect_match_id(&lines[line_start..]),
            event_name: "Player.log".to_string(),
            result: "unfinished".to_string(),
            turns: 0,
            line_start,
            line_end: lines.len().saturating_sub(1),
            byte_len: lines[line_start..]
                .iter()
                .map(|line| line.len() as u64 + 1)
                .sum(),
        });
    }
    matches
}

fn summary_from_completed(
    index: usize,
    completed: &CompletedMatch,
    line_start: usize,
    line_end: usize,
    lines: &[String],
) -> ReplayMatchSummary {
    let slice_end = line_end.min(lines.len().saturating_sub(1));
    ReplayMatchSummary {
        index,
        match_id: completed.match_id.clone(),
        event_name: if completed.event_name.is_empty() {
            "Match".to_string()
        } else {
            completed.event_name.clone()
        },
        result: if completed.result.is_empty() {
            "unknown".to_string()
        } else {
            completed.result.clone()
        },
        turns: completed.turns,
        line_start,
        line_end,
        byte_len: lines[line_start..=slice_end]
            .iter()
            .map(|line| line.len() as u64 + 1)
            .sum(),
    }
}

pub(crate) fn detect_match_id(lines: &[String]) -> Option<String> {
    let mut engine = MatchEngine::new();
    let mut found = None;
    for line in lines {
        if let Some(event) = parse_line(line) {
            engine.feed(&event);
            if let Some(id) = engine.match_id() {
                found = Some(id.to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn fixture(name: &str) -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        fs::read_to_string(path)
            .expect("read fixture")
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn frames_cover_engine_changes() {
        let lines = fixture("player_log_ai_bot_match.log");
        let frames = build_frames(&lines);
        assert!(
            frames.len() >= 2,
            "expected several frames, got {}",
            frames.len()
        );
        assert!(
            frames.iter().any(|frame| frame.turn > 0),
            "frames must carry turns"
        );
        assert!(
            frames
                .last()
                .is_some_and(|frame| frame.line_end > 0 && frame.line_end <= lines.len()),
            "last frame must point inside the log"
        );
    }

    #[test]
    fn segment_matches_finds_completed_match() {
        let lines = fixture("player_log_match_end.log");
        let matches = segment_matches(&lines);
        assert_eq!(matches.len(), 1, "one completed match expected");
        let summary = &matches[0];
        assert_eq!(
            summary.match_id.as_deref(),
            Some("00000000-0000-0000-0000-000000000000")
        );
        assert!(!summary.event_name.is_empty());
        assert!(summary.line_end >= summary.line_start);
        assert!(!summary.result.is_empty());
    }
}
