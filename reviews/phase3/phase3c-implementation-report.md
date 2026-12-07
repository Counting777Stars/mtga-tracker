# Phase 3c 实施报告（Lead，2026-12-08）

> 依据：Neon 裁决 D1–D8（`reviews/phase3/phase3c-rulings.md`）+ 3c-3 六问裁决
> （`reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md`）。
> 状态：**3c-1 / 3c-2 / 3c-3 / 3c-4 全部完成**，待用户实机复测；通过后打 `phase3c` tag 进入 Phase 4。

---

## 1. 四步完成情况

| 步骤 | 交付 | 验证 |
|---|---|---|
| **3c-1** 数据正确性 | `CompletedMatch` 6 字段完赛快照（`initial_deck` / `sideboard` / `commander_grp_ids` / `remaining_deck` / `outside_library` / `opponent_played_cards`），在 `begin_new_game()` 清空前填充；`build_match_record()` 只读快照落库；`effective_remaining` 拆出共享 `resolve_remaining`，实时与落库同源折算。F2：对手已出牌用 `initialCount` 显示，消灭 `×0`。F3：首轮重放丢弃完成帧。 | 新增 DB 回归测试（异画折算、快照落库、重放守卫） |
| **3c-2** 面板信息架构 | 快照新增双方坟场/放逐 + `justChanged`（单帧差分）；牌库默认「费用→名称 + 地置底」可切换、同名聚合 ×N、动态高度、仅溢出时 16px 滚动热区；移除 `T0 抓` → 「手牌 ×N + 仅明牌」；新增 `ZoneSection` 折叠坟场/放逐 | typecheck / build / 单测全绿 |
| **3c-3** 交互与系统 | ① Rust 端 `opponentOpenManaColors`（基本地按牌名精确映射 + 非基本地 `en_text` 产费启发式）；② 非限制赛降级为只读微胶囊「对手开放费用 N + WUBRG」（限制赛保留完整挂件）；③ 系统托盘（六项菜单、左键开主面板、右键菜单、工具提示、双语按启动 locale）；④ `×` 最小化到托盘 + 托盘/Dashboard「退出应用」；⑤ 编辑态无 MTGA 时按主显示器工作区校准 + `overlay:calibration_state` 诊断帧 + 1px 棋盘格 + HUD 读数；⑥ 等待胶囊 → 可拖迷你状态条（`waitingStatus` 锚点持久化） | 见下节 |
| **3c-4** 轮抓预览 | 移除主卡包 `draft-pack-*` hover 注册，侧边简报行保留 | — |

## 2. 3c-3 六问落地方式（Neon 裁决原文 → 实现）

| 编号 | 裁决 | 实现 |
|---|---|---|
| Q1 | A：`×` 最小化到托盘，退出仅托盘/顶栏按钮 | `CloseRequested` → `api.prevent_close()` + `window.hide()`；`exit_app` 命令与托盘「退出应用」走 `shutdown.store(true, Release)` + `app.exit(0)`。**托盘创建失败时自动退回"关窗即退出"**，避免藏窗后无法唤回 |
| Q2 | 只加 `tray-icon` feature、六项菜单、启动 locale 固定、左键开主面板 | `Cargo.toml` 仅新增 `tauri/tray-icon`；`TrayIconBuilder` 六项菜单 + tooltip，文案按 `app_preferences.locale` 二选一；左键单击聚焦主面板 |
| Q3 | 非限制赛只读微胶囊、可关闭、新锚点 | `ManaCapsule`（`panelKey="manaCapsule"`），`formatCategory === "limited"` 时不渲染；开关存 `AppPreferences.openManaCapsule`（Dashboard 顶栏按钮） |
| Q4 | 基本地精确 + 非基本地产费启发式 + 各色 +1 + total 以 engine 为准 | `services/match_snapshot.rs::opponent_mana_colors`：`Plains/Island/Swamp/Mountain/Forest` + `Snow-Covered *`；`{W}`…`{G}` 符号与 `any color` 文本启发式；未知地 `debug` 记录；不修改 `opponentOpenManaTotal` |
| Q5 | 主屏工作区对齐、6 字段事件、保持 16:9 | `overlay/calibration.rs`：优先 MTGA 物理 rect，否则 `SystemParametersInfoW(SPI_GETWORKAREA)` → 主屏工作区；`overlay:calibration_state` 携带 `mtgaDetected / physical / logical / dpr / targetRect / safeViewport`；前端 HUD 读数 + 未检测提示 + 棋盘格 |
| Q6 | `waitingStatus` 锚点、默认 0.12w/0.06h、锁定穿透编辑可拖 | 新锚点 `waitingStatus`（默认 `{x:150,y:44}`，旧配置 serde 默认回落）；`WaitingStatusBar` 用 `DraggableOverlayPanel`（锁定 `pointer-events-none`，编辑态显示拖把手） |

