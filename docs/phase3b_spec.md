# Phase 3b 工程设计、接口契约与验收规范（v2 · Round 2 修订版）

> **文档用途**：用于双 Agent 独立审查与对齐（已吸收 Round 1 全部 2 × P1、8 × P2、8 × P3 审查意见并对齐 `b5e70f8` 实际代码 API）。
> **前置基线**：`b5e70f8`（Phase 1–3a、Step 2 重构与 `arch_guard` 全部通过，`cargo test` 54 passed）。

---

## 1. Phase 3b 目标与架构边界

将 Phase 3a 已验证的纯逻辑引擎（`log_parser/` + `engine/`）安全、低抖动地接入 Tauri 运行时与 React 前端，完成“真实 `Player.log` → 实时悬浮窗 → 完赛落库”闭环。

### 强制架构约束（对齐 `tools/arch_rules.json`）
1. **保持 `engine/` 100% 纯逻辑（`ARCH-001`）**：`src-tauri/src/engine/**` 严禁引入 `tauri::`、`overlay::` 或 `Database`；仅允许在 `MatchEngine` 新增两个纯只读/消费方法（见 §2.1）。
2. **保持 `overlay/` 仅管窗口（`ARCH-002`）**：禁止把对局线程、日志解析或 `db::repo` 放进 `src-tauri/src/overlay/`；`manual_open_mana` 从 `OverlayController` 彻底迁出，单一归口至 `MatchService`。
3. **新增独立服务层与命令文件**：
   - `src-tauri/src/services/mod.rs` & `src-tauri/src/services/match_service.rs`（单文件 **≤ 550 行**，不触发 `SIZE-002`）
   - `src-tauri/src/commands/match_cmd.rs`（注册到 `commands/mod.rs` 与 `lib.rs`）
4. **术语与语言隔离（`I18N-001`）**：
   - **ID 语义**：MTGA 日志字段称 `grpId`，本地数据库与 Scryfall 主键称 `arenaId`；在 `MatchService` 边界经 `alt_to_base` 归一化后二者等价，跨 IPC 载荷统一使用 `arenaId`（或明确标注 `GrpIds`）。
   - **语言隔离**：Rust 推送的 `overlay:match_update` 仅携带 `arenaId`、`formatKey`（如 `constructed.traditional_bo3`）与数值，绝不推送本地化文案。

---

## 2. 后端设计：`MatchEngine` 最小扩展、`MatchService` 与 `MatchRecord` 组装箱

### 2.1 `MatchEngine` 最小公开扩展（解决 P1-1，不改动 `feed` 签名与 19 个回放测试）
在 `src-tauri/src/engine/match_state.rs` 中：
1. 在 `MatchEngine` 内部新增 `pending_completed_match: Option<CompletedMatch>`：每当 `emit_and_consume_completion()` 产出完赛摘要时同步暂存到 `self.pending_completed_match = Some(...)`（防止单轮 poll 内连续多帧 `feed()` 覆盖丢失）。
2. 暴露两个轻量方法：
   - `pub fn take_completed_match(&mut self) -> Option<CompletedMatch>`（取走并置 `None`）
   - `pub fn match_id(&self) -> Option<&str>`（返回 `self.current_match_id.as_deref()`）

### 2.2 全局状态与优雅退出（解决 P2 #5、P2 #6）
- 在 `src-tauri/src/state.rs` 的 `AppState` 中新增：
  - `pub match_service: Arc<MatchService>`（成为 `manual_open_mana` 的**唯一所有者**，彻底移除 `OverlayController` 中的 `manual_open_mana` 字段，消除双源竞态）。
  - `pub shutdown: Arc<AtomicBool>`（全局优雅退出信号）。
