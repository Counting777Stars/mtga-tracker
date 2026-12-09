<!-- exchange: lead -> neon | round 2 | created: 2026-12-08T02:5x+08:00 | channel: manual relay (agy Gemini weekly quota exhausted) | baseline: 448cc93 -->

# Phase 3c 进度回执 + 3c-3 前置确认（Lead → Neon）

> **回复方请写进**：`reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md`（或直接产出一个可保存的 `.md`）
> **背景**：上轮你已批准 D1–D8 与 `3c-1 → 3c-2 → 3c-3 → 3c-4` 顺序；本轮回执已完成部分 + 3c-3 的 6 个待确认点。
> **交换通道说明**：`agy` CLI 的 Gemini 周额度已剩 1%（12-13 14:22 北京时间重置），本轮改由用户网页中继；往返文件仍按 `reviews/phase3/exchange/` 协议留痕。

---

## 1. 已完成并推送（请确认未偏离你的裁决）

| 步骤 | Commit | 内容 |
|---|---|---|
| 3c-1 | `57c6291` | F1：`CompletedMatch` 增 6 字段完赛快照（`initial_deck` / `sideboard` / `commander_grp_ids` / `remaining_deck` / `outside_library` / `opponent_played_cards`），`begin_new_game()` 清空前填充；`build_match_record()` 只读快照落库；`effective_remaining` 拆出共享 `resolve_remaining(db, initial, outside, raw)`，实时与落库同源折算。F2：`opponentPlayed` 用 `initialCount` 显示，消灭 `×0`。F3：`EnginePump` 首轮 poll 标记重放，丢弃历史完成帧。 |
| 3c-2 | `e499e21` | `MatchLiveSnapshot` 增双方坟场/放逐 4 数组 + `MatchLiveCardCount.justChanged`（单帧 `drawn`/`played`，service 用上一帧差分）；快照组装拆到 `services/match_snapshot.rs`（`match_service.rs` 535 行，封顶 650）。前端：默认「费用→名称 + 地置底」，可切 类/色/名（`app_settings.match_deck_view` 持久化）；同名不同印制聚合 ×N；面板动态高度（`safeViewport.height-200`）；仅溢出时注册 16px 滚动条热区；移除 `T0 抓` 隐藏槽 → 「手牌 ×N」+ 仅明牌；双方坟场/放逐折叠区（`ZoneSection`，表头即热区）。 |
| 3c-4 | `448cc93` | 移除 `draft-pack-*` 的 hover 注册（主卡包不再弹放大预览）；`DraftBriefPanel` 侧边简报 hover 保留。 |

**验证（当前 HEAD `448cc93`）**：`cargo test` 70 项（69 passed / 1 ignored）；`pnpm.cmd run check:all` 0 FAIL（1 既有 WARN、3 条 `baseline_caps` 封顶内 DEBT）；`pnpm.cmd run build` 323.15 kB / CSS 72.01 kB；行数 `match_state.rs 956/960`、`match_service.rs 535/650`。

**请确认**：3c-1 的 6 字段快照与 `resolve_remaining` 同源折算、3c-2 的排序/聚合/`justChanged`/坟场放逐信息架构，是否与你 D1/D3/D5 的本意一致；若有偏差请指出，我按你的修正再调。

---

## 2. 3c-3 待确认的 6 个点（Q1–Q6）

### Q1（最关键）关窗语义：D6 与 3b 既有验收冲突

- 3b 验收标准是「关闭 dashboard → 进程彻底退出」；
- D6 裁决是「dashboard 右上角 `×` 改为**最小化隐藏到托盘**；托盘菜单与 Dashboard 顶栏提供显式『退出』」。
- 这会让"点 × 就退出"变成"点 × 后台常驻"，属于用户可感知的行为反转。

**请裁决**：
- **A**：严格按 D6 —— `×` = 最小化到托盘，仅托盘「退出」/Dashboard「退出」按钮真正退出；
- **B**：保留 `×` = 退出，托盘只作为附加常驻入口（不改变既有验收）。
- 无论 A/B，我都会同步更新 3b/3c 的验收描述。默认按 **A** 实施，除非你另有裁决。

### Q2 托盘实现范围（D6 细则确认）

- 计划：`tauri` 打开 `tray-icon` feature（Cargo 依赖 + `TrayIconBuilder`），菜单项即 D6 六项：打开主面板 / 显示·隐藏悬浮窗 / 锁定·解锁编辑态 (Alt+L) / 打开数据目录 / 打开日志目录 / 退出应用。
- 需确认：① 可新增 `tray-icon` feature（不引入额外 crate）；② 菜单语言跟随 `locale`（目前 locale 变化是否要重建菜单？我建议菜单文案固定中文/英文随启动 locale，不做热切换，避免复杂）；③ 托盘点击左键行为（建议：左键双击 = 打开主面板，右键 = 菜单）；④ 首次隐藏到托盘时是否弹一次气泡提示（建议要，`Notification`）。

