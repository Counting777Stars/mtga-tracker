//! FIX-OPP-COUNT：对手已揭示卡牌的「已证实张数」跟踪器。
//!
//! `MatchState::opponent_played_cards.count` 的语义是
//! **全对局已证实同时存在张数（信息论下界）**：对每个 `grp_id` 取历次快照中
//! 「公开 / 已揭示区域同时存活实例数」的最大值，而不是累计出现次数。
//!
//! 原因：MTGA 在卡牌从公开区回到隐藏区（如坟场 → 手牌）再重新施放时，
//! 不保证发送 `AnnotationType_ObjectIdChanged`，旧实现按实例累加会把同一张牌
//! 重复计成 ×2 / ×3（回合间「伤寒鼠」案例）。同帧最大并存数天然免疫该问题：
//!  - 同一张牌 战场(1) → 坟场(1) → 回手(0) → 重拍(1) → 再进坟(1)：历次最大值恒为 1；
//!  - 两张真实同名牌同帧/先后可见：最大值 2，正确显示 ×2。
//!
//! `zone` 仍记录「最后一次公开出现」的区域（与既有 `opponent_zone_cards` 语义一致，
//! 本期不改变该行为）。
use std::collections::BTreeMap;

use super::match_state::OpponentPlayed;

#[derive(Debug, Clone)]
struct TrackedRecord {
    max_count: i32,
    zone: String,
}

/// 对手已揭示卡牌的持久累计器（跨帧保留，`begin_new_game` 清空）。
#[derive(Debug, Default)]
pub struct OpponentCardTracker {
    records: BTreeMap<i32, TrackedRecord>,
}

impl OpponentCardTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// 用当前帧「每个存活实例」的 `(grp_id, zone)` 更新；同一 `grp_id` 出现多次即多张并存。
    /// 只在计数创新高时提升 `max_count`，`zone` 跟随最近一次出现。
    pub fn update_frame(&mut self, live_instances: impl IntoIterator<Item = (i32, String)>) {
        let mut per_card: BTreeMap<i32, (i32, String)> = BTreeMap::new();
        for (grp_id, zone) in live_instances {
            if grp_id <= 0 {
                continue;
            }
            let entry = per_card
                .entry(grp_id)
                .or_insert_with(|| (0, zone.clone()));
            entry.0 += 1;
            entry.1 = zone;
        }
        for (grp_id, (count, zone)) in per_card {
            let record = self
                .records
                .entry(grp_id)
                .or_insert_with(|| TrackedRecord {
                    max_count: 0,
                    zone: zone.clone(),
                });
            if count > record.max_count {
                record.max_count = count;
            }
            record.zone = zone;
        }
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }

    /// 输出按 `grp_id` 升序的稳定列表（与旧 `BTreeMap` 聚合顺序一致）。
    pub fn to_played_list(&self) -> Vec<OpponentPlayed> {
        self.records
            .iter()
            .map(|(grp_id, record)| OpponentPlayed {
                grp_id: *grp_id,
                count: record.max_count,
                zone: record.zone.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::OpponentCardTracker;

    fn frame(tracker: &mut OpponentCardTracker, cards: &[(i32, &str)]) {
        tracker.update_frame(cards.iter().map(|(grp, zone)| (*grp, zone.to_string())));
    }

    fn counts(tracker: &OpponentCardTracker) -> Vec<(i32, i32, String)> {
        tracker
            .to_played_list()
            .into_iter()
            .map(|entry| (entry.grp_id, entry.count, entry.zone))
            .collect()
    }

    /// 同一张牌「战场 → 坟场 → 隐藏区（回手）→ 再拍 → 再进坟」往返 3 次，恒为 ×1。
    #[test]
    fn round_trips_between_zones_count_once() {
        let mut tracker = OpponentCardTracker::new();
        frame(&mut tracker, &[(75504, "battlefield")]);
        assert_eq!(counts(&tracker), vec![(75504, 1, "battlefield".to_string())]);

        frame(&mut tracker, &[(75504, "graveyard")]);
        frame(&mut tracker, &[]); // 回到隐藏区，当前帧无公开实例
        frame(&mut tracker, &[(75504, "battlefield")]);
        frame(&mut tracker, &[]);
        frame(&mut tracker, &[(75504, "graveyard")]);

        assert_eq!(counts(&tracker), vec![(75504, 1, "graveyard".to_string())]);
    }

    /// 两张真实同名牌：同帧并存或先后可见，都应为 ×2。
    #[test]
    fn two_real_copies_count_two() {
        let mut tracker = OpponentCardTracker::new();
        frame(&mut tracker, &[(75504, "battlefield"), (75504, "battlefield")]);
        assert_eq!(counts(&tracker), vec![(75504, 2, "battlefield".to_string())]);

        frame(&mut tracker, &[(75504, "battlefield")]);
        assert_eq!(counts(&tracker), vec![(75504, 2, "battlefield".to_string())]);

        let mut sequential = OpponentCardTracker::new();
        frame(&mut sequential, &[(75504, "battlefield")]);
        frame(&mut sequential, &[(75504, "battlefield"), (75504, "graveyard")]);
        assert_eq!(counts(&sequential), vec![(75504, 2, "graveyard".to_string())]);
    }

    /// 新对局必须清零。
    #[test]
    fn clear_resets_all_records() {
        let mut tracker = OpponentCardTracker::new();
        frame(&mut tracker, &[(75504, "battlefield")]);
        tracker.clear();
        assert!(tracker.to_played_list().is_empty());
        frame(&mut tracker, &[(75504, "battlefield")]);
        assert_eq!(counts(&tracker), vec![(75504, 1, "battlefield".to_string())]);
    }

    /// `ObjectIdChanged` bounce（同一张牌换 instanceId）在最大并存算法下仍只算 1 张。
    #[test]
    fn bounced_card_with_new_instance_counts_once() {
        let mut tracker = OpponentCardTracker::new();
        frame(&mut tracker, &[(98565, "battlefield")]);
        frame(&mut tracker, &[(98565, "battlefield")]);
        assert_eq!(counts(&tracker), vec![(98565, 1, "battlefield".to_string())]);
    }
}
