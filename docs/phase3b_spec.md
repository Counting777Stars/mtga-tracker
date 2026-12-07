# Phase 3b 工程设计、接口契约与验收规范（v4 · 终审放行版）

> **文档用途**：用于双 Agent 最终签字放行与 Phase 3b 编码执行（已完整吸收 Round 1 + Round 2 + Round 3 全部 P1、P2 与 P3 意见并逐行对齐 `b5e70f8`）。
> **前置基线**：`b5e70f8`（Phase 1–3a、Step 2 重构与 `arch_guard` 全部通过，`cargo test` 54 passed）。

---

## 1. Phase 3b 目标与架构边界

将 Phase 3a 已验证的纯逻辑引擎（`log_parser/` + `engine/`）安全、低抖动地接入 Tauri 运行时与 React 前端，完成“真实 `Player.log` → 实时悬浮窗 → 完赛落库”闭环。

### 强制架构与行数预算约束（对齐 `tools/arch_rules.json`）
1. **保持 `engine/` 100% 纯逻辑（`ARCH-001`）**：`src-tauri/src/engine/**` 严禁引入 `tauri::`、`overlay::` 或 `Database`。
2. **保持 `overlay/` 仅管窗口（`ARCH-002`）**：禁止把对局线程、日志解析或 `db::repo` 放进 `src-tauri/src/overlay/`；`manual_open_mana` 从 `OverlayController` 彻底迁出，唯一归口至 `MatchService`；`commands/overlay.rs` 中的 `set_manual_open_mana` 同步改写为操作 `state.match_service`（或迁入 `commands/match_cmd.rs`）。
3. **既有封顶文件的严格行数预算（解决 `SIZE-002`）**：
   - `src-tauri/src/overlay/manager.rs`（当前 897 / 封顶 910）：**将 33ms 轮询循环体抽到新文件 `src-tauri/src/overlay/poll_loop.rs`**，`manager.rs` 仅保留转发函数，净减约 40 行（严禁突破 910）。
   - `src-tauri/src/engine/match_state.rs`（当前 949 / 封顶 960，余量 +11）：本次净增严格控制在 **≤ 8 行**；若实测接近或超过 960，立即将 `CompletedMatch` 拆至 `src-tauri/src/engine/completed.rs` 并 `pub use` 保持路径不变。
   - 新增文件 `src-tauri/src/services/match_service.rs` 控制在 **≤ 550 行**、`src-tauri/src/commands/match_cmd.rs` 控制在 **≤ 250 行**。
4. **术语与语言隔离（`I18N-001`）**：
   - MTGA 日志字段称 `grpId`，本地 DB 与 Scryfall 主键称 `arenaId`；在 `MatchService` 边界经 `alt_to_base` 归一化后二者等价。
   - Rust 推送的 `overlay:match_update` 仅携带 `arenaId`、`formatKey` 与数值，绝不推送本地化文案；`src-tauri/src/engine/format.rs:121` 的 `"format.unknown"` 统一改为 `"unknown"`，与其余 26 个无前缀 key 保持一致。

---

## 2. 后端设计：`MatchEngine` 最小扩展、`MatchService` 与 `MatchRecord` 组装箱

### 2.1 `MatchEngine` 最小公开扩展（不改动 `feed` 签名与 19 个回放测试）
在 `src-tauri/src/engine/match_state.rs` 中：
1. **`CompletedMatch` 新增 `pub match_id: Option<String>`**：在 `build_completed_summary()`（`:589`，此时 `self.current_match_id` 尚未清空）内直接填入 `match_id: self.current_match_id.clone()`。
2. **`MatchEngine` 新增 `pending_completed: Vec<CompletedMatch>`**（队列防同批多局覆盖丢失，在 `MatchEngine::new()` 初始化为空，因此 `reset()` 自动清空）：在 `emit_and_consume_completion()` 清空 `self.state.completed_match` 前将摘要 `push` 入队。
3. 暴露两个单行访问器：
   - `pub fn drain_completed_matches(&mut self) -> Vec<CompletedMatch> { std::mem::take(&mut self.pending_completed) }`
   - `pub fn match_id(&self) -> Option<&str> { self.current_match_id.as_deref() }`（仅用于实时快照）。

