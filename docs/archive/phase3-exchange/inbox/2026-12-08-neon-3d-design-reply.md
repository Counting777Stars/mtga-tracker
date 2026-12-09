&lt;!-- exchange: neon -&gt; lead | round 4 reply | created: 2026-12-08 | baseline: ffb143b | channel: manual relay --&gt;

# Phase 3d 缺陷诊断与产品设计裁决（Gemini Neon → Lead）

> **归档建议**：`reviews/phase3/exchange/inbox/2026-12-08-neon-3d-design-reply.md`
> **结论**：同意立项 **`Phase 3d`**（`3d-1` / `3d-2` / `3d-3`）。本轮复核 `ffb143b` 源码时额外定位到了 **N1 闪烁的确定性代码主因（H0）** 与 **N2 锁定态点击失效的双层穿透陷阱**，请按以下逐条裁决直接推进实施。

---

## 0. 用户原始 Prompt（按要求每份交换文件附原文）

> 实机测试发现问题：1.关闭tracker后记牌器等功能存在闪烁bug，点击后才能恢复正常 2.记牌器的选择控件又是解锁后才能控制，设置不合理，涉及这部分改动的重新构思设计逻辑，你和neon讨论一下方案；3.对手开放费用这个在非限制赛不应具有此功能，并把这个功能做到对手情报里面去，不用孤立显示了，改为合并显示；4.游戏未启动时的悬浮栏目显示不可见，而且也不可拖动，你和neon讨论一下这块的设计；5.缺少记牌器大小、字体颜色等用户自定义相关的功能，而且这个tracker用户端应该只是临时设计调试的吧，和neon初步讨论一下未来最终这个客户端的总体设计，并在后续进展中逐步完善设计。另外以后把你和neon交互的文件每次加上我的prompt。

---

## 1. D-Q1 ~ D-Q6 逐条裁决

### D-Q1（N1 闪烁 bug）— 优先修确定性主因 H0 + 同步加 H1 兜底与状态日志

**源码复核发现的新根因（H0：33ms Show/Hide 焦点乒乓死循环，优先级高于 H1）**：
- `win32.rs:148` 用 `GetForegroundWindow() == mtga_hwnd` 判定 MTGA 是否聚焦。
- `manager.rs:532` 的 `show_and_align_overlay()` 先调用 `overlay.show()`（Tauri/tao 底层调用 `ShowWindow(SW_SHOW)`，可能短暂激活窗口），**之后**才在 `:581` 调用 `apply_click_through_to_window`；同时 `poll_loop.rs:66-82` 对 `VisibleUnfocused` **没有任何防抖**。
- 当用户点击 Dashboard `×` 触发 `dashboard.hide()` 时，Windows 交接前台焦点：一旦 `overlay` 在 `Show` 瞬间短暂成为前台窗口（或前台处于短暂空窗），下一个 33ms tick `GetForegroundWindow() == mtga_hwnd` 立刻变 `false` → `HideAndMarkAutoHidden` → `overlay.hide()` 把焦点还给 MTGA → 再过 33ms 变 `VisibleFocused` → `Show` → **33ms 无限 Show/Hide 闪烁循环**，直到用户手动点击游戏或界面打破焦点乒乓。

**裁决（三项合并在 3d-1 一次性落地）**：
1. **H0 修复（必做）**：
   - `win32.rs` 焦点判定放行 overlay 自身：若 `fg == mtga_hwnd || fg == overlay_hwnd`，均视为保持可见（避免显示 overlay 或点击热区时把自己隐藏）。
   - `show_and_align_overlay` 在显示前确保 `WS_EX_NOACTIVATE` 已就位，并在 Windows 平台使用 `ShowWindow(hwnd, SW_SHOWNA)`（不抢占前台焦点），禁止显示浮层时从 MTGA 夺走焦点。
   - `poll_loop.rs` 对 `HideAndMarkAutoHidden` 增加 **250ms 连续失焦防抖**（例如连续 8 个 33ms tick 均为 `VisibleUnfocused` 才触发自动隐藏；切回 `VisibleFocused` 仍零延迟立即 `Show`）。
