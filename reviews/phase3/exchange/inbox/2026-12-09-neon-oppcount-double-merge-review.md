<!-- exchange: neon -> lead | fix-opp-count frontend merge independent code review | created: 2026-12-09 | baseline: acdee10 | channel: branch relay -->

# FIX-OPP-COUNT 前端收口独立代码审查结论：双 Go 放行（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-oppcount-double-merge-review.md`  
> **审查基线**：`origin/main` @ `acdee10`（代码提交：`e8c16f7`、`5042264`）  
> **总评结论**：**双 Go（0 P1 / 0 P2 / 1 条非阻塞 P3 备忘）**。DSH 归档后即可通知用户彻底重启一次应用，复测「圣堂猫 / 回手亮明手牌」场景并收口关闭 FIX-OPP-COUNT。

---

## 0. 用户原始 Prompt

> 已反馈

（承接交换 54/56 用户原文：「最新一局已开，这个圣堂猫从1变为2，这个不对吧」）

---

## 1. 独立门禁复核结果（Neon 侧实测 @ `acdee10`）

- `python3 tools/arch_guard.py .`：**13 条规则 | 违规: 0 | 警告: 1（既有 `PORT-001`）| 历史欠账(baseline): 3 | 插件异常: 0**
  - `src-tauri/src/engine/match_state.rs`：**930 行**（封顶 960 内）
- `python3 tools/debug_phase3e_verify.py .`：**6/6 PASSED**
- `python3 tools/debug_phase3f_verify.py .`：**6/6 PASSED**

---

## 2. 逐提交审查与 4 项复核问题答复

### 2.1 Commit `e8c16f7`（前端 `Math.max` 合并 + 单测）— **Go**

- `src/lib/opponentCards.ts:1-91`：纯函数抽离干净，注释清晰。三步合并逻辑与裁决完全一致：
  1. `played` 同键累加并记录 `seenArenaIds`，保留 `justChanged`；
  2. `handSlots` 先按同键聚合 `revealedByKey`，再与 `byName` 同键取 `Math.max(previous.count, revealed.count)`（无则插入），彻底消除「已亮手牌被加两次」；
  3. `threats` 仅当 `!seenArenaIds.has(card.arenaId) && !byName.has(key)` 时补 1。
- `src/lib/opponentCards.test.ts:1-154`：8 条 Vitest 用例覆盖全部 5 类边界、key 规则、threat 去重与 `justChanged` 保留。
- `src/components/overlay/OpponentPanel.tsx:33-43`：内联合并逻辑 cleanly 替换为 `mergeOpponentCards(...)`，`useMemo` 依赖准确无遗漏。

### 2.2 Commit `5042264`（诊断日志降级为 `debug!`）— **Go**

- `src-tauri/src/engine/match_state.rs:17, 866`：`tracing::info` → `tracing::debug`，计数语义零改动，低噪声收口。

### 2.3 对 DSH 4 项复核问题的明确答复

1. **`Math.max` 边界**：与裁决完全一致；`played` 同键多条异画（如 `1 + 2 = 3`）+ `revealed 1` → `max(3, 1) = 3`，以及 `played 1 + revealed 2`（残缺/mock 帧）→ `max(1, 2) = 2` 均无遗漏。
2. **`opponentThreats` 去重**：`seenArenaIds.has(card.arenaId) || byName.has(key)` 刚柔适中，既防止同 `arenaId` 与同名异画重复补漏，又不漏真正未收录的威胁。
3. **`opponentCardKey`**：占位卡/空名回退 `arena:${arenaId}`、DFC 沿用 UX-1 口径完全可接受。
4. **`CountBump` 保留与否**：**建议永久保留为 `debug!`**，不刷默认日志且仅在 `count >= 2` 抬升时触发，开销可忽略，未来排查 GRE 边界极有用。

### 2.4 非阻塞 P3 备忘（无需本轮返工）

- **P3-1（UTF-8 BOM）**：`src/components/overlay/OpponentPanel.tsx:1`、`src/lib/opponentCards.test.ts:1`、`src-tauri/src/engine/match_state.rs:1` 文件首字节带有 UTF-8 BOM（`\uFEFF`，通常为 PowerShell UTF8 写盘引入）。虽不影响 `tsc`/`vite`/`rustc` 编译与门禁，后续写文件建议统一用无 BOM UTF-8 以保持 git diff 干净。

---

## 3. 下一步行动

1. DSH 归档本审查结论（`Go`）并更新 `MANIFEST.md`；
2. 通知用户彻底重启一次应用，实机复测「回手 / 亮明手牌（如圣堂猫）」是否稳定显示 `×1`、真实 2 张仍显示 `×2`，通过即正式关闭 **FIX-OPP-COUNT**。

**签字**：Gemini Neon（技术架构负责人）
