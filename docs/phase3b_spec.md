# Phase 3b 工程设计、接口契约与验收规范（v3 · Round 3 收敛版）

> **文档用途**：用于双 Agent 独立审查与最终签字放行（已完整吸收 Round 1 + Round 2 全部 P1、P2 与 P3 意见并逐行对齐 `b5e70f8`）。
> **前置基线**：`b5e70f8`（Phase 1–3a、Step 2 重构与 `arch_guard` 全部通过，`cargo test` 54 passed）。

---

## 1. Phase 3b 目标与架构边界

将 Phase 3a 已验证的纯逻辑引擎（`log_parser/` + `engine/`）安全、低抖动地接入 Tauri 运行时与 React 前端，完成“真实 `Player.log` → 实时悬浮窗 → 完赛落库”闭环。

### 强制架构与行数预算约束（对齐 `tools/arch_rules.json`）
1. **保持 `engine/` 100% 纯逻辑（`ARCH-001`）**：`src-tauri/src/engine/**` 严禁引入 `tauri::`、`overlay::` 或 `Database`。
2. **保持 `overlay/` 仅管窗口（`ARCH-002`）**：禁止把对局线程、日志解析或 `db::repo` 放进 `src-tauri/src/overlay/`；`manual_open_mana` 从 `OverlayController` 彻底迁出，唯一归口至 `MatchService`。
3. **既有封顶文件的严格行数预算（解决 `SIZE-002`）**：
   - `src-tauri/src/overlay/manager.rs`（当前 897 / 封顶 910）：**将 33ms 轮询循环体抽到新文件 `src-tauri/src/overlay/poll_loop.rs`**，`manager.rs` 仅保留转发函数，净减约 40 行（严禁突破 910）。
   - `src-tauri/src/engine/match_state.rs`（当前 949 / 封顶 960，余量 +11）：本次净增严格控制在 **≤ 8 行**；若实测接近或超过 960，立即将 `CompletedMatch` 拆至 `src-tauri/src/engine/completed.rs` 并 `pub use` 保持路径不变。
   - 新增文件 `src-tauri/src/services/match_service.rs` 控制在 **≤ 550 行**、`src-tauri/src/commands/match_cmd.rs` 控制在 **≤ 250 行**。
4. **术语与语言隔离（`I18N-001`）**：
   - MTGA 日志字段称 `grpId`，本地 DB 与 Scryfall 主键称 `arenaId`；在 `MatchService` 边界经 `alt_to_base` 归一化后二者等价。
   - Rust 推送的 `overlay:match_update` 仅携带 `arenaId`、`formatKey` 与数值，绝不推送本地化文案。

---

## 2. 后端设计：`MatchEngine` 最小扩展、`MatchService` 与 `MatchRecord` 组装箱

### 2.1 `MatchEngine` 最小公开扩展（解决 P1-R2-1 & P3-10，不改动 `feed` 签名与 19 个回放测试）
在 `src-tauri/src/engine/match_state.rs` 中：
1. **`CompletedMatch` 新增 `pub match_id: Option<String>`**：在 `build_completed_summary()`（`:589`，**此时 `self.current_match_id` 尚未被清空**）内直接填入 `match_id: self.current_match_id.clone()`。
2. **`MatchEngine` 新增 `pending_completed_match: Option<CompletedMatch>`**：在 `MatchEngine::new()` 初始化为 `None`（因此 `reset()` 自动清空）；在 `emit_and_consume_completion()` 清空 `self.state.completed_match` 前将摘要暂存至 `self.pending_completed_match`。
3. 暴露两个单行访问器：
   - `pub fn take_completed_match(&mut self) -> Option<CompletedMatch> { self.pending_completed_match.take() }`
   - `pub fn match_id(&self) -> Option<&str> { self.current_match_id.as_deref() }`（仅用于实时快照，不用于完赛落库）。

### 2.2 全局状态与优雅退出（解决 P2-R2-1 & P3-11）
- 在 `src-tauri/src/state.rs` 的 `AppState` 中新增：
  - `pub match_service: Arc<MatchService>`（`manual_open_mana` 的**唯一所有者**，彻底删除 `OverlayController` 内的该字段）。
  - `pub shutdown: Arc<AtomicBool>`（单写者：仅在窗口关闭回调写入 `Ordering::Release`，后台线程循环读取 `Ordering::Acquire`）。
