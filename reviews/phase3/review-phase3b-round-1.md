# Phase 3b 独立审查单（Round 1）

> 审查对象：`docs/phase3b_spec.md`（Gemini Neon 产出）
> 审查基线：`12d8650`（工作树与该提交完全一致；`arch_guard` 0 FAIL，`cargo test` 54 passed）
> 审查方式：**只读**——对照规格逐条核对现有代码，不改任何源码
> 审查日期：2026-12-08

---

## 0. 结论

**Hold**：存在 **2 个 P1** 与 **8 个 P2**。方向与架构边界（`ARCH-001`/`ARCH-002`/`I18N-001`）都对，但规范里假设的引擎 API 与现有代码不一致，按现稿直接编码会卡在「拿不到完赛摘要」和「落库字段凑不齐」两处，且推送载荷与现有前端类型不兼容。

P1 必须先解决；P2 建议在 Round 2 一并收敛；P3 可进编码时顺手处理。

---

## 1. P1（阻塞：按现稿无法实现或会写错）

### P1-1 完赛摘要无法从引擎取出（`feed()` 返回前已被清空）

- **规格位置**：§2.2「当 `MatchEngine` 产出 `CompletedMatch` 摘要时，立即通过 `db::repo::upsert_match(&db, &summary)` 写入」
- **代码证据**：
  - `src-tauri/src/engine/match_state.rs:192` `pub fn feed(&mut self, event: &LogEvent) -> Option<MatchState>`；
  - `:612-621` `emit_and_consume_completion()` 先 `emit_if_changed()` 拿快照，**随后立即把 `state.completed_match` 与 `last_emitted.completed_match` 清空**再返回；
  - 因此 `feed()` 的返回值、以及随后的 `engine.state()` 上，`completed_match` **恒为 `None`**（`MatchState.completed_match` 字段见 `:83`）；
  - `current_match_id` 是 `MatchEngine` 的**私有字段**（`:149`），没有任何访问器。
- **影响**：service 既拿不到完赛摘要，也拿不到 `match_id`，§2.2 与 §4.1 的 `matchId` 都落不了地。
- **最小修复（二选一，建议 A）**：
  - A. 引擎新增消费语义 API：`pub fn take_completed_match(&mut self) -> Option<CompletedMatch>` + `pub fn match_id(&self) -> Option<&str>`；service 在每轮 feed 后调用 `take_completed_match()`。这不破坏 `engine` 纯逻辑约束（不加 DB/tauri 依赖）。
  - B. 把 `feed` 的返回改成 `FeedOutcome { snapshot: Option<MatchState>, completed: Option<CompletedMatch> }`，同步改 `log_replay.rs` 的 19 个用例调用点（改动面大，不推荐）。
- **判定依据**：这是 spec 与现有实现最硬的一处冲突，必须在 Round 2 明确写进 §2.2。

### P1-2 `upsert_match(&db, &summary)` 与 `matches` 表结构对不上

- **规格位置**：§2.2「`db::repo::upsert_match(&db, &summary)`」「`INSERT INTO matches (...) ON CONFLICT(match_id) DO UPDATE`」
- **代码证据**：
  - `CompletedMatch`（`match_state.rs:43-53`）只有 9 个字段：`event_name`、`format_category`、`format_key`、`set_code`、`opponent_name`、`on_play`、`result`、`turns`、`game_number`；
  - `matches` 表（`src-tauri/src/db/schema.sql:59-77`）要求：`match_id TEXT PRIMARY KEY`、`format_label TEXT NOT NULL`、**`deck_json TEXT NOT NULL`**、**`opp_cards_json TEXT NOT NULL`**、`played_at INTEGER NOT NULL`，且**没有** `format_key` / `game_number` 列；
  - `repo` 目前**没有** `upsert_match`（`db/repo.rs` 公共函数清单：`upsert_sets_batch`/`get_set_name_zh`/`upsert_alt_to_base_batch`/`resolve_base_arena_id`/`upsert_cards_*`/`get_card_by_arena_id`/`get_card_by_name_en`/`get_db_stats`/`get_setting`/`set_setting`）。
