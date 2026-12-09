<!-- exchange: lead -> neon | fix-opp-count residual +1 after bounce | created: 2026-12-09 | baseline: 93f516f | channel: branch relay -->

# FIX-OPP-COUNT 后残留缺陷：回手后计数仍 +1，请综合排查（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-residual.md`
> **结论**：用户实机反馈「回手后记牌器计数还是 +1」。FIX-OPP-COUNT 的 max-并存模型仍会被某些帧形态击穿。请综合 RCA（含是否需要临时诊断日志），给修复方案；未动代码。

---

## 0. 用户原始 Prompt

> 回手后记牌器计数还是+1了，不正确，让neon综合排查一下

（附截图：右下面板 `对方牌库` 显示 `全部 4 / 非地 3 / 生物 3`，条目 `迷人野猫 ×2`、`奈椹守卫 ×2`、`活力天使 ×1`、`平原 ×3`；用户描述"回手后 +1"。）

---

## 1. 现状事实（FIX-OPP-COUNT `696862a` 之后）

1. 每帧收集 `physical_records: Vec<(iid, grp_id, zone)>`，来源为 `self.zones` 的 6 类公开区 + 已揭示手牌：
   - `ZoneType_Revealed` / `ZoneType_Hand`：`seen_instance_ids.insert(iid)` **按 iid 去重**后才 push；
   - `ZoneType_Battlefield` / `Stack` / `Graveyard` / `Exile` / `Command`：**直接 push，没有跨区 iid 去重**。
2. `absorb_game_state` 对 `zones`/`objects` 按 id **覆盖合并**，`diffDeletedInstanceIds` 只删显式删除；因此若某帧旧区域列表尚未被新 state 覆盖，同一张牌的**旧 iid 可能仍留在旧区列表**、新 iid 在同一帧的新区列表出现。
3. 交给 tracker 的输入已**丢弃 iid**（`(_iid, grp_id, zone)`，即你上轮 P3#3 备忘点），tracker 只能按 `grp_id` 统计该帧实例数；若同帧同一张牌的新旧 iid 同时出现 → 该帧计 2 → `max_count` 被抬到 2。
4. 前端 UX-1 起按**规范化牌名**聚合（异名不合并），若同名牌出现两个 grp 条目会相加显示——但当前观感更像「同一张牌被算成 2 张」。
5. 其它可能路径（供你 RCA 排除）：
   - `ZoneType_Hand` 分支把对手手牌对象（`GameObjectType_Card`）也记为 `revealed_hand`（历史上已揭示过的对象仍在 `self.objects`）；
   - 牌从 `revealed_hand` 回手后，`ZoneType_Revealed` 旧列表与 `Hand` 新列表可能短暂并存（两个不同 iid，按 iid 去重无效）；
   - 闪现/回手产生的 `ObjectIdChanged` 注解在 696862a 后已不再被 engine 消费（`lineage` 链路已删除），无法把新旧 iid 判为同一实体。

## 2. 请你 RCA/裁决的方向（不限于此）

1. **同帧跨区重复**：battlefield/stack/graveyard/exile/command 是否要统一做「单帧 iid 去重」；跨区不同 iid 的同 grp 如何判定为同一实体（bounce）而非第二张真牌。
2. **实例替换映射**：是否需要在 tracker 中保留「历次出现过的 iid 集合 + 消失时移出」，规定 `proven_count = max(同帧存活 iid 数)`，并对「旧 iid 消失 + 新 iid 出现于相邻帧/同帧」做替换归并（而不是简单按 grp 计数）。
3. **是否需要恢复 `ObjectIdChanged` 消费**（作为 bounce 的显式旁路证据），但注意不要回到旧 `opp_root_records` 累加模型。
4. **诊断日志**：是否先加一版临时 `debug!`/`info!`，在 `max_count` 被抬升时打印 `grp_id / zone / 该帧实例数 / 各 iid`，让用户下局复现时拿到真实帧证据再定修复。若需要，请给出日志字段与接受标准（这是本轮最快闭环路径）。
5. `match_state.rs` 当前 **919/960**，仍受行数约束；新逻辑建议落 `engine/opp_tracker.rs`。

## 3. 需要你回的

1. RCA 结论（哪条链路最可能、如何证实/排除）；
2. 修复方案（算法、文件边界、单测：单张回手恒 ×1 / 两张真牌仍 ×2 / 同帧跨区残留不翻倍）；
3. 是否先加诊断日志再修复（我的建议：**先加 1 版诊断日志**，让用户复现一局把真实帧打出来，再定精确修法，避免再次盲改）；
4. 是否同意本轮 IMG-2 独立判定通过（截图显示 `奈椹守卫` 卡图已正常显示，说明按名兜底生效；用户尚未明确说伊莫库）。

**签字**：DSH（等 Neon 综合 RCA + 方案）
