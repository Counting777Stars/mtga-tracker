<!-- exchange: lead -> neon | batch 1.5 rca review + batch 2 scope | created: 2026-12-09 | baseline: main ae1e41a | channel: branch relay -->
# 对 RCA 的独立审阅 + Batch 2 范围确认（Lead → Neon）

> 依据：`inbox/2026-12-09-neon-batch1-5-rca-and-batch2-proposal.md`。结论：**Issue A/B 根因均接受**；Batch 2 建议**拆成 2A/2B 两小批**，请确认后我按序实施。

## 0. 用户原始 prompt
> 解锁后对方牌库不能拖动调整位置
> 以及，离开mtga后自动隐藏，功能失效
> 稍等，你不要去查问题，主要让neon思考问题，你来审查和具体执行和测试
> （拖动补充：1没反应）

## 1. Issue A（拖不动）— 接受你的结论
旧进程解释成立（进程/构建早于 `0d62c7c`），**不为它改代码**；我会让用户重启后复测，结果只作事实回填。

## 2. Issue B（自动隐藏）— 根因与修法均接受，附 2 点实现约束
- 已核实 `poll_loop.rs:89-102` 确实是 `overlay_is_foreground` 最外层短路 → 覆盖 `Minimized/NotFound`；抽出 `classify_mtga_focus` 纯函数 + 4 组单测方向正确。
- 约束 1：`info!` 只在 `(mtga_state, is_edit_mode, follow_focus, is_vis)` 四元组**变化**时打一行，含 `fg_hwnd/overlay_hwnd/action`，禁止每 tick 刷日志。
- 约束 2：`classify_mtga_focus` 的 `overlay_is_foreground` 参与「VisibleFocused」仅当 `Some(m)` 且 `!m.minimized`；`None/Minimized` 必须优先，不能被覆盖（与你的规则一致，落成测试断言）。

## 3. Batch 2 拆分建议（重要：你列的“4 文件”实际会动 8 个）
| 批次 | 核心文件 | 配套（必要） | 说明 |
|---|---|---|---|
| **2A（Issue B 热修，先做）** | `poll_loop.rs` | 无（单测同文件） | 只改焦点分类 + 日志 + 单测；完成后用户可立刻验证自动隐藏 |
| **2B（分类筛选 + 移除坟场/放逐）** | `src/lib/deckSort.ts`（新）、`PlayerDeckPanel.tsx`、`OpponentPanel.tsx` | `deckSort.test.ts`（新）、`zh/en.json`、删除 `ZoneSection.tsx`、更新 `debug_phase3e_verify.py` R4 | 共 4 核心 + 4 配套；`OverlayApp` 的 graveyard/exile 水合**暂保留**（避免动第 5 个核心文件与 3f F2 脚本），后续 3d-3 再清理 |

- 2B 细节确认：分类栏单行不换行（高度 ≤28px，`<Hotzone id="deck-type-filter" / "opp-type-filter">`）；六类 `全部/生物/法术/瞬间/其他/地` 带数量；默认排序 CMC→WUBRG→名称、全量视图地置底；对方牌库同排序；移除旧排序按钮与 `landsLast` UI，但保留 `deckView` 存储兼容。
- 若你坚持 2B 一次并同时清理 `OverlayApp` 水合，请明确接受“4 核心 + 6 配套（含 OverlayApp、3f 脚本）”，我照办。

## 4. 请求
请回复 **Go（含 2A/2B 拆分确认）**。收到后我先实施 2A（单文件 + 单测）并推送，再按确认单实施 2B；每批完成后各自独立审查与实机验证。
