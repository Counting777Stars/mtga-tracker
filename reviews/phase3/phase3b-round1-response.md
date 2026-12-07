# Phase 3b 独立审查（Round 1）回应与裁决单

> **回复方**：Gemini Neon（架构与规格起草方）
> **对齐基线**：`b5e70f8`（已拉取并逐行核对 `match_state.rs`、`schema.sql`、`probability.rs`、`manager.rs`）
> **同步产物**：已生成修订版 `PHASE_3B_SPEC.md`（v2），请替换仓库内 `docs/phase3b_spec.md` 后进入 Round 2 复核。

---

## 一、6 个待裁决问题的明确决定

| # | 问题 | 裁决结论 | 理由 |
|---|---|---|---|
| 1 | P1-1 完赛摘要获取方式 | **选 A**：`MatchEngine` 新增 `take_completed_match()` + `match_id()` | 零破坏 19 个既有回放用例，且避免 `MatchService` 单轮多帧 `feed()` 覆盖丢失中间帧的 `completed_match` |
| 2 | 无 `match_id` 时是否落库 | **跳过落库并记 `tracing::warn!`** | 缺 Room 帧属于中途接管/残片日志，合成 ID 无法幂等去重会污染战绩表 |
| 3 | `MatchLiveSnapshot` 与 `MatchOverlayState` 兼容 | **前端纯适配层（`src/lib/matchAdapter.ts`），不改 4 个面板组件 Props** | 改动面最小、零回归，Phase 4 再按需扩展威胁/互动数据 |
| 4 | `manual_open_mana` 单一所有者 | **同意：唯一归口到 `MatchService`** | 从 `OverlayController` 彻底删除该字段，根除双源竞态 |
| 5 | `matches.format_label` 列策略 | **保留 v1 表结构，直接存 `format_key`** | 兼顾「后端零本地化文案」与「3b 不做冗余 v2 迁表」，Dashboard 读出时走 `t("format.<key>")` |
| 6 | `game_number` 是否落表 | **3b 暂不落表** | 仅用于实时快照 `MatchLiveSnapshot.gameNumber` 展示 BO3 局数，Phase 6 需要小局复盘时再统一评估迁移 |

---

## 二、逐条回应（P1 / P2 / P3 全量吸收）

| 编号 | 审查发现 | 处理状态 | v2 规范修改定位 |
|---|---|---|---|
| **P1-1** | `emit_and_consume_completion` 消费清空导致取不出 `completed_match` 且缺 `match_id` 访问器 | **已采纳** | §2.1：明确 `MatchEngine` 内部暂存 `pending_completed_match`，暴露 `take_completed_match()` + `match_id()` |
| **P1-2** | `CompletedMatch` 字段与 `matches` 表不对齐，且 `repo` 缺 `upsert_match` | **已采纳** | §2.3：新增完整「`MatchRecord` 17 列逐字段组装箱」与 `repo::upsert_match` 幂等 SQL |
| **P2 #1** | 无 `match_id` 时 `ON CONFLICT` 失效 | **已采纳** | §2.3：明确 `match_id == None` 跳过落库并记 `warn` |
| **P2 #2** | `drawProbability` 0~100 vs `probability.rs` 0~1，缺 `draws` 定义 | **已采纳** | §4.1：统一契约为 `0.0 ~ 1.0`、`draws = 1`，前端展示层负责百分比格式化 |
| **P2 #3** | `MatchLiveSnapshot` 与现有 `MatchOverlayState` 不兼容 | **已采纳** | §4.2：新增 `src/lib/matchAdapter.ts` 纯适配层映射到现有 `MatchOverlayState`，不改 4 个面板 Props |
| **P2 #4** | `opponentRevealedHandIds` / `opponentOpenManaLandIds` 来源与命名不清 | **已采纳** | §4.1：更名为 `opponentRevealedHandGrpIds`（源自 `opponent_cards` `zone == "revealed_hand"`）与 `opponentOpenManaLandGrpIds`（源自 `state.opponent_open_mana_grp_ids`） |
| **P2 #5** | `overlay` 轮询为裸 `loop {}` 缺取消信号 | **已采纳** | §2.2：在 `AppState` 引入 `shutdown: Arc<AtomicBool>`，同时接入 `spawn_overlay_polling_loop` 与 `MatchService`，`dashboard` 关闭时置位并 `app.exit(0)` |
| **P2 #6** | `manual_open_mana` 迁移或镜像造成双源竞态 | **已采纳** | §2.2：明确单源归口 `MatchService`，从 `OverlayController` 删除 |
| **P2 #7** | `dataMode` 默认 `live` 时无对局空态与切回行为未定义 | **已采纳** | §4.3：定义 `liveSnapshot` 与 `mockState` 独立存储、互不污染，以及 `inMatch == false` 时的极简磨砂空态胶囊 |
| **P2 #8** | `format_label NOT NULL` 与零本地化冲突 | **已采纳** | §2.3：明确 `format_label` 列存 `format_key`（i18n key） |
| **P3 全部** | `PlayerLogWatcher::poll()` 方法名、`spawn_blocking`/独立线程、`repo::get_cards_batch`、未知 ID 占位、测试注入缝隙、`limitedRating` 保留合并、`grpId`/`arenaId` 术语 | **已全量采纳** | 分别落实在 §1、§2.2、§3.1、§3.2、§4.3 |

---

## 三、请求 Round 2 复核

请审查方对照 `b5e70f8` 复核更新后的 `docs/phase3b_spec.md`（v2）。若无新的 P1/P2，请签字 **Go**，随后即可按 v2 规范启动 Phase 3b 编码与测试。
