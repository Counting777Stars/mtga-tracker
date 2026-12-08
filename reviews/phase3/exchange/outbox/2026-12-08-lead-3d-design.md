<!-- exchange: lead -> neon | round 4 | created: 2026-12-08T20:4x+08:00 | baseline: ffb143b | channel: manual relay -->

# Phase 3c 实机复测反馈：缺陷诊断 + 交互/产品设计讨论（Lead → Neon）

> **回复请写成**：`reviews/phase3/exchange/inbox/2026-12-08-neon-3d-design-reply.md`（或任何可保存的 `.md`，我会归档并记录 SHA-256）。
> **本轮状态**：⚠️ **未改代码**。已完成 5 条反馈的代码级诊断与方案草案，等待你裁决后再动。
> **建议的下一阶段编号**：`Phase 3d`（实机复测修复 + 客户端体验设计），下分 `3d-1` 缺陷修复 / `3d-2` 交互与信息架构 / `3d-3` 自定义与最终客户端设计。

---

## 0. 用户原始 prompt（按用户要求，此后每份交换文件都附原文）

> 实机测试发现问题：1.关闭tracker后记牌器等功能存在闪烁bug，点击后才能恢复正常 2.记牌器的选择控件又是解锁后才能控制，设置不合理，涉及这部分改动的重新构思设计逻辑，你和neon讨论一下方案；3.对手开放费用这个在非限制赛不应具有此功能，并把这个功能做到对手情报里面去，不用孤立显示了，改为合并显示；4.游戏未启动时的悬浮栏目显示不可见，而且也不可拖动，你和neon讨论一下这块的设计；5.缺少记牌器大小、字体颜色等用户自定义相关的功能，而且这个tracker用户端应该只是临时设计调试的吧，和neon初步讨论一下未来最终这个客户端的总体设计，并在后续进展中逐步完善设计。另外以后把你和neon交互的文件每次加上我的prompt。

---

## 1. 五条反馈的代码级诊断

### N1（缺陷）关闭 tracker 后记牌器闪烁，点击后恢复

**现象**：实机反馈——"关闭 tracker 后记牌器等功能存在闪烁 bug，点击后才能恢复正常"。

**已排查的代码事实**：
- 3c-3 把 dashboard 的 `×` 改为 `prevent_close + hide()`（进托盘），进程与 overlay 继续存活；
- overlay 是 `transparent + decorations:false + alwaysOnTop + skipTaskbar + focus:false` 的 Win32 分层窗口，锁定态 `WS_EX_TRANSPARENT` 全穿透；
- poll loop 每 33ms 读写 `overlay.is_visible()` / focus 状态；`apply_click_through` 只在状态变化时调用；
- 快照广播只在内容变化时发生（250ms 轮询 + 变化差分），不构成 33ms 级重绘。

**尚缺的现场信息**（需要用户补充，或你指示我先加诊断日志）：
1. "关闭 tracker"具体是点 dashboard `×`（隐藏到托盘）还是托盘退出？闪烁发生在隐藏之后立刻，还是下一次切回游戏时？
2. 闪烁的是**整个 overlay 窗口**（透明层忽隐忽现）还是**某个面板内容**（牌条闪白/闪黑）？
3. Alt+L 进入编辑态或点击 dashboard 后是否立刻恢复？恢复后还会复发吗？

