//! 比赛边界与完成摘要去重（Issue #41 / Mutual Go）。
//!
//! 本模块承载跨局边界判定、完成摘要去重键与和棋/无胜者口径，避免继续膨胀
//! `match_state.rs`（其行数已接近 `SIZE-002` 封顶）。

use std::collections::VecDeque;

use crate::log_parser::events::MatchResultEntry;

use std::collections::BTreeMap;

use super::match_state::MatchState;

/// 完成摘要去重键容量（FIFO 有界淘汰）。
pub const COMPLETION_DEDUPE_CAPACITY: usize = 16;

/// 和棋/无胜者口径（用户拍板：无胜者记 draw 且照常落库）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchOutcome {
    Win,
    Loss,
    Draw,
    Unknown,
}

impl MatchOutcome {
    /// 对外 IPC/DB/JSON 保持小写字符串；`Unknown` 映射为 `"draw"`（与用户拍板一致）。
    pub fn as_result_str(self) -> &'static str {
        match self {
            MatchOutcome::Win => "win",
            MatchOutcome::Loss => "loss",
            MatchOutcome::Draw | MatchOutcome::Unknown => "draw",
        }
    }
}

/// 完成摘要去重器：GRE 与 room 双完成信号只产一次摘要。
#[derive(Debug, Default)]
pub struct MatchBoundaryTracker {
    recent_completions: VecDeque<String>,
}

impl MatchBoundaryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_duplicate(&self, key: &str) -> bool {
        self.recent_completions.iter().any(|existing| existing == key)
    }

    pub fn record(&mut self, key: String) {
        if self.is_duplicate(&key) {
            return;
        }
        if self.recent_completions.len() >= COMPLETION_DEDUPE_CAPACITY {
            self.recent_completions.pop_front();
        }
        self.recent_completions.push_back(key);
    }

    pub fn len(&self) -> usize {
        self.recent_completions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.recent_completions.is_empty()
    }
}

/// `matchId` 变化（只比较双方都存在的 id；缺失时交给调用方既有逻辑）。
pub fn match_id_changed(previous: Option<&str>, next: Option<&str>) -> bool {
    matches!((previous, next), (Some(prev), Some(current)) if prev != current)
}

/// 完成摘要去重键：match_id + 结果（同一场比赛只应产生一条 CompletedMatch）。
/// 没有 matchId 时返回 None（无法区分跨局，交由 summary_emitted 闩锁兜底）。
pub fn completion_key(match_id: &str, result: &str) -> String {
    format!("{match_id}|{result}")
}

/// 从 GRE/room 的 `final_results` 归类比赛结果。
///
/// 规则（ADR-003 / 用户拍板）：
/// - 存在 `MatchScope_Match` 且胜者有效 → Win/Loss；
/// - 存在 `MatchScope_Match` 但无胜者/`winning_team_id <= 0` → Draw（不误退到 Game 作用域）；
/// - 只有 Game 作用域时才回退 Game 结果；
/// - 完全无胜者 → Draw（Unknown 也映射 draw）。
pub fn classify_outcome(results: &[MatchResultEntry], my_team: i32) -> MatchOutcome {
    let has_match_scope = results.iter().any(|entry| entry.scope == "MatchScope_Match");

    let mut chosen: Option<i32> = None;
    for entry in results {
        if entry.scope == "MatchScope_Match" {
            if let Some(winner) = entry.winning_team_id.filter(|team| *team > 0) {
                chosen = Some(winner);
                break;
            }
        }
    }
    if chosen.is_none() && !has_match_scope {
        for entry in results {
            if entry.scope == "MatchScope_Game" {
                if let Some(winner) = entry.winning_team_id.filter(|team| *team > 0) {
                    chosen = Some(winner);
                    break;
                }
            }
        }
    }

    match chosen {
        None => MatchOutcome::Draw,
        Some(winner) => {
            if my_team <= 0 {
                MatchOutcome::Unknown
            } else if winner == my_team {
                MatchOutcome::Win
            } else {
                MatchOutcome::Loss
            }
        }
    }
}


/// `MatchState` 的只读计数派生（从 `match_state.rs` 迁出，控制其行数封顶）。
impl MatchState {
    pub fn my_deck_total(&self) -> i32 {
        self.my_initial_deck.values().copied().sum()
    }

    pub fn my_hand_count(&self) -> i32 {
        sum_zone(&self.my_zones, "hand")
    }