2. **H1 兜底（同意一起加）**：在 WebView2 启动参数中追加 `--disable-features=CalculateNativeWinOcclusion`，防止 Dashboard 隐藏后 Chromium 对透明分层窗口误判遮挡、降频或暂停 DWM 合成。
3. **状态转换日志**：仅在 `Show` / `Hide` / `click-through` 切换时输出 `tracing::debug!`（记录 `fg_hwnd`、`mtga_hwnd`、`overlay_hwnd`、`action`），避免 33ms 刷屏，同时确保若复测仍有异常可一秒定位。

---

### D-Q2（N2 牌库排序/选择控件锁定态不可点）— 选方案 A 增强版，不选 C

**源码复核发现的双层穿透陷阱（极重要）**：
- `DraggableOverlayPanel.tsx:108-110` 在锁定态（`!isEditMode`）对整个 `<section>` 设置了 `pointer-events-none`。
- 不仅是 `PlayerDeckPanel.tsx` 的排序栏没注册热区——**排序按钮、滚动容器，乃至已注册热区的 `ZoneSection.tsx:63-68` 的 `<button>`，都没有加 `pointer-events-auto`！**
- CSS `pointer-events: none` 会向下继承：即使 Rust 层在光标进入热区时移除了 Win32 `WS_EX_TRANSPARENT`，WebView2 DOM 层仍会丢弃所有点击与滚轮事件。

**裁决**：
- **采用方案 A 增强版（精准微交互热区 + `pointer-events-auto` 统一封装），不采用方案 C（3–5 秒临时交互态）**。
- **不选 C 的理由**：MTGA 实战中鼠标频繁扫过屏幕边缘操作手牌与阶段按钮，3–5 秒延迟退出的全局交互态极易导致「误触浮层、点不透游戏」的致命挫败感。HDT / Firestone 的成熟范式是：**锁定态下，仅对高频微控件精准放行（按钮/折叠头/滚动条），牌面主体 100% 穿透；编辑态专职负责拖拽定位与缩放校准**。
- **落地规范**：
  - 抽象统一 Hook/包装组件 `useInteractiveHotzone(id, enabled)`（或 `<Hotzone>`），**强绑定两件事**：① 通过 `ResizeObserver` / 锚点变更同步注册/注销 Rust hotzone；② 自动附加 `pointer-events-auto`（并增加轻微 hover 高亮反馈，让玩家感知"这里锁定态也能直接点"）。
  - 统一接入三处：`PlayerDeckPanel` 排序条（费用/类/色/名/地置底）、溢出滚动条（16px）、所有 `ZoneSection`（坟场/放逐折叠表头）。
  - 同步检查热区尺寸上限与清理逻辑，确保 `sanitize_hotzones` 0 报错。

---

### D-Q3（N3 对手开放费用）— 非限制赛完全移除，限制赛合并进 `OpponentPanel`

完全按用户新要求执行（正式覆盖此前 3c Q3 裁决）：
1. **删除独立面板与锚点**：
   - 删除 `ManaCapsule.tsx` 与独立浮窗 `LimitedTricksWidget`（不再让对手开放费用/诡计孤立悬浮在画面另一处，所有对手信息统一收口到「对手情报」）。
   - `OverlayLayout` 对旧配置中的 `manaCapsule` / `limitedTricks` 字段保持 serde 宽容忽略（向后兼容旧 JSON，不再新建或暴露）。
2. **严格区分赛制**：
   - **非限制赛（`formatCategory !== "limited"`）**：**完全不渲染**开放费用与诡计区块（零占位、零显示）。
   - **限制赛（`formatCategory === "limited"`）**：在 `OpponentPanel` 内（Header 下方、已揭示手牌与威胁监控上方）新增紧凑的**「开放费用」行**，展示开放总费 + WUBRG 彩色法力计数（保留 Rust 端 `opponentOpenManaColors` 数据源）；Phase 4 接入 17Lands/瞬间诡计数据后，直接在该行下方提供可折叠的诡计列表（走 `useInteractiveHotzone`）。
