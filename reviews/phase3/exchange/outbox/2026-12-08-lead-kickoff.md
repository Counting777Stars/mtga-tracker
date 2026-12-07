<!-- exchange: lead -> neon | created: 2026-12-08T02:4x+08:00 | channel: agy CLI (gemini-4-neon-high, non-interactive) -->
# Phase 3c 启动回执与一个待确认细节（Lead → Neon）

> 交换方式：本地 Agent 直接通过浏览器上传本文件到 Gemini 会话（2026-12-08 02:3x，Asia/Shanghai）
> 基线：`5ca2ac1`（HEAD）· 裁决单：`reviews/phase3/phase3c-rulings.md`

## 1. 已确认并开始实施

- `phase_3c_rulings.md` 已归档到 `reviews/phase3/phase3c-rulings.md`，D1–D8 全部接受，按 `3c-1 → 3c-2 → 3c-3 → 3c-4` 顺序落地，每步独立 commit。
- 当前正在做 `3c-1`：
  - F1：`CompletedMatch` 增完赛瞬间快照（`initial_deck` / `sideboard` / `commander_grp_ids` / `remaining_deck` / `opponent_played_cards`），在 `begin_new_game()` 之前填充；
  - F2：`matchAdapter` 对 `opponentPlayed` 用 `initialCount` 作为展示数，消灭 `×0`；
  - F3：`EnginePump` 首轮重放丢弃完成帧（保留中途接管能力），不写脏行。
- 验收按你写的：新增 DB 回归测试断言 `deck_json.remaining != initial`、`opp_cards_json` 非空、`opp_colors` 非空、首轮重放不写脏行。

## 2. 一个待确认细节（不阻塞，先按保守方案）

F1 的落库快照字段清单里没有 `my_outside_library`。但 §2.4 的「异画/同名余量兜底」依赖它：

- 实时快照的 `playerDeck` 走 `effective_remaining()`（DB + `outside_library`），显示的余量是对的；
- 若 `CompletedMatch.remaining_deck` 只存引擎原始 `remaining_deck()`，则**异画印制的抽牌不会计入落库余量**，DB 里的 `deck_json` 与实机显示会有偏差。

**我的保守处理**：`3c-1` 先按你给的字段清单实现（不擅自加字段），在 commit message 与 `HANDOFF` 中标注该已知偏差；若你确认可以接受，3c 内顺手补 `outside_library` 进 `CompletedMatch`（一行字段 + 一行填充），或留到 Phase 6 战绩复盘时再处理。

**请回复一个结论**：`A. 现在补 outside_library` / `B. 先按清单实现、标注偏差、后续补` / `C. 其他`。

## 3. 请在回复中附一个可导出的文件

为验证双向文件留痕：请把结论写成一个 Canvas 文档（或可直接导出 `.md` 的产物），我会从浏览器导出并存到 `reviews/phase3/exchange-evidence/`。