- **影响**：按现稿无法调用；即使补 `upsert_match`，`deck_json`/`opp_cards_json`/`format_label`/`played_at` 也没有数据来源定义。`game_number` 无处落库。
- **最小修复**：spec 新增「`MatchRecord` 组装箱」小节，逐字段给出**来源**与**缺省**：

  | 表列 | 来源 |
  |---|---|
  | `match_id` | `engine.match_id()`；`None` 时按 §P2-1 的 fallback 规则生成 |
  | `event_name` | `MatchState.event_name` |
  | `format_category` / `format_label` | `format_category` 原值；`format_label` 存 **i18n key**（见 P2-8） |
  | `set_code` | `MatchState.set_code`（可为 `NULL`） |
  | `opp_name` | `MatchState.opponent_name` |
  | `result` | `CompletedMatch.result`（`win`/`loss`；和棋见 Round 1 遗留 issue #7） |
  | `on_play` / `turns` | `CompletedMatch.on_play` / `turns` |
  | `deck_json` / `opp_cards_json` | 由 service 序列化 `MatchState.my_initial_deck`（含剩余数）与 `opponent_played_cards`，**spec 需定义 JSON schema** |
  | `played_at` | `chrono::Utc::now().timestamp()` |
  | `game_number` | 新增 schema 迁移 v2 加列，或明确「3b 丢弃」并写进已知取舍 |

---

## 2. P2（实现前必须收敛，否则行为会错）

### P2-1 幂等落库缺少 `match_id` 来源
- **规格**：§2.2「保证日志截断重放或进程重启时绝不产生重复战绩行」
- **代码**：`current_match_id` 只在 room 帧出现时赋值（`match_state.rs:234-258`）；无 Room 帧开局、`ConnectResp` 先行、日志截断重放时可能为 `None`；`MatchEngine::reset()`（`:187`）会清空它。
- **影响**：`match_id` 为 `None` 时无法 `ON CONFLICT`，重放必然产生重复行，与规格承诺相反。
- **修复**：明确 fallback 规则（例如 `format_category + set_code + opponent_name + 本进程内序号`，或「无 matchId 时不落库只记 warn」），并写进 §2.2。

### P2-2 `drawProbability` 单位与 `draws` 参数未定义
- **规格**：§4.1 `drawProbability: number; // 0 ~ 100，由 Rust engine/probability.rs 超几何计算`
- **代码**：`probability.rs:8` `pub fn hypergeom_at_least_one(library: i32, copies: i32, draws: i32) -> f64`，返回值是 **0.0~1.0**，且**没有默认 `draws`**。
- **影响**：直接透传会小 100 倍；`draws` 取值（抽 1 张？到本回合结束？）不确定会导致概率无意义。
- **修复**：spec 写死 `drawProbability = round(hypergeom_at_least_one(library, remaining, 1) * 100)`（或明确 `draws` 的定义），并注明四舍五入口径。

### P2-3 推送载荷与现有 `MatchOverlayState` 不兼容（会打断现有 4 个面板）
- **规格**：§4.1 `MatchLiveSnapshot`
- **代码**：`src/types/tracker.ts:176-203` 的 `MatchOverlayState` 是现有组件的输入；与 spec 载荷的差异：
  - `formatLabel` vs `formatKey`；
  - `opponentHandSlots[]`（带 `drawnTurn`/`isOpeningHand`/`revealedCard`）vs `opponentHandCount` + `opponentRevealedHandIds`；
  - `opponentOpenMana{isAutoMode, availableColors}` vs `opponentOpenManaTotal` + `opponentOpenManaLandIds`；
  - 缺失 `opponentThreats`、`limitedTricks`、`recentBombAlert`（Phase 4 才产出）。
- **影响**：`PlayerDeckPanel`/`OpponentPanel`/`LimitedTricksWidget`/`BombAlertToast` 直接读这些字段；按 spec 换类型要么编译不过，要么运行时空白。
- **修复**：spec 明确 3b 采用**适配层**：store 把 snapshot 映射成现有 `MatchOverlayState`，并规定 Phase 4 未产出的字段取空（`opponentThreats: []`、`limitedTricks: []`、`recentBombAlert: null`）；或明确「3b 同时改造 4 个组件的 props」，二选一写清。