- **线程取消与窗口关闭**：
  - 将 `src-tauri/src/overlay/manager.rs` 的 `spawn_overlay_polling_loop` 裸 `loop {}` 改造为 `while !shutdown.load(Ordering::Relaxed)`（轮询步进 33ms，退出延迟 < 50ms）。
  - `MatchService` 使用独立后台 OS 线程（不占用 Tokio async worker），循环体同样检查 `while !shutdown.load(Ordering::Relaxed)`，每次调用 `PlayerLogWatcher::poll() -> io::Result<PollBatch>`（修正原稿错误方法名），逐行调用 `parse_line` 喂入 `MatchEngine`。
  - 在尚未引入系统托盘（Phase 6）前，监听 `dashboard` 窗口的 `WindowEvent::CloseRequested`：置 `shutdown.store(true, Ordering::SeqCst)` 并调用 `app.exit(0)`，杜绝隐藏 `overlay` 导致进程驻留锁死 `EBWebView`。
- **节流合并与测试注入缝隙**：
  - 轮询间隔 `250ms`；同一轮 `PollBatch` 内无论消费多少条 GRE 帧，仅在轮末发送 **最多 1 次** `overlay:match_update`。
  - `MatchService` 核心步进逻辑抽成可注入 `poll_fn` / `emit_fn` / `persist_fn` 的内部方法 `step_once(...)`，便于纯单元测试覆盖节流合并与取消退出。

### 2.3 `MatchRecord` 组装箱与 `matches` 表幂等落库（解决 P1-2、P2 #1、P2 #8）

**无 `match_id` 策略**：若 `engine.match_id()` 为 `None`（例如日志中途接管、缺失 Room 帧），**跳过落库并记录 `tracing::warn!`**，不生成合成 ID，防止重启重放污染战绩表。

**表结构策略**：保持 `src-tauri/src/db/schema.sql` v1 不做破坏性迁移：
- `format_label` 列直接存入 `CompletedMatch.format_key`（即 i18n key，如 `"constructed.traditional_bo3"`，Dashboard 读出时经 `t("format.<key>")` 渲染，保持后端零本地化文案）；
- `game_number` 仅在实时快照 `MatchLiveSnapshot.gameNumber` 中展示（用于 BO3 局数提示），3b 暂不落表。

**`MatchRecord` 逐列数据来源对照表（`db::repo::upsert_match(&db, &record)`）**：

| `matches` 列名 | 类型 / 约束 | 数据来源（`MatchService` 组装） |
| :--- | :--- | :--- |
| `match_id` | `TEXT PRIMARY KEY` | `engine.match_id()`（为 `None` 时跳过落库） |
| `event_name` | `TEXT NOT NULL` | `completed.event_name` |
| `format_category` | `TEXT NOT NULL` | `completed.format_category` |
| `format_label` | `TEXT NOT NULL` | `completed.format_key`（存 i18n key，非本地化文案） |
| `set_code` | `TEXT` | `(!completed.set_code.is_empty()).then_some(completed.set_code)` |
| `deck_id` | `TEXT` | `None`（3b 暂不强绑定外部 deck_id） |
| `deck_name` | `TEXT` | `None` |
| `deck_colors` | `TEXT` | 从 `my_initial_deck` 查 `cards.colors` 聚合去重排序（如 `"UB"`） |
| `opp_name` | `TEXT` | `(!completed.opponent_name.is_empty()).then_some(completed.opponent_name)` |
| `opp_colors` | `TEXT` | 从 `opponent_played_cards` 查 `cards.colors` 聚合去重排序 |
| `result` | `TEXT NOT NULL` | `completed.result`（`"win"` / `"loss"` / `"draw"`） |
| `on_play` | `INTEGER` | `completed.on_play.map(i32::from)` |
| `turns` | `INTEGER` | `completed.turns` |
| `duration_sec` | `INTEGER` | `MatchService` 记录的本局首帧 `Instant` 至完赛的秒数 |
| `deck_json` | `TEXT NOT NULL` | JSON：`{ "initial": my_initial_deck, "sideboard": my_sideboard, "commander": my_commander_grp_ids }` |
| `opp_cards_json` | `TEXT NOT NULL` | JSON：`opponent_played_cards` 数组序列化 |
| `played_at` | `INTEGER NOT NULL` | `chrono::Utc::now().timestamp()` |

