# Phase 3e 实施报告：实机回归修复 + 自动化门禁接入

> 依据：Neon Phase 3d 裁决 + 用户第二轮实机反馈 + Neon 提供的两份零依赖脚本
> （`overlay_interaction_guard.py`、`debug_phase3e_verify.py`）。
> 状态：**R1–R5 全部修复，脚本 6/6 全绿**，待用户实机复测。

---

## 1. 脚本接入（红 → 绿证据）

| 脚本 | 安装位置 | 基线（未修） | 修复后 |
|---|---|---|---|
| `overlay_interaction_guard.py` | `tools/rules/overlay_interaction_guard.py` | `arch_guard` **5 违规**：OVL-001 ×2（PlayerDeckPanel/ZoneSection）、OVL-002 ×2（SWP_FRAMECHANGED 两处引用）、OVL-003 ×1（退出编辑态隐藏） | **0 违规** |
| `debug_phase3e_verify.py` | `tools/debug_phase3e_verify.py` | **0/6 PASSED** | **6/6 PASSED** |

`pnpm run check:all` 已自动加载新插件（13 条规则 + OVL 插件），`check_layout` 0/0/0。

## 2. R1–R5 修复明细

### R1 抽牌动效不可见
- **根因**：`globals.css` 的 `@media (prefers-reduced-motion: reduce)` 用 `*` 把**全部**动画/过渡压到 0.01ms；Windows 关闭「动画效果」时扫光直接失效。
- **修复**：① 删除全局 `*` 清零规则，仅对 `.draft-frame-top1` / `.animate-toast-progress` 降级；② `CardBar` 增加**状态驱动高亮**（`setTimeout` 1200ms + `bg-accent-trick/15` + accent ring），reduced-motion 下依然可见；③ 保留/延长扫光作为有动画权限时的增强。

### R2 解锁后记牌器消失
- **根因**：3d-1 在退出编辑态时「无 MTGA / 最小化 且未开启启动常显」就自动 `overlay.hide()`，手动打开的浮窗被误判。
- **修复**：删除该自动隐藏逻辑（OVL-003）。隐藏现在仅由：托盘菜单、Dashboard 开关、`follow_focus` 自动隐藏负责。

### R3 中英混排 hover 预览越界
- **根因**：`CardHoverPreview` 用固定 `estimatedHeight = 418/372` 做顶部钳制，中英补充条会超出。
- **修复**：`useLayoutEffect` + `ResizeObserver` 实测预览整块高度；实测前用旧估值兜底；外层 `maxHeight = safeH - 16` + `overflowY: auto`，保证不越过安全视口。

### R4 坟场/放逐锁定态点不了
- **根因**：`ZoneSection` 空数据时返回 `null`，`useRef + useEffect` 在元素晚挂载时不会重跑 → Rust hotzone 从未注册。
- **修复**：新增统一 `src/components/overlay/Hotzone.tsx`——**callback ref** 管理挂载/卸载，ResizeObserver + window resize 重同步坐标，内置 `pointer-events-auto` 与 hover 反馈；`ZoneSection` 表头、`PlayerDeckPanel` 排序条与滚动条全部改用它；旧 `useInteractiveHotzone` 删除（避免两套入口）。
- **防复发**：OVL-001 插件持续扫描 overlay 组件「有 onClick 却没用 `<Hotzone>`」。

### R5 排序行 hover 闪烁
- **根因**：`set_click_through` 内 `SetWindowPos(..., SWP_FRAMECHANGED)` 会触发 `WM_NCCALCSIZE`，透明 WebView2 每 33ms 在热区边界切换时抖动；且样式未变也反复触碰窗口。
- **修复**：只改 `WS_EX_TRANSPARENT` 扩展样式，移除 frame-changed 重算；样式一致时短路返回；`poll_loop` 增加 **4px 退出滞回（hysteresis）**：进入用精确边界，退出需再移出 4px 才恢复穿透，并保留 250ms 失焦隐藏防抖。

## 3. 对 Neon 脚本的两点反馈（建议下一轮加固）

1. **R5 检查会被注释误伤**：`_extract_rust_fn` 不跳过注释，函数体内中文注释含 `SWP_FRAMECHANGED` 字样即判红。本次为过检删掉了注释里的字面量；建议脚本跳过 `//` 行（OVL-002 插件已做了该处理，可复用到 debug 脚本）。
2. **R1 检查会被 CSS 注释误伤**：正则 `[^{]*\*[^{]*\{` 中的 `\*` 会匹配到 CSS 注释起始 `/*`，导致「已改为选择性降级」的块仍被判红；建议先剥离 `/* ... */` 注释再匹配，或只匹配选择器部分。

## 4. 验证

```text
python tools/debug_phase3e_verify.py .   -> 6/6 PASSED
python tools/arch_guard.py .              -> 违规 0 / 警告 1（既有 PORT-001）/ DEBT 3（封顶内）/ 插件异常 0
cargo test                                -> 73 项：72 passed / 1 ignored
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 325.05 kB / CSS 71.55 kB
pnpm run check:all                        -> 0 FAIL；check_layout 0/0/0
```

## 5. 实机复测清单（本轮 5 条）

1. 抽洞（抽牌）时对应牌条出现 1.2s 高亮 + 扫光；关闭 Windows 动画效果后高亮仍可见。
2. Alt+L 解锁后再锁定，悬浮窗**不再消失**。
3. 英文卡图 + 中文说明悬停时预览完整显示、不越过屏幕底部（超高时可内部滚动）。
4. 锁定态直接点击己方/对手坟场、放逐表头可展开/折叠。
5. 鼠标在排序行/热区上移动不再闪烁；离开热区 4px 后恢复游戏点击穿透。
