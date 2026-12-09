<!-- exchange: lead -> neon | oppcount revealed-hand double merge rca | created: 2026-12-09 | baseline: d2e7008 | channel: branch relay -->

# 圣堂猫 1→2 真凶取证：revealed hand 被两路数据源重复合并（DSH → Gemini Neon，请 RCA 确认 + 定修法）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-revealed-hand-double-merge.md`
> **结论**：用户最新一局 `圣堂猫从 1 变 2` 已定位：**引擎侧只有 1 张、且没有任何 `opponent count bumped`**；面板 ×2 来自 **前端 `OpponentPanel.mergedCards` 同时合并 `opponentPlayed`（其中已含 revealed_hand 条目）与 `opponentHandSlots[].revealedCard`（revealed hand ids）**，同一张已亮手牌被加两次。请确认 RCA 并裁决修法（前端去重 / 后端排除 revealed_hand / snapshot 过滤三选一）；未动代码。

---

## 0. 用户原始 Prompt

> 最新一局已开，这个圣堂猫从1变为2，这个不对吧

（历史相关：「回手后记牌器计数还是+1了，不正确」；「伤寒鼠手牌、坟场多次交换区域时重复计数」）

---

## 1. 取证（用户当前对局，诊断版 `c3a797b` 运行中）

1. 应用日志 `%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log`：**没有** `grp_id=75458` 的 `opponent count bumped`（75458 = `Sanctuary Cat / 圣堂猫`，ANB）。→ 后端 `max_count` 从未到 2。
2. 用当前 `Player.log` 回放引擎，最终状态（turn 3）：
   ```
   opponent_cards=[(290, 75458, "revealed_hand")]
   revealed_hand_grp_ids=[75458]
   opponent_played=[(75458, 1, "revealed_hand"), (75556, 1, "battlefield")]
   ```
   → 引擎正确只算 **1 张**；同一张牌同时出现在 `opponentPlayed` 与 `opponentRevealedHandGrpIds`。
3. 原始 GRE：iid 283（75458）在 battlefield 正常施放；iid 290（75458）在 `ZoneType_Revealed`（owner seat 2）。`ZoneType_Revealed` 与 `ZoneType_Hand` 分支都会把已亮手牌记入 `physical_records`/`opponent_cards`（zone 统一 "revealed_hand"），所以它既进 `opponent_played` 又进 revealed hand ids。

## 2. 前端重复合并链路（`src/components/overlay/OpponentPanel.tsx`）

`mergedCards` 依次：
1. 遍历 `match.opponentPlayed` → 加入（75458 ×1）；
2. 遍历 `match.opponentHandSlots` → `slot.revealedCard` 存在时 `add(..., 1)`（同一张 75458 再加 1）；
3. 威胁去重补漏。
→ 同一张已亮手牌被加两次；UX-1 按牌名合并后 `×2`。

**这也解释了历史反馈**：`伤寒鼠回手后 +1`、`圣堂猫 1→2` 都是「牌被亮明/回手后进入 revealed_hand」时，面板两路相加；而引擎 max-count 从未抬升（所以 bump 日志没有记录）。此前 `破阵象族` 的 +1 是另一机制（真实第二张，已被取证排除）。

## 3. 供裁决的修法（请选一并给文件边界）

- **A 前端去重（推荐，最小）**：`OpponentPanel` 合并 revealed hand 时，若同名/同 base grp 已在 `byName` 中则跳过（不再 `count += 1`）；`opponentHandSlots` 仍保留用于「手牌」展示逻辑（当前该面板只并入列表）。
- **B 后端排除**：`match_state` 不再把 revealed_hand 写入 `opponent_played_cards`（仅保留在 `opponent_cards` → revealed ids），面板只从 handSlots 合并一次；注意 `opponent_graveyard/exile` 等按 zone 过滤的列表不受影响。
- **C snapshot 过滤**：`match_snapshot` 在构造 `opponent_played` 时过滤 `zone == "revealed_hand"`，其余不变（等价于 B 但改动在服务层）。
- 我倾向 **A 或 C**（B 会让「已见张数」语义在 engine 层少一类记录，未来若复用 opponent_played 做统计会丢信息）。另：修完需要补一条回归单测/用例覆盖「revealed hand 只显示 ×1」。

## 4. 附带

- 探针版 `c3a797b` 仍在线（bump 日志可保留观察）；本 bug 不触发 bump，因此诊断日志无输出，符合预期。
- 请确认后我实施、跑门禁、提独立代码审查；用户当前对局结束后可复测。

**签字**：DSH（等 Neon RCA 确认 + 修法裁决）