### P2-4 两个新字段在引擎里没有对应数据
- **规格**：§4.1 `opponentRevealedHandIds: number[]`、`opponentOpenManaLandIds: number[]`
- **代码**：`MatchState` 只有 `opponent_cards: Vec<OpponentCard>`（含 `instance_id`/`zone`，`:68`）与 `opponent_open_mana_grp_ids: Vec<i32>`（`:74`）——后者是 **grpId**，不是「地牌实例 id」；也没有「已展示手牌 id」列表。
- **修复**：字段改名为语义正确的 `opponentOpenManaGrpIds`；`opponentRevealedHandIds` 要么改为从 `opponent_cards` 里 `zone == "hand"` 推导（并说明推导口径），要么删掉留给 Phase 4。

### P2-5 关闭窗口退出时「停止线程」没有可用机制
- **规格**：§2.2「监听 dashboard 的 `CloseRequested`：置位退出标志、停止 `MatchService` 与 `overlay` 轮询线程，并调用 `app.exit(0)`」
- **代码**：`overlay/manager.rs:701-708` 的 `spawn_overlay_polling_loop` 是裸 `loop { ... }`，**没有任何取消信号**；`MatchService` 尚不存在。另外该能力此前在 `3150d56` 实现过，随后按基线要求被 `3f539ec` revert 掉。
- **修复**：给轮询循环加 `Arc<AtomicBool>`（或 `tokio::sync::watch`）并在关闭时置位；spec 写明「优雅停止」的判定标准（线程 join 超时？还是仅置位后 `exit(0)` 让进程结束）。

### P2-6 `manual_open_mana`「迁移或镜像」= 双源竞态
- **规格**：§2.1「将原挂在 `OverlayController` 里的 `manual_open_mana` 迁移（或镜像同步）至 `MatchService`」
- **代码**：当前唯一存储在 `OverlayController`（`manager.rs:42` 字段、`:138-147` 读写），命令 `set_manual_open_mana` 写它。
- **影响**：「镜像」意味着两处状态；snapshot 读 A、命令写 B 时会出现人工费用跳动/丢失。
- **修复**：spec 定死**单一所有者**（建议 `MatchService`），命令改为写 service，overlay 轮询从 service 读；`OverlayController` 里删除该字段（或明确保留只读镜像 + 同步时机）。

### P2-7 `dataMode` 默认 `live` 后的启动态与 Mock 控制台语义未定义
- **规格**：§4.2「`dataMode` 默认 `"live"`；当用户…点击模拟操作时切至 `"mock"`…提供一键切回实时」
- **代码**：`src/stores/matchStore.ts:82` 启动即用 `createMockMatchState()`，`OverlayApp` 首帧就渲染 mock 数据；Dashboard 的 Mock 控制台（`src/pages/MockConsolePanel.tsx`）依赖它。
- **影响**：默认 live 时若没有真实对局，overlay 首帧无数据 → 面板空白/布局塌陷；spec 未定义空态。切 mock/切回时是否清空 `matchState`、是否重置 `tricksPool` 也未定义。
- **修复**：spec 补「无对局空态」（隐藏面板或显示占位文案，走 i18n）与「模式切换时状态重置规则」。

### P2-8 `format_label NOT NULL` 与「后端不落本地化文案」冲突
- **规格**：§1.4「绝不推送硬编码中文/英文赛制名」；§2.2 落库 `matches`
- **代码**：`schema.sql:63` `format_label TEXT NOT NULL`。
- **修复**：明确该列改存 i18n key（列名保持不变，语义变更），或新增迁移把列改为 `format_key`；spec 与 `schema.sql` 注释同步。

---

## 3. P3（进编码时顺手处理）