### 2.2 全局状态、单实例保护与优雅退出
- 在 `src-tauri/src/state.rs` 的 `AppState` 中新增：
  - `pub match_service: Arc<MatchService>`（构造时直接注入 `AppHandle`，成为 `manual_open_mana` 唯一所有者；调用 `set_manual_open_mana` 后立即触发 1 帧更新广播）。
  - `pub shutdown: Arc<AtomicBool>`（单写者：仅在窗口关闭回调写 `Ordering::Release`，后台线程循环读 `Ordering::Acquire`）。
- **单实例 + 关窗退出配套**：
  - 恢复接入 `tauri-plugin-single-instance`（双开时唤醒并聚焦已有 `dashboard` 窗口，杜绝重复启动抢占 `EBWebView`）。
  - 在尚未引入系统托盘（Phase 6）前，监听 `dashboard` 窗口 `WindowEvent::CloseRequested`：执行 `shutdown.store(true, Ordering::Release)` 并调用 `app.exit(0)`。
  - `src-tauri/src/overlay/poll_loop.rs` 承接 33ms 轮询循环，条件为 `while !shutdown.load(Ordering::Acquire)`。
- **后台尾追、`restarted` 重置与节流广播（解决 P2-R3-1 & P3-1/P3-2/P3-9）**：
  - `MatchService` 运行在独立后台 OS 线程，条件为 `while !shutdown.load(Ordering::Acquire)`，每 `250ms` 调用 `PlayerLogWatcher::poll() -> io::Result<PollBatch>`。
  - **强制消费 `batch.restarted`**：在 `step_once` 开头，若 `batch.restarted == true`：
    1. 执行 `engine.reset()`（自动清空 `pending_completed`、`zones`/`objects`/`lineage`/`pending_connect_deck`）；
    2. 重置 `manual_open_mana` 回到自动默认态（`enabled: false`）、清空 `match_started_at = None` 与 `last_emitted_snapshot = None`；
    3. 若此前处于 `inMatch == true`，确保轮末广播 1 帧 `inMatch: false` 快照让前端切回空态。
  - **消费 `batch.dropped_lines`**：若 `batch.dropped_lines > 0`，记录一次 `tracing::warn!(dropped = batch.dropped_lines, "oversized log lines dropped")`。
  - **变化检测与广播目标**：单轮 `PollBatch` 无论消费多少条 GRE 帧，仅在轮末最多发送 **1 次** `overlay:match_update`；使用 **`app.emit("overlay:match_update", &snapshot)`** 广播至两窗口（包含 `inMatch: true -> false` 的切换帧，确保前端空态可靠触发）。
  - 核心步进抽为可注入 `poll_fn` / `emit_fn` / `persist_fn` 的 `step_once(...)`，便于纯离线单测。

### 2.3 `MatchRecord` 组装箱与 `matches` 表幂等落库

- **无 `match_id` 策略**：若 `completed.match_id` 为 `None`，**跳过落库并记 `tracing::warn!`**，不造合成 ID。
- **表结构与和棋策略**：保持 `schema.sql` v1 不迁表；`format_label` 列直接存 `completed.format_key`（i18n key）；`game_number` 仅在实时快照展示、3b 不落表；**3b 不落和棋记录**（当前引擎仅产出 `"win"`/`"loss"`，和棋归属独立 issue #7）。

**`MatchRecord` 逐列数据来源对照表（`db::repo::upsert_match(&db, &record)`）**：

| `matches` 列名 | 类型 / 约束 | 数据来源（`MatchService` 组装） |
| :--- | :--- | :--- |
| `match_id` | `TEXT PRIMARY KEY` | `completed.match_id`（`None` 时跳过落库） |
| `event_name` | `TEXT NOT NULL` | `completed.event_name` |
| `format_category` | `TEXT NOT NULL` | `completed.format_category` |
| `format_label` | `TEXT NOT NULL` | `completed.format_key`（存 i18n key，非本地化文案） |
| `set_code` | `TEXT` | `(!completed.set_code.is_empty()).then_some(completed.set_code)` |
| `deck_id` / `deck_name` | `TEXT` | `None` |
| `deck_colors` | `TEXT` | 从 `my_initial_deck` 查 `StoredCardRow.colors`：解析 JSON 数组（无效 JSON 忽略）→ 去重 → 按 `W,U,B,R,G` 固定序拼接 |
| `opp_name` | `TEXT` | `(!completed.opponent_name.is_empty()).then_some(completed.opponent_name)` |
| `opp_colors` | `TEXT` | 从 `opponent_played_cards` 同规则解析 `colors` JSON → 去重 → `W,U,B,R,G` 排序拼接 |
| `result` | `TEXT NOT NULL` | `completed.result`（`"win"` / `"loss"`） |
| `on_play` | `INTEGER` | `completed.on_play.map(i32::from)` |
| `turns` | `INTEGER` | `completed.turns` |
| `duration_sec` | `INTEGER` | 本进程观测到的本局首帧 `Instant` 至完赛秒数（中途接管时仅为本进程观测时长） |
| `deck_json` | `TEXT NOT NULL` | JSON：`{ "initial": my_initial_deck, "sideboard": my_sideboard, "commander": my_commander_grp_ids }` |
| `opp_cards_json` | `TEXT NOT NULL` | JSON：`opponent_played_cards` 数组序列化 |
| `played_at` | `INTEGER NOT NULL` | `chrono::Utc::now().timestamp()`（冲突更新时**不覆盖**已有 `played_at`） |

