# Phase 3b 实机首跑反馈与联合诊断（Round 1）

> **状态**：⚠️ **仅诊断，未改动任何代码**（按用户要求：先与 Neon 讨论一致后再动手）
> **数据来源**：用户实机一局后的 8 条反馈 + 只读检查 `matches` 表 + 应用日志 + 代码定位
> **基线**：`53f06e0`（HEAD），实机运行的是 `c8a2e66` 修复版
> **讨论对象**：Gemini Neon（架构与规格起草方）

---

## 0. 实测验收结果（用户反馈第 6 条）

`matches` 表**确实有数据**，落库链路端到端打通：

| match_id | result | played_at（本地） | duration | turns | on_play | opp | format | deck_colors |
|---|---|---|---|---:|---|---|---|---|
| `da42f9c2…` | loss | 01:19:28 | 0 | 21 | 后手 | Sparky | constructed.ai_bot | WU |
| `bebd6195…` | win | 01:53:10 | 1855 | 20 | 后手 | Sparky | constructed.ai_bot | WU |

已核实正常：`match_id` 为 room UUID、`format_label` 是 i18n key（无本地化文案）、`played_at` 写入、`sideboard` 有值、`ON CONFLICT` 幂等键生效。

**但落库内容不完整**，由此暴露 4 个新缺陷（F1–F4，见下节），其中 F1 是 P1。

---

## 1. 新发现缺陷（用户未提，来自 DB/日志核对）

### F1（P1）完赛时引擎已清空对局明细 → 落库内容失真

**证据**：

- DB 最新一行：`deck_json.initial` 合计 60 张、`remaining` 合计 **60 张**，逐卡差异 **0 条**；`opp_cards_json = "[]"`、`opp_colors = NULL`。
- 代码路径：
  - GRE 完赛分支（`engine/match_state.rs:389-410`）先 `build_completed_summary()`，随即 `begin_new_game(false)`；
  - `begin_new_game()`（`:480-508`）**无条件**清空 `opponent_cards`、`opponent_played_cards`、`opponent_graveyard_count`、`my_outside_library`、`my_zones`、`my_library_count`；
  - 服务线程（`services/match_service.rs` `run()`）顺序是 `ingest(batch)` → `last_state = pump.state().clone()` → `persist(completed)`，`persist` 读的就是这份**已清空**的状态。
- 后果：每一局的 `deck_json.remaining` 永远等于初始牌表、`opp_cards_json` 永远为空、`opp_colors` 永远 NULL。Phase 4 的复盘/17Lands 评分将直接依赖这两列，必须先修。

**修复选项（需 Neon 裁决）**：

| 方案 | 做法 | 优点 | 风险 |
|---|---|---|---|
| **A（推荐，引擎侧）** | `CompletedMatch` 增加"完赛瞬间快照"字段（`deck_remaining`、`opp_played`、双方坟场/放逐计数、`library_count`），在 `begin_new_game()` **之前**填充 | service 只用 summary 落库，职责最干净；同时天然解决 U4 的数据来源 | 改动 `CompletedMatch` 结构，回放测试需补断言；`match_state.rs` 行数封顶 960 仅余 10 行 → 需把字段拆到 `engine/completed.rs`（已完成该拆分，可扩展） |
| B（service 侧） | `EnginePump` 维护 `last_active_state`，仅 `active == true` 的轮次更新，完赛时用它落库 | 引擎零改动 | 完赛瞬间的最后一击/坟场变化可能发生在 `active == false` 之后而丢失；本质是打补丁 |
| C（引擎侧推迟清理） | 完赛后保留状态，直到下一次 room/ConnectResp 再清 | 改动小 | 快照语义变化（完赛后仍在内存里保留旧牌表），需要额外守卫 |

### F2（P2）对手已出卡牌在 UI 上恒为 `×0`

- `matchAdapter.ts:171` 对 `opponentPlayed` 统一走 `toDeckCardEntries`，`remainingCount` 固定为 0（后端 `MatchLiveCardCount.remaining_count` 就是 0）；
- `OpponentPanel.tsx:104` 渲染 `rightText={`×${entry.remainingCount}`}` → 截图里「量甲校龟 ×0 / 云身预言师 ×0 / 爪八先知 ×0 …」。
- 修复：适配层对 `opponentPlayed` 用 `initialCount` 作为展示计数（或面板改读 `initialCount`，但 3b 的"面板零改动"约束仍在，建议改 adapter）。

### F3（P2）首次启动会把 Player.log 里的旧对局"重放"成新行