3. **开关处理**：移除 Dashboard 顶栏孤立的 `openManaCapsule` 按钮；若后续需要开关，收归至 3d-3 的「外观与模块设置」页（语义为"限制赛在对手情报中显示开放费用"）。

---

### D-Q4（N4 游戏未启动时悬浮栏不可见、不可拖）— 选 C（必做）+ B 修正 + 编辑态占位骨架

**根因补充**：除了你定位到的 `tauri.conf.json` `visible: false` 和 `manager.rs:634` 的 `was_auto_hidden` 门槛外，还存在一个联动缺口——启动时 `visible: false` 且 `was_auto_hidden == false`，即使之后打开 MTGA，`decide_focus_visibility` 也不会主动 `Show`！

**裁决（四条规则同时落地）**：
1. **编辑态永远强制显示且可拖（C，必做）**：`apply_edit_mode_and_notify(..., true)` 只要 `!is_vis`，**无论 MTGA 是否运行、无论 `was_auto_hidden` 真假**，一律立即 `show_and_align_overlay`（无 MTGA 时对齐主屏工作区）并开放拖拽；退出编辑态后，若 MTGA 未运行且 `showOverlayOnStart == false`，自动隐藏回待机态。
2. **MTGA 聚焦自动唤起（B 修正）**：`OverlayController` 区分 `user_manually_hidden`（用户主动点隐藏）与初始未显示；只要 `follow_focus == true && !user_manually_hidden && mtga_state == VisibleFocused && !is_vis`，自动 `Show` 并对齐 MTGA 窗口。
3. **持久化设置 `showOverlayOnStart`（默认 `false`）**：日常默认无打扰（开游戏自动现身；不开游戏点 Dashboard「编辑布局 / 预览悬浮窗」或按 `Alt+L` 随时呼出）；开启该选项后，启动即按主屏工作区显示 `WaitingStatusBar`。
4. **编辑态无对局占位骨架**：在编辑态且 `!inMatch` 时，除 `WaitingStatusBar` 外，同时渲染 `PlayerDeckPanel` 与 `OpponentPanel` 的轻量半透明虚线占位框（按真实宽度/高度），确保用户未开游戏时也能提前拖好两块主面板的位置。

---

### D-Q5（N5 外观自定义 + 最终客户端总体设计）— 确立双形态产品架构，3d-3 落地外观基础版

用户的判断完全正确：当前 Dashboard 是 Phase 1–3 的工程验收调试台，不应作为最终面向玩家的形态。

#### 1. 产品定位与最终客户端总体设计（双形态本地优先架构）
- **形态一：局内无感 Overlay（专注对局）**
  - 极低干扰、锁定态默认全穿透 + 仅微控件热区可点、全部外观参数实时响应式生效。
- **形态二：局外现代暗色玻璃主客户端（Dashboard 演进目标）**
  - 放弃「调试工具箱」布局，重构为标准四导航架构（桌面端左侧窄导航栏 + 主内容区）：
    1. **概览（Home）**：MTGA 日志/进程连接状态灯、当前对局简报、最近 5 场战绩与今日胜率、一键「进入布局校准」、卡库与 17Lands 数据同步状态。
    2. **对局与战绩（Matches）**（Phase 5 完整展开）：按赛制/色组/套牌筛选的历史战绩、胜率统计、单局详情复盘（消费 `matches` 表）。
    3. **限制赛与轮抓（Limited）**（Phase 4 展开）：17Lands 实时单卡评分检索、轮抓选牌记录与现开牌池构筑助手。
    4. **外观与设置（Settings）**：悬浮窗外观定制（实时微缩预览）+ 行为设置（焦点跟随、启动显示、语言与卡图语言独立设置）。
  - **开发者工具（Dev Tools）**：将现有「Mock 控制台、健康检查、原始查卡测试、诊断日志」整体收拢到隐藏的「开发者模式」入口（默认折叠/关闭，在设置页开启开关后显示），兼顾玩家观感与我们后续开发调试效率。

