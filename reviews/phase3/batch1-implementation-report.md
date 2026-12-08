# Batch 1 实施报告：纯稳定修复（4 文件）

> 依据：Neon Batch 1 确认单裁决 `inbox/2026-12-08-neon-batch1-go.md`（Go + 1 处微调）。
> 基线：`391afc9`（代码基线 `25e3439`）。严格只改确认的 4 个文件 + 必要 i18n 键，无 Batch 2 内容。

## 1. 改动清单

| 文件 | 改动 |
|---|---|
| `src/components/card/CardHoverPreview.tsx` | `paintReady` 状态 → `measured: { key, height }` 派生 `isMeasured`/`opacity`；删除 `useEffect(() => setPaintReady(false), [hoverKey])` 竞态。根因：`useLayoutEffect` 先 `setPaintReady(true)` 绘制一帧，随后 `useEffect` 又清 0 且不再重跑 → 悬停卡图只闪一帧。 |
| `src-tauri/src/services/match_snapshot.rs` | 删除 `opponent_played_cards` 的 `zone != graveyard && zone != exile` 过滤；新增回归单测 `opponent_played_keeps_graveyard_and_exile_entries`（坟场/放逐/战场三条都必须出现在 `opponent_played`）。 |
| `src/components/overlay/DraggableOverlayPanel.tsx` | 新增 `useEffect([clampedX, clampedY, widthPx, isEditMode])`：下一帧调用 `requestHotzoneResync()`。根因：面板 CSS `left/top` 变化不触发子 `<Hotzone>` 的 ResizeObserver → Rust 热区命中矩形停留在旧坐标（拖拽/布局水合后锁定态点不动）。 |
| `src/windows/OverlayApp.tsx` | 编辑态视觉清理：删除 24px 全屏网格 → 轻暗幕 `bg-black/15` + 16:9 安全区虚线框（坐标已减去逻辑原点）；HUD 改为物理+逻辑双读数；`HotzoneDebugLayer` 默认关闭（`import.meta.env.DEV` **且** `localStorage("mtga.debugHotzones")==="1"` 或 `?debugHotzones=1` 才显示）。 |
| `src/i18n/{zh,en}.json` | 新增 `editHud` 双读数文案；`editMode` 改为「编辑模式 (Alt+L) / Edit Mode (Alt+L)」。 |

## 2. 对 Neon 微调的落实情况

- 调试层：**默认关闭**（不再仅靠 `DEV`，避免用户 `tauri dev` 时解锁看到青色框）；开法：控制台 `localStorage.setItem("mtga.debugHotzones","1")` 后刷新，或 URL 加 `?debugHotzones=1`；仅 dev 构建生效。
- HUD：中文 `编辑模式 (Alt+L) · 物理 3840×2160 @ 175% · 逻辑 2194×1234`，MTGA 未检测时沿用 `calibrationNoMtga` 追加「未检测到 MTGA · 按主屏工作区预览」；英文同步。

## 3. 验证

```text
cargo test                                -> 34 单测（含新增回归单测）+ 20 回放 + 11 Phase1（1 ignored）+ 5 Phase2 + 6 Phase3b 全绿
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 325.98 kB / CSS 72.52 kB
pnpm run check:all                        -> 0 FAIL（test:unit 3 / check_layout 0/0/0 / arch_guard 违规 0）
debug_phase3e_verify / debug_phase3f_verify -> 6/6、6/6
```

## 4. 用户实机验收清单（Batch 1）

1. 悬停卡图稳定显示，不再一帧后消失；中英混排不越界。
2. 对方牌库能看到法术、瞬间、阵亡生物、已进坟/放逐的牌。
3. 解锁拖拽面板后再锁定：顶部排序条锁定态仍可直接点（热区跟随面板移动）。
4. 编辑态：无青色热区框、无全屏网格；HUD 同时显示物理与逻辑读数。
