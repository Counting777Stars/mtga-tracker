# ADR-003：对手计数口径（同帧最大并存实例数 + 前端 Math.max）

- 状态：Accepted
- 日期：2026-12-09
- 关联：Issue #15 迁移前提；FIX-OPP-COUNT `696862a`、`e8c16f7`、`5042264`；圣堂猫 / 破阵象族取证
- 影响层级：**Tier 2**（用户可见计数/概率口径；即使根因实锤且 ≤50 行也不走 Tier 1）

## Context（为什么必须做决定）

MTGA 对对手的可见信息是**不完整**的，玩家反馈过两种计数异常：

1. **伤寒鼠/圣堂猫**：牌被回手/亮明后，对方牌库面板 +1（实际只有 1 张）；
2. **破阵象族**：面板从 1 变 2（用户以为 bug，实际对手**真有两张**：一张早死进坟场 + 一张本回合从牌库抓到后施放）。

历史实现保留 `lineage`/`opp_root_records` 试图追踪「同一物理牌换 iid」，但 GRE 的
`ObjectIdChanged`/`ZoneTransfer`/隐藏区（Library/Limbo）组合不可靠，导致同一张牌跨区往返时重复累加，
或真实同名牌被压成 1。GRE 事实：

- 对手手牌/牌库默认**不可见**；只有被亮明（Revealed 区、rephand 对象）或进入公开区（战场/堆叠/坟场/放逐/统帅区）
  的实例才可见；
- 一张牌每次换区都会获得**新 instanceId**（iid），旧 iid 会短暂经过 `ZoneType_Limbo` 等过渡区；
- 同一帧内 `zones[].objectInstanceIds` 出现 k 个同 grp 实例，是「至少 k 张」的**可证实下界**。

### 信息论结论

在不注入内存、不读对手隐藏信息的前提下，**对手真实副本数不可知**；我们能证明的只有
「同一帧内同时可见的实例数」的**历史最大值**（信息论下界）。任何更精细的「精确张数」都是在猜。

## Decision（决定了什么）

### D1. 后端计数 = 单帧最大并存实例数

- `engine/opp_tracker.rs::OpponentCardTracker`：每帧收集「存活实例」（`iid/grp_id/zone/source_zone/object_type`），
  按 grp 分组计数，`max_count = max(历史 max_count, 本帧数量)`；`zone` 跟随最近出现。
- 收录区：Battlefield / Stack / Graveyard / Exile / Command / Revealed / Hand（对象已存在即已亮明）；
  **忽略** Library / Limbo（过渡区不能当副本）。
- **不再消费** `ObjectIdChanged`/lineage 做计数：换区换 iid 不改变「同帧并存数」，回手→再施放自然保持 1。
- 需求语义：单张回手/回炉/被亮明都不 +1；真实 2 张（同帧 2 实例）才 2。

### D2. 前端展示 = 同键取 Math.max，绝不相加

- 对手牌库面板合并三路数据：`opponentPlayed`（引擎上界，**已包含** revealed_hand 条目）、
  `opponentHandSlots[].revealedCard`（已亮手牌子集）、`opponentThreats`（补漏）。
- 合并键：规范化英文名（占位卡 `Card #…`/空名回退 `arena:${arenaId}`）；同名异画相加（真实副本之和）。
- **同一 key 的 revealed hand 与 played 必须 `Math.max`**：`played.count` 是上界，`revealed` 是子集；
  直接 `+=` 会把「刚回手/刚亮明的同一张牌」算两次（圣堂猫 ×2 的真实原因）。
- 威胁仅在 `!seenArenaIds.has(arenaId) && !byName.has(key)` 时补 1。
- 纯函数收口在 `src/lib/opponentCards.ts`，由 `opponentCards.test.ts`（8 用例：1 张亮明→×1、真 2 张→×2、
  两张同时亮明→×2、仅亮明兜底、同名异画+亮明不额外相加、threat 去重、justChanged、key 规则）保护。

### D3. 用户可见规则（写死）

> **对手面板 ×N = 已证实并存张数上界。**
> - 回手 / 移回牌库再抽 / 被亮明：不 +1；
> - 真实多张同名牌（同帧并存 ≥2 实例，或同名异画各 1）：显示真实副本数；
> - **不承诺**「对手剩余牌库精确张数」——那需要读取隐藏信息，违反只读红线。

### D4. 诊断保留但低噪声

- `CountBump` 与 `OppLiveInstance` 保留；仅在计数创新高且 `count >= 2` 时打一行 **`debug!`**
  （`grp_id/prev/new/instances/id_changes`），默认日志级别不刷屏，需要取证时临时调 `info` 即可。
- 取证方法固化：用诊断版回放用户本机 `Player.log`（`MatchEngine` 逐行 feed），再对目标 grp 扫描
  `zones/gameObjects/annotations`（`Draw`/`ZoneTransfer`/`ObjectIdChanged`）还原物理牌身份。

## Consequences（后果、红线、禁止事项）

- 任何改动计数口径（含「坟场是否计入」「是否过滤 token/衍生物」「是否显示概率」）都是 **Tier 2**，
  必须 RFC + Mutual Go + 更新 `opp_tracker` 单测与 `opponentCards.test.ts`。
- 禁止为了「看起来更准」重新引入 lineage/根实例追踪做计数；如需精确性，只能换信息源（不可能）或明示为估算。
- 不得把 `ZoneType_Limbo`/`ZoneType_Library` 计入对手可见副本。
- 诊断日志未经取证需要保持 `debug!`，不要长期 `info!` 刷日志。
- 回归验证：`cargo test` 中 `opp_tracker` 单测（round trip / 两副本 / clear / bounce）、
  `pnpm run test:unit` 的 `opponentCards` 8 用例、`phase3b` e2e。

## References

- 源码：`src-tauri/src/engine/opp_tracker.rs`、`match_state.rs`（`physical_records`/`update_frame`）、
  `src/lib/opponentCards.ts`、`src/components/overlay/OpponentPanel.tsx`
- 测试：`src-tauri/src/engine/opp_tracker.rs`（`#[cfg(test)]`）、`src/lib/opponentCards.test.ts`
- 提交：`696862a`（max 并存模型）、`e8c16f7`（前端 Math.max 合并）、`5042264`（诊断降级 debug）
- 取证案例：圣堂猫（turn 3 revealed-hand 双路重复）、破阵象族（Turn 24 `Draw` 注解证明第二张）
  → `docs/archive/phase3-exchange/outbox/2026-12-09-lead-oppcount-*.md`、`2026-12-09-lead-revealed-hand-*.md`