## 3. 验证结果

```text
cargo test            73 项：72 passed / 1 ignored
  （31 单测 · 20 回放 · 11 Phase 1（1 ignored）· 5 Phase 2 · 6 Phase 3b）
pnpm run typecheck    0 error
pnpm run build        328.47 kB / CSS 72.42 kB
pnpm run check:all    0 FAIL（1 既有 PORT-001 WARN；3 条 baseline_caps 封顶内 DEBT）
行数预算              match_state.rs 956/960 · match_service.rs 583/650 ·
                      match_snapshot.rs 311/650 · calibration.rs 66/650 ·
                      manager.rs 680（封顶 910）· lib.rs 357/650
                      （均按 arch_guard 的换行计数口径）
```

新增回归测试：`services/match_snapshot` 的 `just_changed` 一次性标记、基本地/产费文本解析；
`models::legacy_*` 两个「旧持久化 JSON 仍能反序列化并补默认锚点/默认开关」测试；
`phase3c` 的落库快照与首轮重放守卫。

## 4. 与裁决的两处实现层微调（已与裁决意图一致）

1. **胶囊开关位置**：裁决写 `app_settings.match_preferences.openManaCapsule`；实际落在已有的 `AppPreferences.openManaCapsule`（`app_settings.app_preferences`）——复用已存在的跨窗口 `app:preferences_changed` 同步与设置命令，避免为单个布尔再开一套 setting/命令；语义与默认值不变。
2. **打开目录**：`tauri-plugin-shell` 的 `open` 被上游标记 deprecated；为不新增 `tauri-plugin-opener` 权限面，保留并局部 `#[allow(deprecated)]`，仅用于打开数据/日志目录。

> Neon 2026-12-08 代码审查（`653cb40`）：**Go（0 × P1 / 0 × P2 / 1 × P3 文档勘误）**；
> 两处实现微调均已同意；P3 行数口径已在本报告修正。
>
> **Phase 4 前置约束**：`match_state.rs` 当前 **956/960**（仅余 4 行），Phase 4 的
> 17Lands 评分 / `threat_eval.rs` / 诡计评估等新逻辑必须落在独立引擎/服务模块，
> 禁止再向 `match_state.rs` 追加行数；必要时先拆分既有子模块。

## 5. 待用户实机复测清单（3c 版）

1. 启动后未开局：出现**可拖迷你状态条**（编辑态可拖），不再固定屏幕正中，也不显示 Mock 假牌。
2. 一局对局：牌库默认按费用排序、地牌置底，标题栏可切 类/色/名 与地置底；超过可视高度时右侧滚动条区域可滚；抽牌/对手出新牌有扫光。
3. 双方坟场/放逐出现折叠区，点击表头展开（锁定态也能点，热区已注册）。
4. 非限制赛不再出现"限制赛诡计"完整挂件，只显示「对手开放费用 N + 色标」微胶囊；对手留蓝地时 U 计数正确；Dashboard 顶栏可关闭该胶囊。
5. 对局结束：`matches` 新行 `deck_json.remaining != initial`、`opp_cards_json` 非空、`opp_colors` 有值。
6. **关闭 dashboard ＝ 最小化到托盘**（进程驻留、悬浮窗仍在）；托盘右键 → 打开主面板 / 显示隐藏悬浮窗 / 锁定解锁编辑态 / 打开数据目录 / 打开日志目录 / 退出应用；Dashboard 顶栏「退出应用」同样彻底退出且无残留。
7. 编辑态（Alt+L）且 MTGA 未运行时：overlay 对齐主屏工作区，HUD 显示 `未检测到 MTGA · 按主屏工作区预览` 与目标分辨率/DPR，带棋盘格。
8. 轮抓界面：划过主卡包不再弹大图，侧边 Top 3 简报行仍可预览。
