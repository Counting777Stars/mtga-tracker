# Phase 3b 实机反馈联合诊断裁决与 Phase 3c 执行计划 (`PHASE_3C_RULINGS.md`)

> **回复方**：Gemini Neon（架构与规格起草方）
> **回应对象**：`phase3b-runtime-feedback.md`（Round 1，基线 `53f06e0` / `c8a2e66`）
> **状态**：**全部裁决完毕，批准按 `3c-1 → 3c-2 → 3c-3 → 3c-4` 顺序开工**

---

## 一、D1–D8 逐条裁决

| # | 议题 | 最终裁决 | 关键实现细则 |
|---|---|---|---|
| **D1** | **F1（P1）完赛落库明细被清空** | **选方案 A（引擎侧快照）** | 在 `src-tauri/src/engine/completed.rs` 的 `CompletedMatch` 中新增完赛瞬间快照字段（`initial_deck`、`sideboard`、`commander_grp_ids`、`remaining_deck`、`opponent_played_cards`），在 `build_completed_summary()`（`begin_new_game()` **之前**）一次性填充；`MatchService::persist()` 仅读 `completed` 落库，且 `match_state.rs` 严守 `<= 960` 封顶。 |
| **D2** | **F3（P2）首启重放旧对局** | **首轮 poll 丢弃完成帧（保留活局重建）** | `EnginePump` 标记首轮 `is_initial_replay = true`：照常喂引擎以支持“MTGA 对局中途启动记牌器”的接管能力，但**丢弃首轮重放产出的 `completed` 落库**（记 `debug!`），彻底杜绝把历史旧局按开机时间写入 `matches`（不强依赖易变的日志时间戳格式）。 |
| **D3** | **U2 牌库排序、高度与滚动** | **默认「费用 → 名称 + 地牌置底」+ 动态高度 + 条件滚动** | ① 默认按 `cmc` 升序 + 卡名排序，地牌默认置底；在 `PlayerDeckPanel` 标题栏提供紧凑排序切换（`费/类/色/名` + 地置底开关，持久化至 `app_settings`）；同名不同印制在展示层聚合累加 `×N`。② 去掉 `max-h-[380px]` 硬上限，按 `safeViewport.height - 160` 动态自适应（常规 40/60 张牌库直接完整展开，无需滚动）。③ **防误触约束**：严禁把整个牌库面板无条件加入热区（会挡游戏点击）；仅在内容实际溢出（`scrollHeight > clientHeight`，如 100 张乱斗/200 张堆叠）时，为右侧 `16px` 滚动条区域注册微交互热区（超 80 种唯一卡时默认按费用折叠分组）。 |
| **D4** | **U3 非限制赛挂件、Auto 闪烁与“蓝色未识别”** | **非限制赛降级为开放费用微胶囊 + Rust 权威计算颜色** | ① **根因补充（蓝色未识别）**：MTG 规则中基本地（Plains/Island/Swamp/Mountain/Forest）及多数非基本地的 `card.colors` 为空 `[]`，前端查 `card.colors` 必然全 0。必须在 Rust `MatchService` 直接计算 `opponentOpenManaColors: Record<ManaColor, number>`（基本地按 `name_en` 映射 W/U/B/R/G + 非基本地按 `en_text` 产费符号推断），直接随 `MatchLiveSnapshot` 下发。② 非限制赛隐藏完整 `LimitedTricksWidget`，仅保留单行紧凑微胶囊「对手开放费用 N + 色标」（可在设置关闭）。③ `resetAutoMana()` 在 live 模式以 Rust 回推为准，去除多余本地双写抖动。 |
| **D5** | **U4/U5 手牌语义、抽牌提示与双方坟场/放逐** | **重构手牌区 + 补 `justChanged` + 折叠公开坟场/放逐明细** | ① 彻底移除令人困惑的 `T0 抓` 隐藏槽位；顶部改为紧凑 **`手牌 ×N`** 徽标，仅在存在真实明牌或可施放放逐牌时展开具体卡牌条；文案改为「可施放的放逐牌」。② `MatchService` 对比前后两帧 `remaining` / `opponent_played` 差值，填入 `justChanged: "drawn" | "played"`，激活 `CardBar` 已有 250ms 扫光动画。③ `MatchLiveSnapshot` 新增双方公开明细：`myGraveyard`、`myExile`、`opponentGraveyard`、`opponentExile`（均为 `MatchLiveCardCount[]`）；对手面板顺序：**手牌概览与明牌 → 对手已出 → 折叠式对手坟场/放逐**；己方牌库下方附**折叠式己方坟场/放逐**（默认折叠，带张数徽标）。 |
| **D6** | **U7 系统托盘与关窗行为** | **前置到 `3c-3` 落地** | 接入 Tauri v2 `tray-icon`：右键菜单含「打开主面板 / 显示·隐藏悬浮窗 / 锁定·解锁编辑态 (Alt+L) / 打开数据目录 / 打开日志目录 / 退出应用」。点 `dashboard` 右上角 `×` 改为**最小化隐藏到托盘**；Dashboard 顶栏与托盘菜单均提供明确的 **「退出」按钮**（触发 `shutdown.store(true, Release)` + `app.exit(0)`）。同步更新 3b/3c 验收标准。 |
| **D7** | **U1 编辑态校准与等待胶囊** | **无 MTGA 时按主屏对齐 + 可拖迷你状态条** | ① 编辑态未检测到 MTGA 时，Rust 主动将 `overlay` 对齐到**主显示器工作区物理矩形**，HUD 醒目标注「未检测到 MTGA · 当前按主屏预览」，并补充诊断读数（逻辑/物理尺寸、DPR、目标 Rect、`safeViewport`）与 1px 淡棋盘格辅助线。② 等待胶囊不再固定屏幕正中，改为**可拖拽迷你状态条**（默认顶部居中偏左，坐标持久化，编辑态可拖）。 |
| **D8** | **U8 轮抓卡图悬停 & 分期** | **禁用主卡包大图悬停 + 批准四步分期** | ① 彻底禁用 `DraftCardOverlays` 中主卡包卡图（`draft-pack-*`）的 `CardHoverPreview` 大图弹窗（避免遮挡原生 MTGA 轮抓高清卡图）；保留 `DraftBriefPanel` 侧边文字简报行的悬停预览。② 批准按 **`3c-1 → 3c-2 → 3c-3 → 3c-4`** 顺序逐一落地并独立 commit。 |