**幂等 SQL**：`INSERT INTO matches (...) VALUES (...) ON CONFLICT(match_id) DO UPDATE SET result = excluded.result, turns = excluded.turns, duration_sec = excluded.duration_sec, opp_cards_json = excluded.opp_cards_json`。落库失败仅记 `tracing::warn!`，不中断线程。

### 2.4 `playerLandsRemaining` 与「同名不同印制」余量兜底
- `MatchService` 构建 `playerDeck` 余量时：先经 `db::repo::resolve_base_arena_id` 归一化异画 `grpId`；若仍有扣减未命中 `my_initial_deck`，按 `StoredCardRow.name_en`（小写）回退匹配己方初始牌表同名卡。
- **`playerLandsRemaining` 计算**：在 `MatchService` 内遍历已计算好的 `remaining_deck`，查 `StoredCardRow.types`（解析 JSON 数组，不区分大小写判断含 `"land"`），累加对应剩余张数。

---

## 3. 批量水合接口：`lookup_cards_batch`（统一 `CardLookupItem` 载荷）

### 3.1 新增 DB、Command 与统一事件载荷
- `db/repo.rs` 新增：`pub fn get_cards_batch(db: &Database, arena_ids: &[i64]) -> Result<HashMap<i64, StoredCardRow>, AppError>`，并复用或抽出公共 `row_to_card_meta(...)` 转换 helper。
- Rust 结构体与 TS 镜像类型（`src/types/tracker.ts` 同步新增 `CardLookupItem`）：
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardLookupItem {
    pub arena_id: i64,
    pub card: Option<CardMeta>, // 本地未命中时为 None，由前端适配层生成轻量展示占位
}

#[tauri::command]
pub async fn lookup_cards_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    arena_ids: Vec<i64>,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
) -> Result<Vec<CardLookupItem>, AppError>
```
- **统一事件载荷（解决 P3-7）**：同步返回与后台补图事件 `cards:images_hydrated` **统一使用 `Vec<CardLookupItem>`**（经 `app.emit("cards:images_hydrated", ...)` 广播），前端只需维护一套合并逻辑。

### 3.2 两阶段零阻塞水合策略
1. **同步快路径（`tokio::task::spawn_blocking`）**：去重 `arena_ids`（超过 `250` 返回 `AppError::invalid_input`）→ `alt_to_base` 归一化 → `repo::get_cards_batch` + `ImageCacheService::get_cached_only` 立即返回；未命中返回 `card: None` 并入队补查。
2. **后台受控补图（当 `fetch_images != Some(false)`）**：有界并发队列（上限 `3`），每批完成后通过 `app.emit("cards:images_hydrated", items)` 推送 `Vec<CardLookupItem>`。

---

## 4. 实时对局推送载荷与前端单向适配层

### 4.1 后端推送事件 `overlay:match_update` 载荷（Rust 端强制 `#[serde(rename_all = "camelCase")]`）
```ts
export interface MatchLiveCardCount {
  arenaId: number;          // 归一化后的基础 arenaId
  initialCount: number;
  remainingCount: number;
  drawProbability: number;  // 0.0 ~ 1.0；playerDeck 走 hypergeom(draws=1)，opponentPlayed 固定 0.0
}

export interface MatchLiveSnapshot {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  formatKey: string;        // 无前缀 key（如 "constructed.traditional_bo3" / "unknown"）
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
  opponentRevealedHandGrpIds: number[];   // 来源：state.opponent_cards 中 zone == "revealed_hand"
  opponentOpenManaTotal: number;
  opponentOpenManaLandGrpIds: number[];   // 来源：state.opponent_open_mana_grp_ids
  manualOpenMana: ManualOpenManaPayload;  // 来源：MatchService 唯一持有
  lastResult: "win" | "loss" | "";
}
```