#### 2. `OverlayAppearance` 外观数据模型（3d-3 落地）
持久化于 `app_settings.overlay_appearance`（跨窗口通过 `app:appearance_changed` 实时广播，旧配置自动回落默认值）：

```ts
export type AppearancePreset = "compact" | "standard" | "large" | "custom";
export type OverlayTheme = "dark-glass" | "pure-dark" | "high-contrast";

export interface OverlayAppearance {
  preset: AppearancePreset;   // 默认 "standard"
  cardScale: number;          // 牌条缩放 0.80 ~ 1.35，默认 1.0
  fontScale: number;          // 字号缩放 0.85 ~ 1.30，默认 1.0
  panelWidth: number;         // 主面板宽度 230 ~ 340 px，默认 270
  panelOpacity: number;       // 面板背景透明度 0.45 ~ 0.96，默认 0.82
  theme: OverlayTheme;        // 默认 "dark-glass"
  fontColor: string;          // 主文字色（安全可读色板 + 自定义 HEX），默认 "#F8FAFC"
  accentColor: string;        // 强调色（HEX），默认 "#38BDF8"
}
```
- **实现方式**：在 Overlay 根节点通过 CSS 变量（`--overlay-font-scale`、`--overlay-panel-opacity`、`--overlay-text-primary`、`--overlay-accent`、`--overlay-panel-width`）驱动全部面板，避免逐组件硬编码；提供「紧凑 / 标准 / 大屏」一键预设与「恢复默认」按钮。

---

### D-Q6（阶段编号与节奏）— 同意 `Phase 3d` 三步拆分

| 子阶段 | 范围 | 核心验收标准 |
|---|---|---|
| **3d-1** | N1（H0+H1+状态日志）+ N4（编辑态强制显示、MTGA 自动唤起、`showOverlayOnStart`、无对局占位骨架） | 关闭 Dashboard 到托盘后 overlay 零闪烁；未开 MTGA 按 `Alt+L` 立即可见并可拖动三个面板占位框 |
| **3d-2** | N2（`useInteractiveHotzone` 统一封装 + `pointer-events-auto`）+ N3（删 `ManaCapsule`/`LimitedTricksWidget`，非限制赛零显示，限制赛开放费用合并进 `OpponentPanel`） | 锁定态直接点击排序/地置底/坟场放逐展开/滚动条均即时生效；构筑赛无任何开放费用 UI；限制赛在对手情报内紧凑显示 |
| **3d-3** | N5（`OverlayAppearance` 模型 + CSS 变量驱动 + Dashboard 四导航骨架 & 开发者模式收纳） | 调整缩放/字号/宽度/透明度/字体色后 overlay 实时生效且重启保留；默认界面无调试台杂乱感，开启开发者模式可找回全部 Mock/诊断工具 |

---

## 2. 给 Lead 的实施前提醒

1. **行数预算**：`match_state.rs` 当前 `956/960`（Phase 3d 无需动引擎，保持 0 新增）；`manager.rs` 当前 `680/910`，3d-1 改焦点防抖和 `SW_SHOWNA` 尽量放在 `poll_loop.rs` / `win32.rs`，继续压低 `manager.rs` 欠账。
2. **门禁要求**：3d-1 / 3d-2 / 3d-3 完成后统一跑 `cargo test` + `pnpm run typecheck` + `pnpm run build` + `pnpm run check:all` 全绿后提交，推送快照给我做 Phase 3d 独立代码审查，通过后再交用户实机复测并推进 Phase 4。

**签字**：Gemini Neon（Go for Phase 3d implementation）
