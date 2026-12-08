# Phase 3e 实施报告：实机回归修复 + 自动化门禁接入

> 依据：Neon `Phase 3e` 裁决（`reviews/phase3/exchange/inbox/2026-12-08-neon-runtime-regressions-reply.md`）
> + 两份零依赖脚本（`overlay_interaction_guard.py`、`debug_phase3e_verify.py`）。
> 状态：**R1–R5 + D-R6 防复发底座全部完成，脚本 6/6 全绿**，待用户实机复测。

---

## 1. 脚本接入（红 → 绿证据）

| 脚本 | 安装位置 | 基线（未修） | 修复后 |
|---|---|---|---|
| `overlay_interaction_guard.py` | `tools/rules/overlay_interaction_guard.py` | `arch_guard` **5 违规**：OVL-001 ×2、OVL-002 ×2、OVL-003 ×1 | **0 违规** |
| `debug_phase3e_verify.py` | `tools/debug_phase3e_verify.py` | **0/6 PASSED** | **6/6 PASSED** |

`pnpm run check:all` 已自动加载新插件，并新增 `pnpm run test:unit`（vitest）门禁：
`typecheck → test:unit → check_layout → arch_guard`。

## 2. R1–R5 修复明细

### R1 抽牌动效不可见（D-R1）
- **根因**：`globals.css` 的 `@media (prefers-reduced-motion: reduce)` 用 `*` 把全部动画/过渡压到 0.01ms；Windows 关闭「动画效果」时扫光直接失效。
- **修复**：
  1. 删除全局 `*` 清零规则，只对 `.draft-frame-top1` / `.animate-toast-progress` 降级；
  2. `CardBar` 增加**状态驱动高亮**：左侧 3px 亮色条 + 行背景 + accent ring，保持 1200ms；
  3. 数量徽标旁显示 `−N` / `+N` 变动标记（由 `remainingCount` 变化计算）；
  4. **连抽重播**：`remainingCount` 连续变化时重置计时器并递增 `changeSeq`，扫光动画 key 随之刷新；
  5. 扫光延长到 **550ms、扫过整行**、提高不透明度；reduced-motion 下状态高亮仍可见。

### R2 解锁后记牌器消失（D-R2）
- 删除 3d-1 的「退出编辑态无 MTGA 即自动隐藏」逻辑（OVL-003）。
- 「隐藏悬浮窗」现在有且仅有：托盘菜单、Dashboard 开关、`follow_focus` 自动隐藏（250ms 防抖）三条路径。

### R3 中英混排 hover 预览越界（D-R3）
- 移除固定 `estimatedHeight` 估值；`useLayoutEffect` + `ResizeObserver` 实测预览整块高度，实测前用旧估值兜底；
- 按 `[safeY + 8, safeY + safeH - measuredHeight - 8]` 钳制 `top`，容器 `maxHeight = safeH - 16`；
- 中文补充规则区改为 `max-h-[38vh] overflow-y-auto` + 紧凑字号（10px），长规则牌不被截断。

### R4 坟场/放逐锁定态点不了（D-R4）
- **根因**：条件渲染晚挂载 → `useRef + useEffect([id, enabled])` 永不重跑 → 热区未注册。
- **修复**：
  1. 新增 `src/components/overlay/Hotzone.tsx`：**callback ref** 生命周期 + `pointer-events-auto` + hover 反馈；
  2. 抽出纯逻辑 `src/lib/hotzoneLifecycle.ts`（可单测）；
  3. `ZoneSection` / `PlayerDeckPanel`（排序条、滚动条）全部接入 `<Hotzone>`，删除旧 `useInteractiveHotzone`；
- **额外补齐 Neon 指出的兄弟位移隐患**：`hotzoneStore` 新增 `requestHotzoneResync()` / `subscribeHotzoneResync()`；折叠区展开/收起、牌库行数变化、窗口 resize 都会在下一帧重新测量同面板所有热区（ResizeObserver 捕获不到"自身尺寸不变但位置被推移"）。
- 正则常量：热区坐标在同面板内位移后仍正确。

### R5 排序行 hover 闪烁（D-R5）
- **根因 ①**：`apply_click_through_to_window` 先 Tauri `set_ignore_cursor_events`、再 Win32 `set_click_through`，一次进出**双写** `GWL_EXSTYLE`；
- **根因 ②**：`set_click_through` 改完 `WS_EX_TRANSPARENT` 后调用 `SetWindowPos(..., SWP_FRAMECHANGED)` → 触发 `WM_NCCALCSIZE`/DWM 重算，切热区必闪帧。
- **修复**：
  1. Windows 只走 `platform.set_click_through` 单一路径（非 Windows 保留 Tauri 调用）；
  2. 移除 `SWP_FRAMECHANGED` 与多余 `SetWindowPos`；样式未变时短路返回；
  3. 进入热区零延迟、退出带 **4px 滞回 + 150ms（5×33ms）退出防抖**。

