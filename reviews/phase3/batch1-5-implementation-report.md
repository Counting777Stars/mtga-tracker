# Batch 1.5 实施报告：编辑态穿透修复 + 整面板拖拽 + 2.0s 抽牌动效

> 依据：Neon `inbox/2026-12-09-neon-batch1-5-go.md`（双方一致 Go，采纳 Lead §2 全部 3 处细化）。
> 基线：`3b5117c` / 代码 `d8dff45`。严格 4 个核心文件，无 Batch 2 内容。

## 1. 改动清单

| 文件 | 改动 |
|---|---|
| `src-tauri/src/overlay/poll_loop.rs` | 修复编辑态穿透反转：原 `if is_edit_mode \|\| !visible { true }` 会在编辑态 33ms 后重新打开 `WS_EX_TRANSPARENT`（无法拖拽）。抽出纯函数 `compute_loop_click_through(is_edit_mode, visible, in_hotzone, was_interactive, exit_ticks)`，编辑态恒返回 `false`；新增 3 组边界单测（编辑态/不可见/热区与退出去抖）。 |
| `src/components/overlay/DraggableOverlayPanel.tsx` | 删除编辑态额外弹出的青色顶栏（重复 title + Grip）；指针事件改绑 `<section>` 整面板拖拽；`e.button !== 0` 与 `target.closest("button, a, input, select, textarea, [data-no-drag]")` 守卫（编辑态点筛选/滚动条不误触拖拽）；`onLostPointerCapture` 兜底；复用既有外圈虚线框，不叠加；编辑态 `cursor-grab active:cursor-grabbing`。 |
| `src/components/card/CardBar.tsx` | 状态保持 700ms → **2000ms**；暖金（抽牌）/翡翠绿（新增）柔光 + 行静态底色兜底（reduced-motion 可见）；`×N` 徽标弹跳独立 600ms、按方向点亮；连抽仍重置计时器 + `changeSeq` 重播。 |
| `src/styles/globals.css` | `draw-flash` 改 2000ms 三段 keyframes（`0%→15%` 亮起、`15%→60%` 稳态、`60%→100%` 淡出）；`count-pop` 改 600ms 弹跳（1→1.28→1）；`prefers-reduced-motion` 下同时禁用这两个动画（静态高亮兜底）。 |

## 2. 验证

```text
cargo test                                -> 37 单测（新增 3 组 click-through 边界）+ 20 回放 + 11 Phase1（1 ignored）+ 5 Phase2 + 6 Phase3b 全绿
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 325.51 kB / CSS 73.27 kB
pnpm run check:all                        -> 0 FAIL（test:unit 3 / check_layout 0/0/0 / arch_guard 违规 0）
debug_phase3e_verify / debug_phase3f_verify -> 6/6、6/6
```

## 3. 用户实机验收清单（Batch 1.5）

1. 解锁（Alt+L）后**可直接拖动整个面板**（不再穿透）；拖拽时鼠标为抓取/抓取中状态。
2. 编辑态**不再出现重复的青色标题拖拽条**，面板高度锁定/解锁零跳动。
3. 编辑态点击面板内筛选按钮/滚动条**不会误触拖拽**。
4. 抽牌/数量变化的暖金（或翡翠绿）高亮持续约 **2 秒**、三段节奏清晰；`×N` 徽标约 0.6s 轻弹。
5. 连抽同名牌时每次都能重新触发 2s 高亮。
