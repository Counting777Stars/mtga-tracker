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

/// 诊断用：一帧内某张牌的单个存活实例（FIX-OPP-COUNT 取证，临时）。
#[derive(Debug, Clone)]
pub struct OppLiveInstance {
    pub iid: i32,
    pub grp_id: i32,
    /// 对外输出的区域语义（保持既有 `revealed_hand` / `battlefield` / ... 不变）。
    pub zone: String,
    /// 诊断用来源区：区分 `revealed` 与 `hand`，用于定位 H1（双对象并存）。
    pub source_zone: &'static str,
    pub object_type: String,
}

/// 计数被抬升到 >=2 时的取证快照（仅用于临时诊断日志）。
#[derive(Debug, Clone)]
pub struct CountBump {
    pub grp_id: i32,
    pub prev_max: i32,
    pub new_max: i32,
    pub instances: Vec<OppLiveInstance>,
}

/// 对手已揭示卡牌的持久累计器（跨帧保留，`begin_new_game` 清空）。
#[derive(Debug, Default)]
pub struct OpponentCardTracker {
    records: BTreeMap<i32, TrackedRecord>,
    /// 4B-2：首次在 command zone 看到的对手指挥官 grp_id（粘性，施放后不清）。
    commander_grp_id: Option<i32>,
}

impl OpponentCardTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// 用当前帧「每个存活实例」更新；同一 `grp_id` 出现多次即多张并存。
    /// 只在计数创新高时提升 `max_count`，`zone` 跟随最近一次出现。
    ///
    /// 返回值仅用于临时诊断：本次把某张牌抬升到 >=2 张时的取证快照（正常无变化则空）。
    pub fn update_frame(
        &mut self,
        live_instances: impl IntoIterator<Item = OppLiveInstance>,
    ) -> Vec<CountBump> {
        let mut per_card: BTreeMap<i32, Vec<OppLiveInstance>> = BTreeMap::new();
        for instance in live_instances {
            if instance.grp_id <= 0 {
                continue;
            }
            if self.commander_grp_id.is_none() && instance.zone == "command" {
                self.commander_grp_id = Some(instance.grp_id);
            }
            per_card.entry(instance.grp_id).or_default().push(instance);
        }
        let mut bumps = Vec::new();
        for (grp_id, instances) in per_card {
            let count = instances.len() as i32;
            let zone = instances
                .last()
                .map(|instance| instance.zone.clone())
                .unwrap_or_default();
            let record = self.records.entry(grp_id).or_insert_with(|| TrackedRecord {
                max_count: 0,
                zone: zone.clone(),
            });
            let prev_max = record.max_count;
            if count > record.max_count {
                record.max_count = count;
                if count >= 2 {
                    bumps.push(CountBump {
                        grp_id,
                        prev_max,
                        new_max: count,
                        instances: instances.clone(),
                    });
                }
            }
            record.zone = zone;
        }
        bumps
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.commander_grp_id = None;
    }

    /// First opponent card ever seen in the command zone (Brawl commander).
    pub fn commander_grp_id(&self) -> Option<i32> {
        self.commander_grp_id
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
    use super::{OppLiveInstance, OpponentCardTracker};

    fn frame(tracker: &mut OpponentCardTracker, cards: &[(i32, &'static str)]) {
        let instances = cards
            .iter()
            .enumerate()
            .map(|(index, (grp, zone))| OppLiveInstance {
                iid: index as i32 + 1,
                grp_id: *grp,
                zone: zone.to_string(),
                source_zone: *zone,
                object_type: "GameObjectType_Card".to_string(),
            })
            .collect::<Vec<_>>();
        tracker.update_frame(instances);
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

    /// 诊断取证：同帧同一 grp 出现 2 个实例时必须返回 1 条 bump，且保留原始 iid/来源区。
    #[test]
    fn bump_carries_forensic_instances() {
        let mut tracker = OpponentCardTracker::new();
        let bumps = tracker.update_frame(vec![
            OppLiveInstance {
                iid: 502,
                grp_id: 98565,
                zone: "revealed_hand".to_string(),
                source_zone: "revealed",
                object_type: "GameObjectType_RevealedCard".to_string(),
            },
            OppLiveInstance {
                iid: 599,
                grp_id: 98565,
                zone: "revealed_hand".to_string(),
                source_zone: "hand",
                object_type: "GameObjectType_Card".to_string(),
            },
        ]);
        assert_eq!(bumps.len(), 1);
        let bump = &bumps[0];
        assert_eq!((bump.grp_id, bump.prev_max, bump.new_max), (98565, 0, 2));
        assert_eq!(bump.instances.len(), 2);
        assert_eq!(bump.instances[0].iid, 502);
        assert_eq!(bump.instances[1].source_zone, "hand");
    }

    #[test]
    fn command_zone_commander_is_sticky_and_cleared_with_the_match() {
        let mut tracker = OpponentCardTracker::new();
        assert_eq!(tracker.commander_grp_id(), None);
        frame(&mut tracker, &[(4242, "command")]);
        assert_eq!(tracker.commander_grp_id(), Some(4242));
        // Commander leaves the command zone when cast; the sticky id must survive.
        frame(&mut tracker, &[(4242, "battlefield")]);
        assert_eq!(tracker.commander_grp_id(), Some(4242));
        tracker.clear();
        assert_eq!(tracker.commander_grp_id(), None);
    }
}