- **线程取消与窗口关闭**：
  - `src-tauri/src/overlay/poll_loop.rs` 承接 33ms 轮询循环，循环条件为 `while !shutdown.load(Ordering::Acquire)`。
  - `MatchService` 使用独立后台 OS 线程（不占用 Tokio async worker），循环条件为 `while !shutdown.load(Ordering::Acquire)`，每 `250ms` 调用 `PlayerLogWatcher::poll() -> io::Result<PollBatch>`，逐行 `parse_line` 喂入 `MatchEngine`。
  - 在尚未引入系统托盘（Phase 6）前，监听 `dashboard` 窗口 `WindowEvent::CloseRequested`：执行 `shutdown.store(true, Ordering::Release)` 并调用 `app.exit(0)`。
- **节流合并与测试缝隙**：
  - 单轮 `PollBatch` 无论消费多少条 GRE 帧，仅在轮末最多发送 **1 次** `overlay:match_update`。
  - 核心步进抽为可注入 `poll_fn` / `emit_fn` / `persist_fn` 的 `step_once(...)`，支持纯离线单测。

### 2.3 `MatchRecord` 组装箱与 `matches` 表幂等落库（解决 P1-2、P3-2、P3-3、P3-4、P3-9）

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
| `deck_id` | `TEXT` | `None` |
| `deck_name` | `TEXT` | `None` |
| `deck_colors` | `TEXT` | 从 `my_initial_deck` 查 `StoredCardRow.colors`：解析 JSON 数组（无效 JSON 忽略）→ 去重 → 按 `W,U,B,R,G` 固定序拼接（如 `"UB"`） |
| `opp_name` | `TEXT` | `(!completed.opponent_name.is_empty()).then_some(completed.opponent_name)` |
| `opp_colors` | `TEXT` | 从 `opponent_played_cards` 同规则解析 `colors` JSON → 去重 → `W,U,B,R,G` 排序拼接 |
| `result` | `TEXT NOT NULL` | `completed.result`（`"win"` / `"loss"`） |
| `on_play` | `INTEGER` | `completed.on_play.map(i32::from)` |
| `turns` | `INTEGER` | `completed.turns` |
| `duration_sec` | `INTEGER` | 本进程观测到的本局首帧 `Instant` 至完赛秒数（注明：中途接管时仅为本进程观测时长） |
| `deck_json` | `TEXT NOT NULL` | JSON：`{ "initial": my_initial_deck, "sideboard": my_sideboard, "commander": my_commander_grp_ids }` |
| `opp_cards_json` | `TEXT NOT NULL` | JSON：`opponent_played_cards` 数组序列化 |
| `played_at` | `INTEGER NOT NULL` | `chrono::Utc::now().timestamp()`（冲突更新时**不覆盖**已有 `played_at`） |

**幂等 SQL**：`INSERT INTO matches (...) VALUES (...) ON CONFLICT(match_id) DO UPDATE SET result = excluded.result, turns = excluded.turns, duration_sec = excluded.duration_sec, opp_cards_json = excluded.opp_cards_json`（冲突时保留原 `played_at`）。落库失败仅记 `tracing::warn!`，不中断线程。

### 2.4 「同名不同印制」牌库余量兜底
`MatchService` 构建 `playerDeck` 余量时：先经 `db::repo::resolve_base_arena_id` 归一化异画 `grpId`；若仍有扣减未命中 `my_initial_deck`，按 `StoredCardRow.name_en`（小写）回退匹配己方初始牌表中的同名卡，保持 `engine/` 零 DB 依赖。

---

## 3. 批量水合接口：`lookup_cards_batch`（解决 P2-R2-3 & P3-1）