| # | 问题 | 证据 | 建议 |
|---|---|---|---|
| P3-1 | 规格里的 `LogWatcher::poll_lines()` **不存在** | `log_parser/watcher.rs:58` 实际是 `PlayerLogWatcher::poll() -> io::Result<PollBatch>`；解析入口 `events.rs:108` `parse_line(&str) -> Option<LogEvent>` | spec 改用真实 API；`PollBatch.restarted` 正好可用于触发 `engine.reset()` |
| P3-2 | 阻塞 IO 放进 async 任务 | `poll()` 是同步 `File` 读 | 独立 std 线程 + channel，或 `tokio::task::spawn_blocking`；spec 写明线程模型 |
| P3-3 | `repo` 缺批量查询与 `upsert_match` | 只有 `get_card_by_arena_id`（`repo.rs:444`）、`resolve_base_arena_id`（`:103`） | spec 列出新增签名：`get_cards_by_arena_ids(&db, &[i64]) -> Vec<CardMeta>`、`upsert_match` |
| P3-4 | 未知 `arena_id` 的占位形态未定义 | §5.1 要求「降级占位」 | 定义占位 `CardMeta`（`name_en = "#{id}"` 等）或返回 `Option<CardMeta>` |
| P3-5 | `SNAPSHOT_VERSION` 常量未被使用 | `match_state.rs:21` | 事件载荷带 `snapshotVersion`，或删除该常量 |
| P3-6 | 节流/取消测试没有注入缝隙 | `MatchService` 若直连 `PlayerLogWatcher` 具体类型则无法单测 | spec 定义 `trait LogSource` 或允许注入 poll 闭包 |
| P3-7 | 批量水合会放大 `limitedRating` 反向合并问题 | `src/mock/mockData.ts:68` `base.limitedRating ?? fetched.limitedRating` | 3b 一并修复（见 GitHub issue #9），否则真实评分永远被 mock 假数据覆盖 |
| P3-8 | 规格未提 `grpId` vs `arenaId` 的既有语义混用 | `cards.arena_id` 实际存的是 `.mtga` 的 `GrpId`；`MatchState.my_initial_deck` 的 key 也是 grpId | spec 明确「`MatchLiveCardCount.arenaId` 实际传 grpId」，避免后续接 17Lands/Scryfall 时按真 arena_id 查不到 |

---

## 4. 已核对一致、无需改动的部分

- `format.rs:22-25` 的 `format_category` 取值（`limited`/`constructed`/`brawl`/`unknown`）与 §4.1 的类型完全一致。
- `alt_to_base` 表、`resolve_base_arena_id`、`upsert_alt_to_base_batch` 已存在，§2.3 的异画归一化有现成基础设施。
- `ImageCacheService::get_cached_only`（`image_cache.rs:201`）可支撑 §3.3「同步快路径只查本地缓存」。
- `matches.match_id` 已是主键，`ON CONFLICT(match_id)` 语法可用（只缺业务侧的 id 来源，见 P2-1）。
- `SIZE-002` 阈值是 650 行，spec 要求新文件 ≤ 550，不会触发（`ARCH-001`/`ARCH-002` 的边界写法也正确）。
- `log_parser::parse_line` 与 `PollBatch.lines` 足以把轮询结果喂给 `MatchEngine::feed`。

---

## 5. 请对方（spec 作者）裁决的问题

1. **P1-1** 选 A（新增 `take_completed_match()` + `match_id()`）还是 B（改 `feed` 返回结构）？
2. **P2-1** 无 `match_id` 时的策略：生成合成 id 落库，还是跳过落库？
3. **P2-3** 3b 用适配层映射到旧 `MatchOverlayState`（组件不改），还是同步改 4 个组件 props？
4. **P2-6** `manual_open_mana` 单一所有者定在 `MatchService` 是否同意？
5. **P2-8** `format_label` 列是「改存 key」还是「新增迁移 `format_key` 列」？
6. **P1-2** 的 `game_number`：加迁移还是 3b 丢弃？

---

## 一、审查反馈（本轮结论）

- [ ] **Go** —— 无 P1/P2，可进入 Phase 3b 编码
- [x] **Hold** —— 存在 **2 个 P1**（P1-1 完赛摘要取不出、P1-2 落库字段凑不齐）与 **8 个 P2**（见上表）

## 二、被审方回应与修订记录

（待 Gemini Neon 逐条答复后填写）