    pub fn my_graveyard_count(&self) -> i32 {
        sum_zone(&self.my_zones, "graveyard")
    }

    pub fn my_exile_count(&self) -> i32 {
        sum_zone(&self.my_zones, "exile")
    }

    pub fn my_command_count(&self) -> i32 {
        sum_zone(&self.my_zones, "command")
    }

    /// Cards still inside the library, falling back to `deck - outside` when the GRE stream
    /// has not produced a library zone yet.
    pub fn effective_library_count(&self) -> i32 {
        self.my_library_count
            .unwrap_or_else(|| self.my_deck_total() - self.my_outside_library.values().copied().sum::<i32>())
            .max(0)
    }

    /// Remaining copies per grpId (initial deck minus every card seen outside the library).
    pub fn remaining_deck(&self) -> BTreeMap<i32, i32> {
        let mut remaining = self.my_initial_deck.clone();
        for (grp_id, outside) in &self.my_outside_library {
            if let Some(count) = remaining.get_mut(grp_id) {
                *count = (*count - outside).max(0);
            }
        }
        remaining
    }
}

fn sum_zone(zones: &BTreeMap<String, BTreeMap<i32, i32>>, key: &str) -> i32 {
    zones.get(key).map(|m| m.values().copied().sum()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(scope: &str, winner: Option<i32>) -> MatchResultEntry {
        MatchResultEntry {
            scope: scope.to_string(),
            winning_team_id: winner,
        }
    }

    #[test]
    fn detects_match_id_change() {
        assert!(match_id_changed(Some("a"), Some("b")));
        assert!(!match_id_changed(Some("a"), Some("a")));
        assert!(!match_id_changed(None, Some("b")));
        assert!(!match_id_changed(Some("a"), None));
        assert!(!match_id_changed(None, None));
    }

    #[test]
    fn classifies_win_loss_draw_and_unknown() {
        let win = vec![entry("MatchScope_Match", Some(1))];
        assert_eq!(classify_outcome(&win, 1), MatchOutcome::Win);
        assert_eq!(classify_outcome(&win, 2), MatchOutcome::Loss);

        // Match scope 存在但无胜者 → Draw，不得误退到 Game 作用域。
        let draw = vec![
            entry("MatchScope_Match", None),
            entry("MatchScope_Game", Some(2)),
        ];
        assert_eq!(classify_outcome(&draw, 1), MatchOutcome::Draw);
        let zero = vec![entry("MatchScope_Match", Some(0))];
        assert_eq!(classify_outcome(&zero, 1), MatchOutcome::Draw);

        // 只有 Game 作用域 → 回退 Game 结果。
        let game_only = vec![entry("MatchScope_Game", Some(2))];
        assert_eq!(classify_outcome(&game_only, 1), MatchOutcome::Loss);
        assert_eq!(classify_outcome(&game_only, 2), MatchOutcome::Win);

        // 完全无胜者 / 自己队伍未知。
        assert_eq!(classify_outcome(&[], 1), MatchOutcome::Draw);
        let unknown_team = vec![entry("MatchScope_Match", Some(1))];
        assert_eq!(classify_outcome(&unknown_team, 0), MatchOutcome::Unknown);
    }

    #[test]
    fn bounded_dedupe_tracker() {
        let mut tracker = MatchBoundaryTracker::new();
        for index in 0..(COMPLETION_DEDUPE_CAPACITY + 4) {
            tracker.record(format!("key-{index}"));
        }
        assert_eq!(tracker.len(), COMPLETION_DEDUPE_CAPACITY);
        assert!(tracker.is_duplicate("key-4"));
        assert!(!tracker.is_duplicate("key-0"));

        tracker.record("key-4".to_string());
        assert_eq!(tracker.len(), COMPLETION_DEDUPE_CAPACITY);
        assert!(tracker
            .recent_completions
            .front()
            .map(|key| key == "key-4")
            .unwrap_or(false));
    }

    #[test]
    fn completion_key_distinguishes_matches_and_results() {
        assert_ne!(
            completion_key("m1", "win"),
            completion_key("m1", "loss")
        );
        assert_ne!(
            completion_key("m1", "win"),
            completion_key("m2", "win")
        );
        assert_eq!(
            completion_key("m1", "draw"),
            completion_key("m1", "draw")
        );
    }
}