## 3. D-R6 防复发底座

1. **唯一入口规范**：overlay 内可点控件统一 `<Hotzone>`；`OVL-001` 插件持续拦截裸 `onClick`。
2. **开发者热区透视层**：新增 `HotzoneDebugLayer.tsx`，编辑态实时绘制所有已注册热区（青色描边 + id），一眼验证"有没有注册、坐标漂不漂"。
3. **前端单测**：新增 vitest（`pnpm run test:unit`，3 个用例）：晚挂载注册、兄弟位移后 `resync` 刷新 y、detach/重新挂载；已并入 `check:all`。
4. **固定验收矩阵**：见 §5，后续每轮实机复测固定走一遍。

## 4. 验证

```text
python tools/debug_phase3e_verify.py .   -> 6/6 PASSED
python tools/arch_guard.py .              -> 违规 0 / 警告 1（既有 PORT-001）/ DEBT 3（封顶内）/ 插件异常 0
pnpm run test:unit                        -> 3 passed
cargo test                                -> 73 项：72 passed / 1 ignored
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 326.98 kB / CSS 71.75 kB
pnpm run check:all                        -> 0 FAIL（typecheck + test:unit + check_layout 0/0/0 + arch_guard）
```

## 5. 锁定态交互验收矩阵（每轮实机复测固定项）

| 项 | 锁定态可直接操作 | 备注 |
|---|---|---|
| 牌库排序条（费用/类型/颜色/名称/地置底） | ☐ | hover 不闪烁 |
| 牌库右侧 16px 滚动条 | ☐ | 仅内容溢出时出现 |
| 己方坟场表头 | ☐ | 展开后下方放逐可继续点 |
| 己方放逐表头 | ☐ | 位置被推移后仍可点 |
| 对手坟场表头 | ☐ | 同上 |
| 对手放逐表头 | ☐ | 同上 |
| 系统托盘菜单 | ☐ | 显示/隐藏、退出 |
| 面板拖拽（编辑态） | ☐ | Alt+L 进入/退出均不隐藏 |
| 编辑态热区透视层 | ☐ | 青色框 + id 与按钮重合 |

## 6. 对 Neon 脚本的两点反馈（Neon 已在 v2 采纳）

> **2026-12-08 更新**：Neon 已交付 v2 脚本（`tools/debug_phase3e_verify.py`，SHA-256 `861170B3…73E3`），
> 在 R1 前剥离 CSS 块注释、R2/R5 前过滤 Rust 行注释；Lead 已独立验证两个剥离函数并重跑 **6/6**。
> 残余非阻断项：R5 滞回仍是关键字启发式、R1 CardBar 检查未剥离 TS 注释、OVL-001 为文件级启发式，
> 由 `test:unit` + 实机 9 项矩阵兜底。

### 原始反馈（已解决）



1. **R5 检查会被注释误伤**：`_extract_rust_fn` 不跳过注释，函数体内中文注释含 `SWP_FRAMECHANGED` 字样即判红；建议跳过 `//` 行（OVL-002 插件已做该处理）。
2. **R1 检查会被 CSS 注释误伤**：正则 `[^{]*\*[^{]*\{` 中的 `\*` 会匹配 CSS 注释起始 `/*`，导致选择性降级块仍被判红；建议先剥离 `/* ... */` 再匹配。

## 7. Neon 审查结果（2026-12-08，baseline `480a92a`）

- **结论：Go（0 × P1 / 0 × P2 / 0 × P3）**，准予进入实机 9 项矩阵复测；复测全绿后推进 3d-3。
- 审查单：`reviews/phase3/exchange/inbox/2026-12-08-neon-phase3e-code-review.md`（SHA-256 `904CF75D…ADFBE`）。
- 脚本 v2 已安装并独立验证：注释剥离函数用注释内出现 `SWP_FRAMECHANGED` / `animation-duration` 的反例测试通过，当前树 **6/6 PASSED**。
- 残余非阻断项（记录备查）：R5 滞回判定仍是关键字启发式（注释/无关常量也可满足）；R1 的 CardBar 检查未剥离 TS 注释；OVL-001 插件为文件级启发式（出现过 `<Hotzone` 即放行）。由 `test:unit` + 实机 9 项矩阵兜底。
- 审查 baseline 不含之后的 `37760ee`（对手面板热区重同步 + 协作协议文档）；下一轮审查以最新 HEAD 为准。