### 4.2 前端纯适配层（`src/lib/matchAdapter.ts`，4 个既有面板零改动）
- `formatLabel`：防御性归一化 `const key = snapshot.formatKey.replace(/^format\./, "").trim() || "unknown";`，再调用 `t(\`format.\${key}\`, { defaultValue: key })`；
- `cardCache` 未命中（`card === null`）时由适配层构造前端轻量占位 `CardMeta`（显示 `Card #${arenaId}` + 无图径向渐变底纹）；
- `opponentHandSlots`：明牌优先映射，剩余 `max(0, opponentHandCount - revealed.length)` 个隐藏手牌槽位使用负数合成 `instanceId`（`-1 - index`）；
- `opponentOpenMana`：`manualOpenMana.enabled` 优先，否则按 `opponentOpenManaLandGrpIds` 查 `cardCache` 推算 `availableColors`；
- `opponentThreats: []`、`limitedTricks: []`、`recentBombAlert: null`（留给 Phase 4）。

### 4.3 `matchStore.ts` 派生 `matchState`、事件监听与完整 27 个嵌套 `format.*` i18n（解决 P2-R3-2）
- **派生只读 `matchState`**：`matchStore` 保留既有字段 `matchState: MatchOverlayState` 作为只读派生字段（4 个面板组件 **0 行改动**）；内部维护 `dataMode: "live" | "mock"`（默认 `"live"`）、`liveSnapshot`、`mockState`、`cardCache`，每次变更统一重算 `matchState`。
- **事件监听**：`src/lib/tauri.ts` 新增 `onMatchUpdate` 与 `onCardsImagesHydrated`，在 `OverlayApp` 与 `DashboardApp` 注册并在卸载时 `unlisten()`。
- **空态文案**：`dataMode === "live"` 且 `inMatch === false` 时，手动打开 `overlay` 展示磨砂空态胶囊，走 i18n key **`overlay.waitingForMatch`**。
- **卡面缓存合并保护**：`cardCache` 合并 `CardLookupItem` 时，仅当 `item.card !== null` 更新，且若新对象 `limitedRating` 为 `undefined` 则保留缓存中已有 `limitedRating`。
- **`zh.json` / `en.json` 必须使用嵌套对象结构**（适配 i18next 默认 `keySeparator: "."`），完整覆盖以下 **27 个 key**：
  - `format.brawl`: `historic`, `standard`, `generic`
  - `format.limited`: `premier_draft`, `quick_draft`, `traditional_draft`, `pick_two`, `traditional_sealed`, `arena_direct`, `contender_draft`, `cube_draft`, `cube_sealed`, `sealed`, `bot_draft`, `jump_in`
  - `format.constructed`: `timeless`, `explorer`, `pioneer`, `historic`, `alchemy`, `ai_bot`, `direct`, `midweek`, `traditional_bo3`, `ladder`, `play`
  - `format.unknown`

---

## 5. 测试与验收门禁

1. **Rust 新增单测 / 集成测试**：
   - 完赛后 `drain_completed_matches()` 返回含 `match_id == Some(原始 matchId)` 的记录，第二次调用返回空（19 个既有回放用例全绿）；
   - `batch.restarted == true` 触发 `engine.reset()` + `manual_open_mana` 复位 + 推送 `inMatch: false` 单测；
   - `repo::upsert_match` 幂等落库（验证冲突时不覆盖原 `played_at`）& `repo::get_cards_batch` 批量查询；
   - `lookup_cards_batch` 去重、未知 ID 返回 `card: None` 与 `> 250` 越界校验；
   - `MatchService::step_once` 节流合并（多帧只发 1 次）与 `shutdown` 取消退出测试。
2. **前端 i18n 完整性测试/校验**：遍历 `format.rs` 全部 27 个 key，断言 `zh.json` 与 `en.json` 均能解析出非 key 的嵌套文案。
3. **全局体检与构建**：`pnpm.cmd run check:all`（**0 FAIL、无新增 DEBT，`manager.rs` 净减行且 `match_state.rs <= 960`**）+ `pnpm.cmd run build` + `cargo test -- --nocapture`。
4. **实机验证**：1 局完整 MTGA 对局余量与抽牌率零漂移、`matches` 表落库 1 条、关闭 `dashboard` 后 `mtga-tracker.exe` 彻底退出无残留、二次启动自动唤醒已有窗口。