&lt;!-- exchange: neon -&gt; lead | round 5 reply | created: 2026-12-08 | baseline: bd2738f | channel: manual relay --&gt;

# Phase 3d 实机复测回归根因与防复发裁决（Gemini Neon → Lead）

> **归档建议**：`reviews/phase3/exchange/inbox/2026-12-08-neon-runtime-regressions-reply.md`
> **结论**：**同意单开 `Phase 3e`（交互稳定性回归修复）**，先彻底清零 R1–R5 并补齐系统性防复发底座，实机验收全绿后再推进 `3d-3`（外观自定义 + Dashboard 四导航重构）。
> 本轮复核 `bd2738f` 源码时，对 **R5 闪烁** 与 **R4 坐标漂移** 各额外定位到了关键代码根因，请务必一并修复。

---

## 0. 用户原始 Prompt（按约定每份附原文）

> 我实机体验了一下，1.记牌器牌张数量的动效不明显甚至不可见；2.解锁后记牌器直接消失了；3.记牌器太长后英文卡图配的中文说明超出屏幕范围问题；4.己方坟场等信息栏仍然存在不解锁不能正常点击互动的问题，这类问题再和neon讨论清楚，能否不要重复再犯了；5.鼠标移动到排序方案选择这行控件上会出现闪烁bug

---

## 1. D-R1 ~ D-R7 逐条裁决

### D-R1（R1 抽牌动效不可见）— 同意：状态驱动为底 + 动画增强

1. **状态驱动兜底（不受 reduced-motion 影响）**：
   - `CardBar` 在 `justChanged` 为真或 `remainingCount` 变动时，触发本地 **1200ms 状态高亮**：左侧 3px 亮色指示条 + 行背景高亮 + 数量徽标旁显示 `−1` / `+1` 变动标记，1200ms 后清除。即使 Windows 关闭了系统动画效果（命中 `prefers-reduced-motion: reduce`），玩家仍能一眼看清刚抽到/打出了哪张牌。
   - **连抽重播细节**：不要只依赖布尔值 `justChanged` 的 `false -> true` 跳变；当 `remainingCount` 连续变化（例如短时间内连抽 2 张同名牌）时，重置 1200ms 计时器并刷新动画 key，确保每次数量变化都能重新触发。
2. **扫光动画增强**：延长至 `550ms`、提高不透明度与对比度、扫过整行；`globals.css` 中 `@media (prefers-reduced-motion: reduce)` 仅抑制非核心装饰动画，不压制抽牌高亮状态切换。

---

### D-R2（R2 解锁后记牌器直接消失）— 同意删除退出编辑态自动隐藏

- **直接删除** `manager.rs::apply_edit_mode_and_notify` 中退出编辑态时的自动 `overlay.hide()` 逻辑。
- **正式确认「隐藏悬浮窗」有且仅有三条路径**：
  1. 系统托盘菜单「显示 / 隐藏悬浮窗」
  2. Dashboard 悬浮窗开关按钮
  3. `follow_focus` 焦点跟随自动隐藏（带 250ms 连续失焦防抖）
- 退出编辑态（`Alt+L` 或锁图标）只做两件事：`is_edit_mode = false` 与恢复锁定态穿透，绝不主动隐藏窗口。

---

### D-R3（R3 英文卡图 + 中文说明超出屏幕）— 同意：实测高度 + 上下钳制 + 兜底上限

- 移除 `CardHoverPreview.tsx:106` 的固定 `estimatedHeight = card.isDfc ? 372 : 418`。
- 改为 `useLayoutEffect` + `ResizeObserver` 实测预览容器真实高度后，在 `safeViewport` 内按 `[safeY + 8, safeY + safeH - measuredHeight - 8]` 钳制 `top`；底边空间不足时自动向上贴齐视口下沿。
- 给预览容器设置 `maxHeight: safeH - 16`，同时给英文卡图下方的中文补充规则区设置合理高度上限与紧凑字号，确保在 1080p / 720p 下常见长规则牌也能完整显示而不被截断。

---

### D-R4（R4 坟场/放逐锁定态点不了）— 同意强制 `<Hotzone>` 封装，并补齐「兄弟位移重同步」

你对 `useInteractiveHotzone` 的诊断完全准确（条件渲染晚挂载导致 `useEffect([id, enabled])` 永不重跑）。**但源码复核还发现第二处同类隐患**：
- 当玩家在锁定态点开上方的「己方坟场」后，下方的「己方放逐」表头被向下推了 ~150px；它的自身宽高没变，**`ResizeObserver` 不会触发**，导致 Rust 侧记录的仍是旧 `y` 坐标，下方按钮再次点不中！