**幂等 SQL**：`INSERT INTO matches (...) VALUES (...) ON CONFLICT(match_id) DO UPDATE SET result = excluded.result, turns = excluded.turns, duration_sec = excluded.duration_sec, opp_cards_json = excluded.opp_cards_json, played_at = excluded.played_at`。落库失败仅记 `tracing::warn!`，不中断线程。

### 2.4 「同名不同印制」牌库余量兜底
`MatchService` 构建 `playerDeck` 余量时：先经 `db::repo::resolve_base_arena_id` 归一化异画 `grpId`；若仍有扣减未命中 `my_initial_deck`，按 `cards.name_en`（小写）回退匹配己方初始牌表中的同名卡，保持 `engine/` 零 DB 依赖。

---

## 3. 批量水合接口：`lookup_cards_batch`（防并发风暴）

### 3.1 新增 DB 与 Command 契约
- `db/repo.rs` 新增：`pub fn get_cards_batch(db: &Database, arena_ids: &[i64]) -> Result<HashMap<i64, CardRecord>, AppError>`（使用参数化 `IN (?, ?, ...)` 一次查完）。
- `commands/sync.rs`（或 `commands/match_cmd.rs`）新增：
```rust
#[tauri::command]
pub async fn lookup_cards_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    arena_ids: Vec<i64>,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
) -> Result<Vec<CardMeta>, AppError>
```

### 3.2 两阶段零阻塞水合与占位契约
1. **同步快路径（`tokio::task::spawn_blocking` 执行 SQLite + 磁盘只读检查）**：
   - 去重 `arena_ids`；若超过 `250` 个返回 `AppError::invalid_input`。
   - 经 `alt_to_base` 归一化后一次调用 `repo::get_cards_batch`，结合 `ImageCacheService::get_cached_only` 填入已有本地图片路径并立即返回。
   - **未知 `arena_id` 占位形态**：若本地库未命中，返回合法占位 `CardMeta`（`arenaId: id`, `setCode: ""`, `nameEn: format!("Card #{id}")`, `nameZh: None`, `manaCost: ""`, `cmc: 0.0`, `colors: []`, `types: []`, `rarity: "common"`, `localArtCropPath: null`, `frontImgLang: preferred_lang`），同时将其入队后台补查。
2. **后台受控补图（当 `fetch_images != Some(false)`）**：
   - 缺失卡图或未知卡入队有界并发队列（并发上限 `3`，复用既有 `mtgch.com` / Scryfall 限流器），每批完成后广播 `cards:images_hydrated`（载荷 `Vec<CardMeta>`）。

---

## 4. 实时对局推送载荷与前端单向适配层（解决 P2 #2、#3、#4、#7）

### 4.1 后端推送事件 `overlay:match_update` 载荷（`MatchLiveSnapshot`）
```ts
export interface MatchLiveCardCount {
  arenaId: number;          // 已归一化后的基础 arenaId
  initialCount: number;
  remainingCount: number;
  drawProbability: number;  // 0.0 ~ 1.0（直接对应 hypergeom_at_least_one(library, remaining, draws=1)）
}

export interface MatchLiveSnapshot {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  formatKey: string;        // 如 "constructed.traditional_bo3"
  setCode: string | null;
  gameNumber: number;
  turnNumber: number;
  onPlay: boolean | null;
  opponentName: string;
  playerLibraryCount: number;
  playerLandsRemaining: number;
  playerDeck: MatchLiveCardCount[];
  opponentPlayed: MatchLiveCardCount[];
  opponentHandCount: number;
  opponentRevealedHandGrpIds: number[];   // 来源：state.opponent_cards 中 zone == "revealed_hand" 的 grp_id
  opponentOpenManaTotal: number;
  opponentOpenManaLandGrpIds: number[];   // 来源：state.opponent_open_mana_grp_ids（地牌 grpId 列表）
  manualOpenMana: ManualOpenManaPayload;  // 来源：MatchService 持有的手动覆盖态
  lastResult: "win" | "loss" | "";
}
```
> **概率契约说明**：`drawProbability` 统一为 `0.0 ~ 1.0`（默认 `draws = 1`），前端 `PlayerDeckPanel` 显示层负责格式化为百分比（`Math.round(p * 1000) / 10 + "%"`），与现有 `probability.rs:8` 零偏差。