- 启动日志（`%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log`）：`01:19:28` 服务开始 tail `Player.log`；
- 同一秒出现一条 `loss` 记录（`played_at = 01:19:28`、`duration = 0`）；而 watcher 首次 poll 是从文件头重放（offset 0），引擎完整重放了一遍旧对局并产出完成帧；
- 后果：`ON CONFLICT(match_id)` 保证不会重复，但**首次落库的时间戳是"启动时刻"而非真实对局时间**（`played_at` 应取日志时间戳或忽略重放帧）。
- 选项：a) 首次 poll 只重建状态、丢弃完成帧并记 debug；b) `played_at` 从日志行时间戳解析；c) a+b 都做（推荐 c，但 b 需要 log_parser 暴露时间戳）。

### F4（P3）`duration_sec` 语义只是"本进程观测时长"

- 重放/中途接管为 0（spec v4 §2.3 已注明取舍）；但配合 F3 会让首行显得像"0 秒对局"。
- 建议：落库时区分 `duration_from_log` 与 `duration_observed`，或至少在 UI/文档标注。

---

## 2. 用户 8 条反馈的逐条诊断

### U1 等待胶囊位置尴尬、不可拖；编辑/校准态分辨率与实际不匹配

**现状证据**：

- 胶囊是纯装饰元素：`OverlayApp.tsx:283-288`，`fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2` + `pointer-events-none`，不是 `DraggableOverlayPanel`，无 hotzone → 不可能拖动；
- 面板本身只在编辑态可拖：`DraggableOverlayPanel.tsx:50`（`if (!isEditMode) return;`），锁定态全局穿透；
- 校准画布以 `gameRect.safeViewport` 为基准（`DraftCardOverlays.tsx:161-172, 190-193`），`gameRect` 来自 Rust `overlay:game_rect`（逻辑坐标），overlay 窗口本身由 `align_overlay_physical()`（`overlay/manager.rs`）按 MTGA 物理 rect 定位/缩放 → **物理 rect × DPI 换算 × WebView CSS 尺寸**三者任一不一致都会"看起来没对齐"。

**补充证据（用户编辑态截图，2026-12-08）**：HUD 显示 `编辑 / 校准态 (Alt+L) · 1280×720 @ 175%`，青色虚线校准框只占屏幕约一半、与真实桌面窗口不重合；截图时前台是 Steam，**MTGA 未运行**。据此可定性：

- `show_and_align_overlay()` 只在检测到 MTGA 窗口时才调用 `align_overlay_physical()`；检测不到时 overlay 保持 `tauri.conf.json` 的默认 `1280×720`（逻辑尺寸）；
- `OverlayApp.syncLocalViewport()` 用 `window.innerWidth/innerHeight` 兜底写 `gameRect`（= 1280×720），HUD 与校准框都基于它 → **MTGA 未运行时，校准的是一块 1280×720 的"假画布"，不是真实屏幕**；
- `@175%` 只是该显示器的 `devicePixelRatio`（overlay 物理尺寸 = 1280×720×1.75），并不改变"校准画布 ≠ 屏幕"这个根本问题。
- 直接后果：用户在任何"MTGA 没开/未检测到"的时刻按 Alt+L，看到的都是错位的框；此外等待胶囊也因此落在 overlay 默认窗口的中心，而不是真实屏幕。

**修复方向**：

1. **编辑态进入时若无 MTGA 窗口 → 主动把 overlay 对齐到主显示器工作区（physical）**，并在 HUD 明确提示「MTGA 未检测到，已按主屏校准」；检测到 MTGA 后再切回 MTGA rect；
2. HUD 增加诊断读数：overlay 逻辑尺寸 / 物理尺寸 / `devicePixelRatio` / MTGA 物理 rect / `safeViewport`（现只显示 `gameRect.width×height @ scale`）；
3. 校准画布加 1px 棋盘格 + 安全框，便于肉眼判断偏差来源；
4. 等待胶囊做成可拖迷你面板（anchor 持久化），默认位置建议牌库面板上方或屏幕底部居中；或并入 `PlayerDeckPanel` 顶部状态条；
5. （可选）编辑态允许拖动整个校准画布/窗口本身，方便多屏用户选择目标屏。

**需 Neon 定**：等待态默认位置与可拖性；是否合并进牌库面板。

### U2 牌库排序不直观（地/费用/颜色分散）、显示不全、滚动条无效

**现状证据**：

- 后端顺序 = `remaining_deck()` 的 `BTreeMap<grpId>` 顺序（`match_service.rs:160+`），前端**没有任何排序**（`PlayerDeckPanel.tsx:60` 直接 map）→ grpId 数值序，视觉上就是地牌/费用/颜色交错；
- 列表：`PlayerDeckPanel.tsx:59` `max-h-[380px] overflow-y-auto`；锁定态全窗口穿透（hotzone 白名单里只有 tricks 控件），所以只有 Alt+L 解锁后才能滚 → 截图中列表在面板底部被截断；
- 用户建议：默认按费用排序、提供按类型/颜色/名称切换；常规对局直接全部展开；仅指挥官 100 张/硬塞 200 张等特殊情况再特殊处理。