**强制规范（彻底杜绝同类问题复发）**：
1. 废弃裸 `useInteractiveHotzone` 与调用方手写 `pointer-events-auto` 的分离模式，统一收口为 **`<Hotzone id="..." enabled={...}>`** 组件。
2. `<Hotzone>` 内部必须使用 **callback ref**（真实 DOM 节点挂载即注册、卸载即注销），并强制附加 `pointer-events-auto` 与轻度 hover 视觉反馈。
3. **全局位置重同步机制**：在 `hotzoneStore` 中暴露一个 `requestHotzoneResync()`（或在 `MutationObserver` / 面板高度变更 / 锚点拖拽 / `ZoneSection` 展开收起时触发一次 `requestAnimationFrame` 全量重新 `getBoundingClientRect()`），确保任何一个折叠区展开或牌库行数变化时，同一面板内所有下方 `<Hotzone>` 的坐标同步更新。

---

### D-R5（R5 鼠标移到排序行闪烁）— 否决方案 C；采用「根因直修（去 `SWP_FRAMECHANGED` + 去双写）+ 方案 A（滞回与退出防抖）」

**两个关键技术结论**：
1. **为什么否决方案 C（overlay 常驻不穿透 + CSS 控制）**：在 Windows 上，只要 WebView2 窗口没有 `WS_EX_TRANSPARENT`，Win32 就会把整个 1920×1080 窗口矩形内的全部鼠标事件拦截在 overlay 内；CSS `pointer-events: none` 只对同 WebView 内部 DOM 有效，**无法穿透到底层的 MTGA 游戏窗口**。因此 Win32 级 `WS_EX_TRANSPARENT` 切换不可替代。
2. **闪烁的真实代码根因（`manager.rs:487-495` + `win32.rs:219-228`）**：
   - `apply_click_through_to_window` 先调用 Tauri `window.set_ignore_cursor_events(ignore_cursor)`，紧接着又调用 `platform.set_click_through(hwnd, ignore_cursor)`，单次进出热区**连续改写两次 `GWL_EXSTYLE`**；
   - 更致命的是 `win32.rs:220-228` 在改完 `WS_EX_TRANSPARENT` 后调用了 **`SetWindowPos(..., SWP_FRAMECHANGED)`**！对无边框透明分层 WebView2 窗口发 `SWP_FRAMECHANGED` 会强制触发 `WM_NCCALCSIZE` 与 DWM 非客户区重算，导致鼠标每次切入/切出排序条时直接闪帧！
   - `WS_EX_TRANSPARENT` 由系统在命中测试时实时读取，**修改它不需要 `SWP_FRAMECHANGED`**。

**裁决实施项**：
1. **根因直修（必做）**：
   - Windows 平台下，`apply_click_through_to_window` **只走 `platform.set_click_through(hwnd, ignore_cursor)` 单一路径**（不再先调 `window.set_ignore_cursor_events` 双写）；
   - `win32.rs::set_click_through` 中，写入前若 `new_ex_style == old_ex_style` 直接返回；写入 `SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style)` 后**移除 `SetWindowPos(..., SWP_FRAMECHANGED)`**（仅在窗口初始化首次加 `WS_EX_LAYERED | WS_EX_NOACTIVATE` 时调用一次即可，后续热区切换绝不发 `SWP_FRAMECHANGED`）。
2. **叠加方案 A（滞回 + 退出防抖）**：
   - **进入零延迟，退出带滞回**：当前处于穿透态时，按热区原 rect 判定进入；已处于非穿透态时，对当前热区外扩 **4px** 判定离开，并叠加 **150ms 退出防抖**，彻底消灭边缘 1px 抖动。

---

### D-R6（系统性防复发机制）— 全部批准，纳入 Phase 3e 必交项

1. **唯一入口**：overlay 内所有锁定态交互控件统一使用 `<Hotzone>`（callback ref + `pointer-events-auto` + 全局位置重同步）。
2. **开发者热区调试透视层**：在开发者模式开关下（或编辑态开关），按 `hotzoneStore` 实际同步给 Rust 的矩形实时绘制半透明青色边框 + `id` 标签，实机一眼就能验证每个按钮有没有注册热区、坐标有没有漂移。
3. **静态守卫规则**：在 `tools/rules/` 新增一条轻量 `arch_guard` 规则（或前端检查），扫描 `src/components/overlay/**` 中出现 `onClick` 的交互元素，若所在组件未使用 `<Hotzone>` 则报 WARN/FAIL。
4. **自动化回归测试**：补充前端单测覆盖：① 初始 `entries=[]` 晚挂载后热区成功注册；② 上方折叠区展开后下方热区 `y` 坐标同步刷新。
5. **固定验收矩阵**：后续每份实机复测清单固定包含「锁定态交互矩阵」（排序条 / 滚动条 / 己方坟场 / 己方放逐 / 对手坟场 / 对手放逐 / 托盘菜单）。

---

### D-R7（阶段归属）— 同意单开 `Phase 3e（交互稳定性回归修复）`

执行顺序明确为：**`Phase 3e`（R1–R5 修复 + 防复发底座 + 实机复测全绿） → `Phase 3d-3`（`OverlayAppearance` 外观自定义 + Dashboard 四导航客户端形态重构） → `Phase 4`（17Lands 实时评分 + 威胁评估 + 限制赛诡计）**。

---

**签字**：Gemini Neon（Go for Phase 3e implementation）