### 4.2 前端纯适配层（不修改 4 个既有悬浮窗面板 Props）
新增 `src/lib/matchAdapter.ts`：`adaptLiveSnapshotToOverlayState(snapshot, cardCache, t) -> MatchOverlayState`：
- `formatLabel` ← `t(\`format.\${snapshot.formatKey}\`, { defaultValue: snapshot.formatKey })`；
- `opponentHandSlots` ← 先按 `opponentRevealedHandGrpIds` 生成已知明牌槽位，剩余 `max(0, opponentHandCount - revealed.length)` 个补齐为隐藏手牌槽位；
- `opponentOpenMana` ← 若 `manualOpenMana.enabled` 为真则直接使用手动值，否则用 `opponentOpenManaTotal` + 从 `cardCache` 查 `opponentOpenManaLandGrpIds` 推算 `availableColors`；
- `opponentThreats: []`、`limitedTricks: []`、`recentBombAlert: null`（留给 Phase 4 威胁与互动引擎填充）。

### 4.3 `matchStore.ts` 双模式隔离与空态定义（解决 P2 #7 & P3 合并覆盖）
- `dataMode: "live" | "mock"`（默认 `"live"`）；`liveSnapshot` 与 `mockState` **独立字段存储，互不污染**，Mock 控制台切换时只改 `dataMode`，切回 `"live"` 立刻恢复最新真实对局。
- **无对局空态**：当 `dataMode === "live"` 且 `liveSnapshot.inMatch === false` 时，若用户手动打开了 `overlay` 预览，悬浮窗仅展示一条极简磨砂空态胶囊（`等待 MTGA 对局开始...`），不渲染空白的牌库/对手面板。
- **卡面缓存合并保护**：前端 `cardCache` 合并 `lookup_cards_batch` / `cards:images_hydrated` 返回数据时，**若新对象 `limitedRating` 为 `undefined`，保留缓存中已有的 `limitedRating`**（避免覆盖 Mock 或未来 Phase 4 的评分数据）。
- **补齐 `format.*` i18n 词条**：全量覆盖 `src-tauri/src/engine/format.rs` 的所有 `format_key` 到 `src/i18n/zh.json` 与 `src/i18n/en.json`。

---

## 5. 测试与验收门禁

1. **Rust 新增单测 / 集成测试**：
   - `MatchEngine::take_completed_match()` + `match_id()` 消费一次后归 `None`（19 个既有回放用例保持全绿）；
   - `repo::upsert_match` 幂等落库测试 & `repo::get_cards_batch` 批量查询测试；
   - `lookup_cards_batch` 去重、未知 ID 占位与 `> 250` 越界校验测试；
   - `MatchService::step_once` 节流合并（多帧只发 1 次）与 `shutdown` 取消退出测试。
2. **全局体检与构建**：`pnpm.cmd run check:all`（0 FAIL，无新增 DEBT）+ `pnpm.cmd run build` + `cargo test -- --nocapture`。
3. **实机验证**：1 局完整 MTGA 对局（人机或匹配）余量与抽牌率零漂移、`matches` 表落库 1 条、关闭 `dashboard` 后 `mtga-tracker.exe` 彻底退出无残留。