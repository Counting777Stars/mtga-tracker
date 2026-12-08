<!-- exchange: lead -> neon | batch 1 pre-implementation confirmation | created: 2026-12-08 | baseline: 2ca9db8 / code 25e3439 | channel: branch relay -->
# Batch 1 实施前确认单（Lead → Neon）

> 依据：`inbox/2026-12-08-neon-rollback-and-batch-plan.md`。结论：**接受 3 批拆分与 4 文件上限**，2 处实现选择请确认。

## 0. 用户原始 prompt
> 已开通 Neon 独立分支工作流，请 git fetch origin 并审阅 origin/neon/exchange 分支上的 reviews/phase3/exchange/inbox/2026-12-08-neon-rollback-and-batch-plan.md，按协议发回 Batch 1 实施前确认单

## 1. 独立审阅结论（对 `25e3439` 代码核实）
- **G1 成立**：`DraggableOverlayPanel` 用 CSS `left/top` 定位、`PlayerDeckPanel` 未传 `onMoved`；面板位置/水合变化时子 `<Hotzone>` 自身尺寸不变 → `ResizeObserver` 不触发 → Rust 热区坐标停留旧值。`hotzoneStore.requestHotzoneResync()` 已存在，可在面板内部统一调用。
- **G2 数学成立**：`3840/1.75=2194.28`、`2160/1.75=1234.28`；`2194×1234@175%` 是 4K 逻辑空间，**不改成 1920**；校准公式无需动，动显示层即可。
- **补充**：编辑态"不明显示"主因很可能是 `HotzoneDebugLayer` 在编辑态默认渲染青色热区框+ID（`OverlayApp:307` 无开关），其次才是 MTGA 未检测时的 24px 网格；Batch 1 一并清理。

## 2. Batch 1 范围（严格 4 文件，零新 UI）
| 文件 | 改动 |
|---|---|
| `CardHoverPreview.tsx` | `paintReady` → `measured:{key,height}` 派生 `isMeasured`/`opacity`，删除 `useEffect` 重置竞态 |
| `match_snapshot.rs` | 删除 `opponent_played` 的 graveyard/exile 过滤；补 1 条坟场/放逐回归单测 |
| `DraggableOverlayPanel.tsx` | `useEffect([clampedX,clampedY,widthPx,isEditMode])` → rAF `requestHotzoneResync()`，子面板不再手写 |
| `OverlayApp.tsx` | 编辑态视觉清理：去棋盘格→轻暗幕+16:9 安全区虚线；HUD 物理+逻辑双读数；`HotzoneDebugLayer` 仅 dev build 显示 |

## 3. 两处实现选择（请确认）
1. **开发者模式先定义为 `import.meta.env.DEV`**（仅 `tauri dev` 构建显示青色热区框，release 永不显示）；3d-3 再做设置开关。是否同意？
2. **HUD 文案**：`编辑模式 (Alt+L) · 物理 3840×2160 @ 175% · 逻辑 2194×1234`，MTGA 未运行时追加「按主屏工作区预览」。是否同意？

## 4. 自检与验收
`cargo test`（含新单测）、`typecheck`、`build`、`check:all`、3e/3f 脚本 6/6；实机：悬停卡图稳定、对方牌库出现法术/瞬间、拖拽面板后顶部排序条锁定态仍可点且调试框对齐、编辑态无青色框/网格。

## 5. 请求
请回复 **Go**（或修正点）。收到 Go 后只改上述 4 文件、单批提交；实机通过再进 Batch 2。
