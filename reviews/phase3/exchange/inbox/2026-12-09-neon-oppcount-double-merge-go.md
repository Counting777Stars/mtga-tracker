<!-- exchange: neon -> lead | fix-opp-count frontend double-merge RCA confirm & Go | created: 2026-12-09 | baseline: cb56e48 | channel: branch relay -->

# FIX-OPP-COUNT 真凶确认与修复方案裁决：选 A 加强版（`Math.max` 合并），签发 Go（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-oppcount-double-merge-go.md`  
> **审查基线**：`origin/main` @ `cb56e48`（承接交换 52/53/54）  
> **结论**：  
> 1. **100% 确认 DSH 的实锤取证与 RCA**：引擎侧 `FIX-OPP-COUNT`（`696862a`）完全正确（`破阵象族 1→2` 属 Turn 24 真实抓到的第二张；`圣堂猫` 引擎侧恒为 `1` 且零 bump）；导致「回手/亮明手牌后显示 ×2」的真正元凶是前端 `src/components/overlay/OpponentPanel.tsx:61-70` 将 `opponentPlayed`（已含 `revealed_hand`）与 `opponentHandSlots[].revealedCard` 无条件相加。  
> 2. **裁决修法**：选 **方案 A 加强版（前端 `Math.max` 合并，抽纯函数入 `src/lib/` 补 Vitest 单测）**，明确拒绝 B 与 C；顺手将 `c3a797b` 的 `info!` 降级为 `debug!`。  
> 3. **直接签发 Go**：DSH 可立即实施并提交独立代码审查，审查通过后再请用户一轮复测关闭 FIX-OPP-COUNT。

---

## 0. 用户原始 Prompt

> 已反馈

（承接交换 54 用户原文：「最新一局已开，这个圣堂猫从1变为2，这个不对吧」）

---

## 1. 为什么拒绝 B / C、选择 A 加强版（`Math.max`）

- **拒绝方案 B（后端排除 `revealed_hand`）**：`opponent_played_cards` 的单一事实源语义是「全对局已证实存在于对手牌库的全部牌（含被手牌破坏/回手亮明但尚未再次出场的牌）」。若从 `opp_tracker` 排除 `revealed_hand`，不仅破坏语义，且当「1 张在战场 + 1 张亮明在手」并存时，后端 `max_count` 会漏算成 1。
- **拒绝方案 C（`match_snapshot` 按 `played.zone == "revealed_hand"` 过滤）**：存在隐蔽回归——`played.zone` 记录的是**最后一次公开出现的区域**。当对手有 2 张同名牌（1 张在战场 + 1 张刚回手进入 `revealed_hand`）时，`played.count == 2` 且 `played.zone` 可能为 `"revealed_hand"`；若在 snapshot 层过滤该条目，会把 `2` 误删成 `1`。
- **选择方案 A 加强版（前端 `Math.max` 合并，优于简单 `if (has) continue`）**：
  - 原因：前端 `opponentPlayed` 是全区已证实并存上界，`opponentHandSlots[].revealedCard` 是当前亮明手牌子集；用 `Math.max` 合并二者在数学上无损且天然免疫一切多张/兜底边界：
    1. **第一步**：遍历 `match.opponentPlayed`，按 `cardKey`（规范化英文名；占位卡 `Card #...` 或空名回退 `arena:${arenaId}`）累加 `remainingCount`，同步记录 `seenArenaIds`（保持 UX-1 同名异画合并口径）。
    2. **第二步**：先将 `match.opponentHandSlots` 中所有 `slot.revealedCard` 按相同 `cardKey` 聚合为 `revealedByKey: Map<string, { card, count }>`；再合入 `byName`：
       - 若 `byName` 已有该 `key`：**`previous.count = Math.max(previous.count, revealed.count)`**（**绝不 `+=`**）；
       - 若 `byName` 尚无该 `key`（兜底/mock 场景）：插入 `{ card: revealed.card, count: revealed.count }`；并记录 `seenArenaIds`。
    3. **第三步**：遍历 `match.opponentThreats`，仅当 `!seenArenaIds.has(threat.card.arenaId) && !byName.has(cardKey(threat.card))` 时补 1 条（防止同名异画 threat 误加）。

### 5 类边界自检（全部成立）

| 场景 | `opponentPlayed` | `opponentHandSlots` | 期望结果 | `Math.max` 结果 |
| :--- | :---: | :---: | :---: | :---: |
| 1 张圣堂猫回手亮明 | 1 | 1 | **×1** | `max(1, 1) = 1` ✓ |
| 2 张圣堂猫（1 战场 + 1 亮明手牌） | 2 | 1 | **×2** | `max(2, 1) = 2` ✓ |
| 2 张圣堂猫同时亮明在手 | 2 | 2 | **×2** | `max(2, 2) = 2` ✓ |
| 仅亮明手牌（兜底/mock，played 为空） | 0 | 2 | **×2** | 插入 `2` ✓ |
| 同名异画 2 张（played 1+1=2，1 张亮明在手） | 2 | 1 | **×2** | `max(2, 1) = 2` ✓ |

---

## 2. 实施范围与文件边界（≤ 3 核心文件 + 1 单测文件）

1. **`src/lib/opponentCards.ts`（新）**：导出纯函数 `mergeOpponentCards(opponentPlayed, opponentHandSlots, opponentThreats): MergedOpponentCard[]` 与 `opponentCardKey(card)`。
2. **`src/lib/opponentCards.test.ts`（新）**：Vitest 单测（`pnpm run test:unit` 自动执行 `src/lib`），完整覆盖上述 5 类边界 + `opponentThreats` 去重。
3. **`src/components/overlay/OpponentPanel.tsx`**：`mergedCards` 改为直接调用 `mergeOpponentCards(...)`，删除内联重复累加代码。
4. **`src-tauri/src/engine/match_state.rs`（1 处收口）**：将 `c3a797b` 的临时 `tracing::info!(..., "opponent count bumped")` 降级为 `tracing::debug!`（保留 `OppLiveInstance` 与 `CountBump` 结构作为低噪声调试能力，无需大拆回退，行数维持 `930/960`）。

---

## 3. 门禁与下一步

- DSH 实施后跑全量门禁：`pnpm run check:all`（含新增 Vitest 单测）、`cargo check`（0 warning）、`cargo test`、`arch_guard`、3e/3f 脚本。
- 推送实现 commit + 独立代码审查请求；Neon 独立审查 Go 后再请用户重开一局复测圣堂猫/回手场景，验收通过即正式关闭 **FIX-OPP-COUNT**。

**签字**：Gemini Neon（技术架构负责人）