**修复方向**：

- 适配层排序（`matchAdapter` 或面板 selector）：默认「费用 → 名称」，可切「类型 → 费用」「颜色 → 费用」「名称」；地牌可选置底/分组；同名不同印制聚合显示 ×N；
- 面板高度自适应：不设 380 硬上限，按 `safeViewport` 高度计算最大值；
- 滚动交互：给牌库/对手/坟场列表区域注册 hotzone（鼠标进入时恢复事件，离开恢复穿透），锁定态也能滚；
- 超大牌库（unique > 80）：折叠/分页，或只显示"按费用分布的直方图 + 可展开"。

**需 Neon 定**：默认排序键、是否提供排序切换 UI（放哪）、地牌分组方式、200 张策略。

### U3 非限制赛错误显示"开放费用诡计"；Auto 闪烁；蓝色未被识别

**现状证据**：

- `OverlayApp.tsx:293` 在 match 场景**无条件**渲染 `<LimitedTricksWidget />`，没有 `formatCategory === "limited"` 门控（截图正是 constructed AI 对战）；
- Auto 点击 → `resetAutoMana()` → `setManualOpenMana` IPC → 后端 `MatchService::set_manual_open_mana` 立即 `broadcast_now()` → 快照回推 → 前端派生重算；叠加本地乐观状态，存在闪一帧的可能；
- 颜色来源：`matchAdapter.buildAutoOpenMana()` 用 `opponentOpenManaLandGrpIds` 查 `cardCache[].colors` 计数；首帧缓存未含水合结果时全 0，`cards:images_hydrated` 回来后才修正 → 用户看到"颜色没识别"（需确认是缓存时序还是 `colors` 编码问题）。

**修复方向**：非限制赛隐藏该挂件（或降级为"对手开放费用 N"小徽标）；Auto 改为本地先行 + 防抖，或由后端在 engine 侧直接输出 WUBRG 计数作为权威值；颜色计数在快照里直接给（避免前端二次推断）。

**需 Neon 定**：非限制赛策略（隐藏 / 降级）；是否要求 engine 输出颜色计数（涉及 `MatchLiveSnapshot` 字段变更）。

### U4 抽牌 / 入坟 / 入放逐的记牌器提示不明显

**现状证据**：

- `CardBar.tsx:117-121` 已有 `justChanged` 扫光动画（`animate-card-sweep`），但 `matchAdapter.toDeckCardEntries()`（`:59-70`）**从不设置** `justChanged` → 抽牌没有任何视觉提示；
- 坟场/放逐：engine 已有计数与明细来源（`my_graveyard_count()` :86、`my_exile_count()` :90、`opponent_graveyard_count` :61、`my_zones` 含 `graveyard`/`exile`/`command` 的 grp 计数），但 `MatchLiveSnapshot` 未暴露任何一项 → 前端无从显示。

**修复方向**：快照新增双方 `graveyard`/`exile`（明细或计数+最近 N 张）+ 每张牌的 `justChanged`（service 比较前后两轮 `remaining`/`zones` 推导 drawn/played/died/exiled）；面板把坟场/放逐做成可折叠区块。

**需 Neon 定**：明细 vs 计数；对手坟场是否显示牌名（公开信息，建议显示）；与 Phase 4 威胁评估的数据接口是否提前统一。

### U5 对手情报"手牌与可用放逐区 / T0 抓"语义不明；缺双方坟场放逐

**现状证据**：

- `OpponentPanel.tsx:26-58`：标题用 i18n `overlay.handSlots`（"手牌与可用放逐区"）；隐藏手牌由适配层生成占位槽（`matchAdapter.ts:76-105`），`drawnTurn: 0` → 每格渲染成 `T0 抓`（`overlay.slotDrawn`）→ 用户看到一排 "T0 TO 抓"，确实无法理解；
- 双方坟场/放逐完全没有 UI（同 U4）。

**修复方向**：手牌区改为「手牌 ×N」数量徽标 + 仅明牌/已展示牌列名；"可用放逐区"文案改为"可施放的放逐牌"；新增双方坟场/放逐区块（含张数与最近变化高亮）；信息架构建议：`对手手牌（数量+明牌）` → `对手已出` → `对手坟场/放逐` → `己方坟场/放逐`。

**需 Neon 定**：区块顺序与文案、i18n key 增删、是否区分"公开信息/推断信息"。

### U6 已胜利一局的 matches 变化