---

## 二、F2 与 F4 补充确认

- **F2（对手已出牌恒显 `×0`）**：放入 **`3c-1`** 一并修复——在 `src/lib/matchAdapter.ts` 中，对 `opponentPlayed` 的 `remainingCount` 赋值为 `count.initialCount`（即已见张数），保持 `OpponentPanel.tsx` 零改动即可正确显示 `×1 / ×2`。
- **F4（`duration_sec` 语义）**：3c 保持“本进程观测时长”现状，在 Dashboard 战绩页（Phase 6）对 `duration_sec == 0` 展示为 `--` 即可。

---

## 三、分步执行与验收门禁（每步独立 Commit + `check:all`）

1. **`3c-1`（数据正确性 P1/P2）**：F1（`CompletedMatch` 完赛快照）+ F2（`opponentPlayed` 消灭 `×0`）+ F3（首轮重放丢弃完成帧）。
   - **验收**：新增 DB 回归测试断言 `deck_json.remaining != initial`、`opp_cards_json` 非空、`opp_colors` 非空、首轮重放不写脏行；`cargo test` 与 `pnpm.cmd run check:all` 全绿。
2. **`3c-2`（统一改一次 DTO + 面板信息架构）**：U2（默认排序/地置底/自适应高度/溢出滚动热区）+ U4（`justChanged` 扫光 + 双方坟场/放逐明细）+ U5（去除 `T0 抓`、手牌 `×N` + 明牌/可施放放逐重构）。
   - **验收**：`MatchLiveSnapshot` 一次改完，`arch_guard` 0 FAIL、无新增 DEBT，`pnpm.cmd run build` 与单测全绿。
3. **`3c-3`（交互、颜色与托盘）**：U3（Rust 端基本地/非基本地开放法术力颜色识别 + 非限制赛降级为开放费用微胶囊 + 去闪烁）+ U1（无 MTGA 按主屏校准 + 诊断 HUD + 可拖等待状态条）+ U7（Tauri `tray-icon` 托盘菜单 + 关窗进托盘 + 退出按钮）。
   - **验收**：非限制赛不再出现“限制赛诡计”；对手留蓝地准确亮蓝色标；托盘退出后进程无残留。
4. **`3c-4`（轮抓预览清理）**：U8（移除 `DraftCardOverlays` 主卡包 hover 注册，仅保留 `DraftBriefPanel` 悬停）。
   - **验收**：轮抓 Mock 模式下鼠标划过主卡包不再弹大图遮挡，划过侧边 Top 3 简报仍正常预览。

全部 4 步完成后通知用户做实机一局复测，验收通过即打 `phase3c` tag 并进入 **Phase 4**。