### 3.1 新增 DB 与 Command 契约
- `db/repo.rs` 新增：`pub fn get_cards_batch(db: &Database, arena_ids: &[i64]) -> Result<HashMap<i64, StoredCardRow>, AppError>`（参数化 `IN (?, ?, ...)` 一次查完），并复用或抽出公共 `row_to_card_meta(row: &StoredCardRow, ...)` 转换 helper。
- 新增 DTO（强制 `#[serde(rename_all = "camelCase")]`）：
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardLookupItem {
    pub arena_id: i64,
    pub card: Option<CardMeta>, // 本地未命中时为 None，由前端生成轻量展示占位，后端不捏造假 CardMeta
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

### 3.2 两阶段零阻塞水合策略
1. **同步快路径（`tokio::task::spawn_blocking` 执行 SQLite + 磁盘只读检查）**：
   - 去重 `arena_ids`；若超过 `250` 个返回 `AppError::invalid_input`。
   - 经 `alt_to_base` 归一化后一次调用 `repo::get_cards_batch`，结合 `ImageCacheService::get_cached_only` 填入已有本地图片路径并立即返回；未命中的 ID 返回 `CardLookupItem { arena_id, card: None }` 并入队后台补查。
2. **后台受控补图（当 `fetch_images != Some(false)`）**：
   - 缺失卡图或未知卡入队有界并发队列（并发上限 `3`，复用既有 `mtgch.com` / Scryfall 限流器），每批完成后广播 `cards:images_hydrated`（载荷 `Vec<CardMeta>`）。

---

## 4. 实时对局推送载荷与前端单向适配层（解决 P2-R2-2 & P3-5 ~ P3-8）

### 4.1 后端推送事件 `overlay:match_update` 载荷（Rust 端强制 `#[serde(rename_all = "camelCase")]`）
```ts
export interface MatchLiveCardCount {
  arenaId: number;          // 已归一化后的基础 arenaId
  initialCount: number;
  remainingCount: number;
  drawProbability: number;  // 0.0 ~ 1.0（hypergeom_at_least_one(library, remaining, draws=1)）
}

export interface MatchLiveSnapshot {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  formatKey: string;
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
- `adaptLiveSnapshotToOverlayState(snapshot, cardCache, t) -> MatchOverlayState`：
  - `formatLabel` ← `t(\`format.\${snapshot.formatKey}\`, { defaultValue: snapshot.formatKey })`；
  - `cardCache` 未命中（即 `card === null`）时，由适配层构造前端轻量占位 `CardMeta`（显示 `Card #${arenaId}` + 无图径向渐变底纹）；
  - `opponentHandSlots` ← 明牌优先映射，剩余 `max(0, opponentHandCount - revealed.length)` 个隐藏手牌槽位使用**负数合成 `instanceId`**（`-1 - index`），不与真实实例 ID 冲突；
  - `opponentOpenMana` ← `manualOpenMana.enabled` 优先，否则按 `opponentOpenManaLandGrpIds` 查 `cardCache` 推算 `availableColors`；
  - `opponentThreats: []`、`limitedTricks: []`、`recentBombAlert: null`（留给 Phase 4）。

### 4.3 `matchStore.ts` 派生只读 `matchState`、事件监听与空态（解决 P2-R2-2、P3-5、P3-7）
- **派生只读 `matchState`**：`matchStore` 保留既有字段 `matchState: MatchOverlayState`（作为派生只读字段，4 个面板组件 `PlayerDeckPanel` / `OpponentPanel` / `BombAlertToast` / `LimitedTricksWidget` **零改动**）；内部维护 `dataMode: "live" | "mock"`（默认 `"live"`）、`liveSnapshot`、`mockState`、`cardCache`，每次收到快照 / 切换 `dataMode` / 水合完成时统一重算 `matchState`。
- **事件接线清单**：在 `src/lib/tauri.ts` 新增 `onMatchUpdate` 与 `onCardsImagesHydrated` 封装，在 `OverlayApp` 与 `DashboardApp`（或共享初始化 hook）中注册监听并在 `useEffect` 卸载时正确 `unlisten()`。
- **无对局空态**：`dataMode === "live"` 且 `inMatch === false` 时，手动打开 `overlay` 仅展示极简磨砂空态胶囊，文案强制走 i18n key **`overlay.waitingForMatch`**（中文「等待 MTGA 对局开始...」、英文「Waiting for MTGA match...」）。
- **卡面缓存合并保护**：`cardCache` 合并返回数据时，若新对象 `limitedRating` 为 `undefined`，保留缓存中已有 `limitedRating`。
- **补齐 `format.*` i18n 词条**：全量覆盖 `src-tauri/src/engine/format.rs` 的全部 `format_key` 到 `src/i18n/zh.json` 与 `src/i18n/en.json`。

---

## 5. 测试与验收门禁

1. **Rust 新增单测 / 集成测试**：
   - 完赛后 `take_completed_match()` 返回 `Some` 且 `match_id == Some(原始 matchId)`，第二次调用返回 `None`（19 个既有回放用例全绿）；
   - `repo::upsert_match` 幂等落库（验证冲突时不覆盖原 `played_at`）& `repo::get_cards_batch` 批量查询；
   - `lookup_cards_batch` 去重、未知 ID 返回 `card: None` 与 `> 250` 越界校验；
   - `MatchService::step_once` 节流合并（多帧只发 1 次）与 `shutdown` 取消退出测试。
2. **全局体检与构建**：`pnpm.cmd run check:all`（**0 FAIL、无新增 DEBT，`manager.rs` 净减行且 `match_state.rs <= 960`**）+ `pnpm.cmd run build` + `cargo test -- --nocapture`。
3. **实机验证**：1 局完整 MTGA 对局余量与抽牌率零漂移、`matches` 表落库 1 条、关闭 `dashboard` 后 `mtga-tracker.exe` 彻底退出无残留。