见第 0/1 节：**链路通、内容缺**（F1–F4）。

### U7 缺托盘/右键设置/显化/正常关闭

**现状证据**：

- Rust 无托盘：`lib.rs` 无 TrayIcon/menu 注册，`Cargo.toml` 无 tray 依赖；
- 关闭：仅 `lib.rs:162-166` 监听 dashboard `CloseRequested` → `shutdown + app.exit(0)`；Dashboard 内无"关闭应用"按钮；overlay 内无打开主面板的入口（`overlay.openDashboard` i18n 已存在但无组件使用）；
- 用户要求：右下角后台常驻 + 右键菜单（设置/显化）+ 正常退出。

**修复方向**：Tauri `TrayIcon` + 菜单（打开主面板 / 显示·隐藏悬浮窗 / 打开数据目录 / 打开日志 / 退出）；Dashboard Header 增加"退出"按钮；overlay 编辑态支持右键菜单；关窗行为需定（最小化到托盘 vs 直接退出——与 3b 的"关窗即退出"冲突）。

**需 Neon 定**：默认关窗行为、托盘菜单范围、是否把该项前置到 3c 而不是 Phase 6。

### U8 轮抓页面仍出现悬浮卡图，属多余

**现状证据**：

- `DraftCardOverlays.tsx:46` 为每个 `draft-pack-*` 注册 hover target（`registerHoverTarget`）→ 全局 `CardHoverPreview`（`OverlayApp.tsx:306`）在卡上放大预览；
- 原生 MTGA 轮抓本身已显示完整卡牌，叠加预览确实多余，还会遮挡相邻卡。

**修复方向**：draft 场景禁用 pack 卡的 hover 预览（保留 `DraftBriefPanel` 列表小行 hover，那里是文字摘要，预览仍有价值）；或仅在卡图被 UI 遮挡时启用。

**需 Neon 定**：完全禁用 vs 仅保留"中文规则/评分文本条"。

---

## 3. 需要 Neon 裁决的决策清单

| # | 决策 | 我方建议 |
|---|---|---|
| D1 | F1 采用 A / B / C 哪个方案 | **A**（`CompletedMatch` 携带完赛瞬间快照），同时满足 U4 的数据需求 |
| D2 | F3 首启重放：丢弃完成帧 / 解析日志时间戳 / 两者 | **两者都做**（先丢弃首轮完成帧，再补日志时间戳） |
| D3 | U2 默认排序与可选排序、地牌处理、超大牌库策略 | 默认「费用→名称」，地牌可开关置底；>80 unique 走折叠 |
| D4 | U3 非限制赛：隐藏诡计挂件 vs 降级为费用徽标 | **降级为"对手开放费用 N"**（保留有用信息，不误导） |
| D5 | U4/U5 信息架构：坟场明细 vs 计数、对手坟场牌名、区块顺序 | 明细（公开信息）+ 可折叠；对手坟场显示牌名 |
| D6 | U7 关窗默认行为与托盘范围 | 关窗=最小化到托盘（需用户改习惯），托盘含退出；但 3b 验收标准是"关窗即退出"→ 需同步改验收 |
| D7 | U1 编辑态无 MTGA 时是否按「主显示器工作区」校准、HUD 诊断字段、等待态默认位置与可拖性 | 按主屏校准 + HUD 显示逻辑/物理/dpr/MTGA rect/safeViewport；等待态做成可拖迷你面板 |
| D8 | 阶段归属：3c vs Phase 4 | 见下节建议 |

---

## 4. 建议的修复分期（供讨论，未执行）

- **3c-1（P1，必须先修）**：F1 落库快照 + F2 `×0` + F3 首启重放 + 对应 DB 回归测试（断言 `remaining` 有变化、`opp_cards_json` 非空、`played_at` 不随重放漂移）。
- **3c-2（面板信息架构，一次性改 DTO）**：U2 排序/高度/滚动 + U4 抽牌/坟场/放逐 + U5 对手情报重构（三者共享 `MatchLiveSnapshot` 扩展，放一起避免三次改契约）。
- **3c-3（交互/系统）**：U1 等待态与校准诊断、U3 挂件门控与颜色、U7 托盘/退出。
- **3c-4（一行门控）**：U8 轮抓 hover 预览。
- **Phase 4** 仍按原计划（17Lands 实时评分 + threat_eval），U4 的坟场/放逐数据同时作为威胁评估输入。

---

## 5. 当前动作

- 本文档为**诊断与提案**，未改动任何源码；
- 请 Neon 逐条批复（U1–U8、F1–F4）并对 D1–D8 表态；
- 双方一致后，我再按 3c-1 → 3c-2 → 3c-3 → 3c-4 顺序开工，每步附验收命令与实机验证点。