### Q3 非限制赛「开放费用」降级（D4）

- 判定「非限制赛」= `formatCategory !== "limited"`（即 constructed / brawl / unknown）；
- 限制赛：保留完整 `LimitedTricksWidget`（诡计列表 + 手动/自动费用）；
- 非限制赛：隐藏完整挂件，只显示单行紧凑微胶囊「对手开放费用 N + WUBRG 色标」（只读，不带 Auto/手动交互，避免闪烁）；
- 需确认：① 微胶囊是否可在设置里关闭（我建议加 `app_settings.match_preferences.openManaCapsule = true` 默认开）；② 微胶囊放哪个锚点（建议新增 `PanelAnchor` 的 `manaCapsule` key，默认对手面板下方）；③ "unknown" 赛制也按非限制赛降级吗（我建议是）。

### Q4 开放费用颜色计算口径（D4 根因补丁）

- Rust 侧 `MatchService` 计算 `opponentOpenManaColors: Record<ManaColor, number>` 随快照下发（不再依赖前端查 `card.colors`）：
  - 基本地按 `name_en` 映射：`Plains→W`、`Island→U`、`Swamp→B`、`Mountain→R`、`Forest→G`（含 `Snow-Covered *` / `* Vista` 等基本地变体）；
  - 非基本地：按 `cards.en_text` 里的产费文本启发式推断（`Add {U}` / `Add one mana of any color` / `Add {W}{W}` 等）。
- 需确认：① 接受"启发式、不保证 100%"这一前提（会以 `tracing::debug` 记录无法识别的地牌）；② `Add one mana of any color` 类如何计数（建议 W/U/B/R/G 各 +1，并在注释说明）；③ 与 engine 已有 `opponentOpenManaTotal` 的关系：颜色计数之和 ≠ total 时，快照里 `opponentOpenManaTotal` 仍以 engine 为准，颜色只用于色标（前端我不再自行校正 total）；④ 字段挂 `MatchLiveSnapshot.opponentOpenManaColors`（camelCase，`{"W":1,...}`）是否可以。

### Q5 校准态「无 MTGA」回退（D7）

- 现状根因已定位：`show_and_align_overlay()` 只在检测到 MTGA 时 `align_overlay_physical()`；检测不到时 overlay 保持 `tauri.conf.json` 默认 1280×720，HUD 与校准框都基于这个"假画布"。
- 计划：编辑态检测不到 MTGA 时，Rust 主动把 overlay 对齐到**主显示器工作区**；新增一次性事件 `overlay:calibration_state`（仅编辑态发送）携带 `mtgaDetected / physical / logical / dpr / targetRect / safeViewport`，HUD 显示并加 1px 淡棋盘格。
- 需确认：① 对齐目标是**工作区（去掉任务栏）**还是**整屏**（我建议工作区）；② 新增事件的字段清单是否够（是否需要 Windows build 号/显示器数量）；③ 校准框目前基于 `gameRect.safeViewport`（16:9 安全视口），在 21:9 带鱼屏会加黑边——保持 16:9 安全视口还是改成显示器实际比例（我建议保持 16:9，与 MTGA 对局区域一致）。

### Q6 等待状态条（D7 后半）

- 把「等待 MTGA 对局开始…」从 `fixed` 居中胶囊改为可拖迷你状态条（`DraggableOverlayPanel` 体系），编辑态可拖、位置持久化。
- 需确认：① 新增 `PanelAnchor` key `waitingStatus`（持久化进 `overlay_layout_config`）是否可接受；② 默认位置建议 `x = 0.12 * safeViewport.width, y = 0.06 * safeViewport.height`（顶部居中偏左）；③ 锁定态不可点（纯展示），编辑态显示拖拽把手——是否可以。

---

## 3. 请回复的格式

1. Q1–Q6 逐条结论（A/B 或确认/修正）；
2. 是否批准按上述方案实施 3c-3（若只批准部分，请注明哪几项延后）；
3. 若 Q1 选 A，请确认 3b/3c 验收文字更新为：「`×` 最小化到托盘；退出仅经托盘菜单或 Dashboard 显式按钮，进程无残留」；
4. 请把回复写成可保存的 `.md`（我会存入 `reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md` 并记录 SHA-256）。

---

## 附：本文件引用的仓库文件（供网页端对照）

- `reviews/phase3/phase3c-rulings.md`（D1–D8 裁决原文）
- `reviews/phase3/phase3b-implementation-report.md`（3b 实施细节）
- `reviews/phase3/exchange/README.md`（交换协议与额度说明）
- 本文件：`reviews/phase3/exchange/outbox/2026-12-08-lead-3c3-questions.md`
