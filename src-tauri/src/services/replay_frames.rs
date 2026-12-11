//! Issue #82 PR 82-2：回放日志的帧/对局分段（纯函数，独立于 Tauri/DB）。
//!
//! `replay_session.rs` 只负责服务与线程；这里保持可单测的纯解析逻辑，避免主服务膨胀。

use crate::engine::{CompletedMatch, MatchEngine};
use crate::log_parser::events::{parse_line, LogEvent};
use crate::services::replay_types::ReplayMatchSummary;

#[derive(Debug, Clone)]
pub(crate) struct FrameMeta {
    pub(crate) line_end: usize,
    /// 0 = 喂完整行；>0 = 只喂该行前 `message_end` 条 GRE message（阶段帧用，保证板面与阶段对齐）。
    pub(crate) message_end: usize,
    pub(crate) turn: i32,
    pub(crate) label: String,
    /// Issue #91：GRE `turnInfo.phase`（如 `Phase_Combat`）；Room/完赛帧为空。
    pub(crate) phase: String,
    /// Issue #91：GRE `turnInfo.step`（如 `Step_DeclareAttack`）；主阶段为空。
    pub(crate) step: String,
}

/// 帧序号到「喂到第几行/第几条 GRE message」的映射。
///
/// Issue #91：一行日志可能批量携带多条 `greToClientMessages`（fixture 中一整回合甚至一条线），
/// 因此阶段/步骤变化会在**行内按 message 粒度**补帧（`message_end` 截断），否则「战斗阶段」
/// 会在时间轴上完全缺失。阶段状态机约束：
/// - 携带 `turnInfo` 时成对覆盖 `(phase, step)`（主阶段无 step → 清空，不串上一阶段）；
/// - 无 `turnInfo` 的增量 diff 沿用上一组值；
/// - `Room`/`MatchCompleted` 帧置空，完赛时同步清空缓存。
pub(crate) fn build_frames(lines: &[String]) -> Vec<FrameMeta> {
    let mut engine = MatchEngine::new();
    let mut frames = Vec::new();
    let mut last_phase: Option<String> = None;
    let mut last_step: Option<String> = None;
    for (index, line) in lines.iter().enumerate() {
        let Some(event) = parse_line(line) else {
            continue;
        };
        match &event {
            LogEvent::Room(room) => {
                let completed = room.state_type.contains("MatchCompleted");
                if completed {
                    last_phase = None;
                    last_step = None;
                }
                let label = if completed { "MatchCompleted" } else { "Room" };
                let changed = engine.feed(&event).is_some();
                let drained = !engine.drain_completed_matches().is_empty();
                if changed || drained {
                    frames.push(FrameMeta {
                        line_end: index + 1,
                        message_end: 0,
                        turn: engine.state().turn_number,
                        label: label.to_string(),
                        phase: String::new(),
                        step: String::new(),
                    });
                }
            }
            LogEvent::Gre(batch) => {
                let message_total = batch.messages.len();
                // 阶段/步骤变化：行内按 message 粒度补帧（战斗阶段可能不改变板面）。
                for (message_index, message) in batch.messages.iter().enumerate() {
                    let Some(turn) = message
                        .game_state
                        .as_ref()
                        .and_then(|state| state.turn.as_ref())
                    else {
                        continue;
                    };
                    if turn.phase == last_phase && turn.step == last_step {
                        continue;
                    }
                    last_phase = turn.phase.clone();
                    last_step = turn.step.clone();
                    if last_phase.is_none() && last_step.is_none() {
                        continue;
                    }
                    frames.push(FrameMeta {
                        line_end: index + 1,
                        message_end: message_index + 1,
                        turn: turn.turn_number.unwrap_or(engine.state().turn_number),
                        label: "Phase".to_string(),
                        phase: last_phase.clone().unwrap_or_default(),
                        step: last_step.clone().unwrap_or_default(),
                    });
                }
                let changed = engine.feed(&event).is_some();
                let completed = !engine.drain_completed_matches().is_empty();
                if changed || completed {
                    let phase = if completed {
                        String::new()
                    } else {
                        last_phase.clone().unwrap_or_default()
                    };
                    let step = if completed {
                        String::new()
                    } else {
                        last_step.clone().unwrap_or_default()
                    };
                    let turn = engine.state().turn_number;
                    // P1-1（Neon #92）：单条/末条 message 切阶段时，phase 帧与随后板面帧
                    // 指向同一 (line_end, message_end)；合并到已存在帧，避免空点重复帧。
                    let mut merged = false;
                    if !completed {
                        if let Some(last) = frames.last_mut() {
                            if last.line_end == index + 1
                                && last.message_end == message_total
                            {
                                last.turn = turn;
                                last.phase = phase.clone();
                                last.step = step.clone();
                                merged = true;
                            }
                        }
                    }
                    if !merged {
                        frames.push(FrameMeta {
                            line_end: index + 1,
                            message_end: message_total,
                            turn,
                            label: if completed {
                                "MatchCompleted".to_string()
                            } else {
                                "GameState".to_string()
                            },
                            phase,
                            step,
                        });
                    }
                    if completed {
                        last_phase = None;
                        last_step = None;
                    }
                }
            }
        }
    }
    if frames.is_empty() {
        frames.push(FrameMeta {
            line_end: lines.len(),
            message_end: 0,
            turn: 0,
            label: "Start".to_string(),
            phase: String::new(),
            step: String::new(),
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

    fn gre_line(phase: &str, step: Option<&str>, library_ids: Vec<i32>) -> String {
        let mut turn = serde_json::json!({
            "turnNumber": 1,
            "activePlayer": 1,
            "phase": phase,
        });
        if let Some(step) = step {
            turn["step"] = serde_json::json!(step);
        }
        serde_json::json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "type": "GREMessageType_GameStateMessage",
                    "systemSeatIds": [1],
                    "gameStateMessage": {
                        "turnInfo": turn,
                        "zones": [{
                            "zoneId": 11,
                            "type": "ZoneType_Library",
                            "ownerSeatId": 1,
                            "objectInstanceIds": library_ids,
                        }],
                        "gameObjects": [],
                    }
                }]
            }
        })
        .to_string()
    }

    #[test]
    fn frames_cover_engine_changes_and_phases() {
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
        assert!(
            frames.iter().any(|frame| frame.phase == "Phase_Combat"),
            "frames must carry GRE phase"
        );
        assert!(
            frames.iter().any(|frame| frame.step == "Step_DeclareAttack"),
            "frames must carry GRE step"
        );
        // Main1 的 GRE turnInfo 不含 step：不得串用上一阶段的 Step_Draw。
        assert!(
            frames
                .iter()
                .filter(|frame| frame.phase == "Phase_Main1")
                .all(|frame| frame.step.is_empty()),
            "main phase must clear stale step"
        );
    }

    #[test]
    fn phase_change_on_single_message_does_not_duplicate_frame_coordinates() {
        let lines = vec![
            gre_line("Phase_Beginning", Some("Step_Draw"), vec![100, 101]),
            gre_line("Phase_Main1", None, vec![100]),
            gre_line("Phase_Main1", None, vec![101, 102]),
        ];
        let frames = build_frames(&lines);
        for pair in frames.windows(2) {
            assert!(
                !(pair[0].line_end == pair[1].line_end
                    && pair[0].message_end == pair[1].message_end),
                "duplicate (line_end, message_end) frames: {:?} -> {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(
            frames
                .iter()
                .any(|frame| frame.phase == "Phase_Main1" && frame.step.is_empty()),
            "main phase frame must clear step"
        );
    }

    #[test]
    fn completed_frame_resets_phase_and_step() {
        let lines = fixture("player_log_match_end.log");
        let frames = build_frames(&lines);
        let last = frames.last().expect("frames");
        assert_eq!(last.label, "MatchCompleted");
        assert!(last.phase.is_empty(), "completed frame must clear phase");
        assert!(last.step.is_empty(), "completed frame must clear step");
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