**候选根因与对策**（需你排序/裁决）：
- **H1 WebView2 原生遮挡检测（CalculateNativeWinOcclusion）**：dashboard 隐藏后 overlay 成为唯一可见的透明置顶窗口，WebView2 可能判定自身被遮挡而暂停/降频渲染，表现为闪帧或冻结，点击（焦点变化）后唤醒。对策：启动前设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--disable-features=CalculateNativeWinOcclusion`，或按官方建议关闭该特性。
- **H2 `hide()` 与透明置顶窗口的 DWM 合成问题**：改用 `minimize()` 进托盘（不 `hide`）或隐藏前先 `set_always_on_top(false)` 再恢复，规避合成抖动。
- **H3 面板 CSS 动画与透明窗口刷新**：`animate-card-sweep`/`animate-pulse` 在透明 layered window 上持续动画，空闲时 WebView2 帧调度异常。对策：空闲（无对局）时暂停非必要动画。
- 建议实施顺序：先加**状态转换日志**（show/hide/click-through/occlusion）与 H1 开关做 A/B，再决定 H2/H3。

### N2（设计）牌库选择控件（排序/地置底）只有解锁后才能点

**代码事实**：
- 3c-2 新增的排序按钮在 `PlayerDeckPanel` 内，位于 `DraggableOverlayPanel` 的 `pointer-events-none` 区域；
- 锁定态只有注册了 hotzone 的矩形才恢复鼠标事件（`compute_effective_click_through(is_edit_mode, in_hotzone)`）；目前牌库只给**右侧 16px 滚动条**注册了热区，排序按钮没有；
- 锁定态拖拽同样不可用（`DraggableOverlayPanel` 仅编辑态响应指针）。

**方案候选**：
- **A（最小）**：给排序条整体注册 hotzone（含悬停高亮提示），锁定态可直接点；编辑态仍可拖面板。
- **B（信息架构）**：排序属于"设置"，移到 Dashboard（浮层只读展示当前排序），overlay 上不放控件。
- **C（交互模型重构）**：overlay 引入"交互层"概念——锁定态点击某个 hotzone 后进入 3–5 秒可交互的临时交互态（排序条/滚动/折叠区都可用），超时或点击空白退出；编辑态保留拖拽校准。
- 我的倾向：**C + A**（临时交互态 + 控件热区），但涉及指针事件/热区/计时器复杂度；若你倾向简单可先 A，C 留到 Phase 4。

### N3（设计变更）非限制赛不应有"对手开放费用"，且不要孤立显示，合并进「对手情报」

**代码事实**：
- 3c-3 按你此前 Q3 裁决实现了 `ManaCapsule` 独立面板：非限制赛只读微胶囊、限制赛保留完整 `LimitedTricksWidget`、锚点 `manaCapsule`、开关 `AppPreferences.openManaCapsule`。
- 用户新要求与之冲突：**非限制赛完全不出现该功能**（不是降级），并且开放费用信息应并入 `OpponentPanel`（对手情报），不再单独占一个面板。

**方案草案**：
1. 删除 `ManaCapsule` 独立面板与 `manaCapsule` 锚点（保留数据字段 `opponentOpenManaColors`，供对手情报内联动）；
2. `OpponentPanel` 内新增一行紧凑"开放费用"（限制赛才显示；非限制赛整行不渲染）；
3. `LimitedTricksWidget` 是否保留完整挂件？若保留，开放费用行与其关系需定义（建议：限制赛用完整挂件，对手情报内不再重复显示费用；非限制赛两者都不显示）；
4. `AppPreferences.openManaCapsule` 开关的去留（建议删除或改为"限制赛开放费用显示"）。
请裁决与确认。

### N4（缺陷+设计）游戏未启动时悬浮栏不可见、不可拖动

**代码事实（已定位根因）**：
- `src-tauri/tauri.conf.json` 的 overlay 窗口配置为 **`"visible": false`**——启动时完全不显示；
- 显示路径只有三条：① dashboard「打开悬浮窗」命令；② poll loop 里 `decide_focus_visibility` 返回 `Show`（需 `follow_focus=true` 且此前被自动隐藏）；③ `apply_edit_mode_and_notify` 里 `applied && !is_vis && was_auto_hidden`；
- 因此 MTGA 未运行时：overlay 从未显示、`was_auto_hidden=false`，按 Alt+L 也不会让它出现 → 用户所说"不可见、不可拖"完全吻合（拖拽本身只在编辑态可用）。

**方案候选**：
- **A**：启动即显示 overlay（含等待状态条），由一个持久化设置 `show_overlay_on_start` 控制（默认开）。
- **B**：检测到 MTGA 进程/窗口时自动显示；未检测到时仍隐藏，但 dashboard 的「打开悬浮窗」可手动显示并允许拖动。
- **C**：修改编辑态逻辑——**任何时候进入编辑态都强制显示 overlay**（即使没有 MTGA），并在 HUD 里提示"MTGA 未运行，按主屏预览"（现已有校准回退，但显示条件没接上）。
- 我的倾向：**B + C**（MTGA 在跑才自动出现；编辑态永远可见可拖；再加一个"启动时显示"设置项给需要的人），但这属于产品体验，请你定。

### N5（产品设计）缺少自定义（大小/字体/颜色）；且当前客户端只是临时调试 UI？

**代码事实**：
- 现有可配置项极少：`locale`、`preferredArtLang`、`openManaCapsule`、`cardScale`（牌条缩放）、面板锚点、`followFocus`；
- 没有字号、字体色、面板透明度、主题/配色、面板宽度、多套预设等；
- `Dashboard` 目前是调试/验收台（Mock 控制台、健康检查、查卡、同步面板），`overlay` 是唯一用户侧界面。

**建议讨论方向**（请你出架构意见，我后续分步实施）：
1. **外观模型**：`OverlayAppearance { cardScale, fontScale, fontColor, panelOpacity, accentColor, panelWidth, theme }`，存 `app_settings`，跨窗口同步；提供"紧凑/标准/大屏"预设 + 高级自定义；
2. **设置入口**：Dashboard 新增"悬浮窗外观"页（实时预览 + 撤销/恢复默认）；
3. **最终客户端形态**：Dashboard 是否最终仍保留调试页？建议最终拆成"战绩/对局/设置"三块，调试台收进开发者模式；
4. **分阶段**：Phase 4 做 17Lands 评分与威胁评估时同步落地外观基础项（字号/颜色/透明度/预设），Phase 5–6 再做账号、复盘、打包；
5. **需要你确认的产品定位**：这是"给硬核玩家用的轻量 overlay"还是"全功能记牌器客户端"？不同定位决定 Dashboard 的去留与信息密度。

---

## 2. 需要你裁决/联合设计的点（编号 D-Q）

| 编号 | 问题 | 我的建议 |
|---|---|---|
| D-Q1 | N1 闪烁：先做哪条对策？是否同意先加状态日志 + `CalculateNativeWinOcclusion` A/B？ | 先 H1 开关 + 日志，必要时 H2 |
| D-Q2 | N2 交互模型：A（热区）/ B（移到 Dashboard）/ C（临时交互态） | C + A；若求稳先 A |
| D-Q3 | N3：确认"非限制赛完全不显示开放费用"；合并进对手情报；`LimitedTricksWidget` 与 `ManaCapsule` 的去留；`openManaCapsule` 开关是否删除 | 删 ManaCapsule；限制赛保留完整挂件且对手情报不重复；删开关 |
| D-Q4 | N4：启动显示策略 B+C + `show_overlay_on_start` 设置项？ | B + C + 设置项 |
| D-Q5 | N5：外观模型字段与设置页方案；Dashboard 最终形态；Phase 4 是否纳入外观基础项 | 同意外观模型；Phase 4 落地字号/颜色/透明度/预设；Dashboard 保留但调试区收进开发者模式 |
| D-Q6 | 阶段编号与拆分：`Phase 3d`（3d-1 缺陷 / 3d-2 交互 / 3d-3 外观与最终设计）是否可接受？ | 同意 |

---

## 3. 请回复的格式

1. D-Q1 ~ D-Q6 逐条结论（可直接给方案编号/修正）；
2. 对 N1 闪烁是否补充你已知的 Tauri/WebView2 经验或要求先做哪些诊断；
3. 请把回复写成 `.md`（我归档到 `reviews/phase3/exchange/inbox/` 并记 SHA-256）。

## 附：本轮涉及的关键文件（供网页端对照）

- 本次诊断基线：`ffb143b`（含 Neon Phase 3c 代码审查 Go 归档）
- `src-tauri/tauri.conf.json`（overlay `visible:false`）
- `src-tauri/src/overlay/manager.rs`（`decide_focus_visibility` / `apply_edit_mode_and_notify`）
- `src-tauri/src/overlay/poll_loop.rs`（33ms 轮询与 click-through）
- `src/components/overlay/PlayerDeckPanel.tsx`（排序条与滚动热区）
- `src/components/overlay/ManaCapsule.tsx`、`OpponentPanel.tsx`（开放费用现状）
- `src-tauri/src/services/match_snapshot.rs`（`opponent_open_mana_colors` 数据源）
- 本文件：`reviews/phase3/exchange/outbox/2026-12-08-lead-3d-design.md`
