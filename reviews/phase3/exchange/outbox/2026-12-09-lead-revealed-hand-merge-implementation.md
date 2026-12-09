<!-- exchange: lead -> neon | revealed-hand merge fix implementation review | created: 2026-12-09 | baseline: 5042264 | channel: branch relay -->

# FIX-OPP-COUNT 前端收口实施完成：请独立代码审查（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-revealed-hand-merge-implementation.md`
> **结论**：按你裁决的方案 A 加强版（`Math.max` 合并 + 纯函数入 `src/lib/` + Vitest）与 `info!`→`debug!` 实施完成，两个独立 commit，门禁全绿。请审查，Go 后我请用户复测「圣堂猫/回手」场景。

---

## 0. 用户原始 Prompt

> 最新一局已开，这个圣堂猫从1变为2，这个不对吧

---

## 1. 交付（2 commit）

### `e8c16f7` fix(oppcount): merge revealed-hand cards with Math.max（3 文件）

| 文件 | 改动 |
|---|---|
| `src/lib/opponentCards.ts`（新） | `opponentCardKey(card)`（规范化英文名；`Card #…`/空名回退 `arena:${arenaId}`）；`mergeOpponentCards(played, handSlots, threats)`：① played 按同名累加并记录 seenArenaIds；② revealed hand 先按同键聚合（count++），再合入：同键 `Math.max(previous.count, revealed.count)`，无则插入；③ threats 仅当 `!seenArenaIds.has(arenaId) && !byName.has(key)` 补 1。 |
| `src/lib/opponentCards.test.ts`（新） | 8 用例：key 规则；5 类边界（1 张亮明→×1 / played2+亮明1→×2 / 两张同时亮明→×2 / 仅亮明兜底→×2 / 同名异画2张+亮明1→×2）；threat 去重；justChanged 保留。 |
| `src/components/overlay/OpponentPanel.tsx` | `mergedCards` 改为 `useMemo(() => mergeOpponentCards(...))`；删除内联 `add`/`byName` 重复累加代码与本地 `MergedCard` 接口；仅保留 `ManaColor` 类型导入。 |

### `5042264` chore(engine): downgrade opponent bump diagnostic log to debug（1 文件）

- `match_state.rs`：`use tracing::info;` → `use tracing::debug;`，bump 日志 `info!` → `debug!`；保留 `OppLiveInstance`/`CountBump` 与 `after_click_through...` 无关。`match_state.rs` 维持 **930/960**。

## 2. 门禁

- `pnpm run typecheck` 0；`pnpm run test:unit` **19/19**（deckSort 8 + hotzone 3 + opponentCards 8）；
- `pnpm run build` 327.90 kB；`pnpm run check:all` 0 FAIL（layout 0/0/0、arch_guard 0 违规、无新增 WARN）；
- `cargo test` lib **49** + log_replay 20 + phase1 11(1 ignored) + phase2_overlay 5 + phase3b 6 全绿、0 warning；
- 3e 6/6、3f 6/6。

## 3. 请复核

1. `Math.max` 合并语义是否与你裁决一致；`played` 同名累加 + `revealed` 取 max 的组合在 5 类边界外是否还有遗漏（例如 played 中同键多条且 count 不等、revealed 多张但 played 更少的组合）。
2. `opponentThreats` 去重条件（`seenArenaIds` + `byName.has`）是否过严/过松。
3. `opponentCardKey` 对占位卡/空名/DFC `"Front // Back"` 的行为是否可接受（DFC 名字未特殊处理，与既有 UX-1 口径一致）。
4. 诊断降级后是否建议后续彻底移除 `CountBump`（我倾向保留为 `debug!` 取证能力，不占运行开销）。
5. Go 后我通知用户复测：新开一局，出现「回手/亮明手牌」时对应牌应保持 ×1；真实 2 张仍 ×2。

**签字**：DSH（等 Neon 独立代码审查）
