# Phase 3b 工程设计、接口契约与验收规范 (`PHASE_3B_SPEC.md`)

> **文档用途**：用于双 Agent 独立审查与对齐（请审查方对照 `AGENTS.md`、`docs/mtga_tracker_spec.md`、`HANDOFF.md` 与 `tools/arch_rules.json` 逐条质疑，双方共识 **Go** 后再进入编码实现）。
> **前置基线**：`12d8650`（Phase 1–3a 与 Step 2 架构重构完成，`arch_guard` 0 FAIL，`cargo test` 54 passed）。

---

## 1. Phase 3b 目标与架构边界

Phase 3b 的核心目标是把 Phase 3a 已验证的纯逻辑引擎（`log_parser/` + `engine/`）**安全、低抖动地接入 Tauri 运行时与 React 前端**，完成“真实 `Player.log` → 实时悬浮窗 → 完赛落库”的闭环。

### 强制架构约束（对齐 `tools/arch_rules.json`）
1. **保持 `engine/` 100% 纯逻辑（`ARCH-001`）**：`src-tauri/src/engine/**` 严禁引入 `tauri::`、`overlay::` 或直接持有 `Database` 连接；若需要「同名不同印制」兜底扣减，通过纯函数参数/闭包或 `HashMap<i64, String>` 从外层注入。
2. **保持 `overlay/` 仅管窗口（`ARCH-002`）**：禁止把对局线程、日志解析或 `db::repo` 放进 `src-tauri/src/overlay/`。
3. **新增独立服务层与命令文件**：
   - `src-tauri/src/services/mod.rs` & `src-tauri/src/services/match_service.rs`（单文件控制在 **≤ 550 行**，不触发 `SIZE-002`）
   - `src-tauri/src/commands/match_cmd.rs`（注册到 `commands/mod.rs` 与 `lib.rs`）
4. **界面语言与卡牌语言继续严格隔离（`I18N-001`）**：Rust 后端推送的 `overlay:match_update` **只携带 `arena_id / grp_id`、`format_key`（如 `constructed.traditional_bo3`）与数值**，绝不推送硬编码中文/英文赛制名或卡名。

---

## 2. 后端设计：`MatchService` 与实时推流

### 2.1 状态归口（`src-tauri/src/state.rs`）
在 `AppState` 中新增：
- `pub match_service: Arc<MatchService>`
- 将原挂在 `OverlayController` 里的 `manual_open_mana` 迁移（或镜像同步）至 `MatchService`，使对局业务状态与窗口控制器彻底解耦。

### 2.2 后台尾追与节流推流循环（`MatchService`）
- **启动与优雅退出**：
  - 应用启动时在 `lib.rs` 的 `.setup()` 中拉起后台线程/异步任务（持有 `Arc<AtomicBool>` 或 `CancellationToken`）。
  - 在尚未引入系统托盘（Phase 6）前，监听 `dashboard` 窗口的 `WindowEvent::CloseRequested`：触发时置位退出标志、停止 `MatchService` 与 `overlay` 轮询线程，并调用 `app.exit(0)`，彻底杜绝隐藏的 `overlay` 导致 `mtga-tracker.exe` 驻留后台锁死 `EBWebView`。
- **250ms 节流与去重广播**：
  - 轮询间隔 `250ms`（可配置范围 `200–300ms`），每次调用 `LogWatcher::poll_lines()` 批量喂给 `MatchEngine`。
  - 同一轮 poll 内若有多条 GRE 帧更新，仅在轮末合并推送 **1 次** `overlay:match_update`（避免高频连发拖垮 WebView2 渲染）。
  - 若本轮未产生状态变化且未触发手动重置，不发送事件。
- **完赛幂等落库（`matches` 表）**：
  - 当 `MatchEngine` 产出 `CompletedMatch` 摘要时，立即通过 `db::repo::upsert_match(&db, &summary)` 写入 SQLite `matches` 表。
  - SQL 使用 `INSERT INTO matches (...) VALUES (...) ON CONFLICT(match_id) DO UPDATE SET ...`，保证日志截断重放或进程重启时**绝不产生重复战绩行**。
  - 完赛落库失败只记 `tracing::warn!`，绝不中断监听线程或导致 `panic`。

### 2.3 「同名不同印制」牌库余量兜底（可选增强）
- 玩家套牌里可能存在同卡名但不同系列/异画 `grpId` 的卡牌。在 `MatchService` 构造对局快照时：
  1. 先按 `alt_to_base` 映射表归一化异画 ID；
  2. 若仍有扣减未命中的 `grpId`，按 `cards.name_en`（小写）匹配己方初始牌表中的同名卡，确保余量计数零漂移，同时保持 `engine/match_state.rs` 纯净无 DB 依赖。

---

## 3. 批量水合接口：`lookup_cards_batch`（防并发风暴）

### 3.1 问题背景
一局标准/限制赛开局会同时出现 25–40 个不重复的 `arena_id`。若前端循环调用单卡 `lookup_card`，会瞬间打出 30+ 次并发 IPC 与重复网络请求，造成首帧卡顿和上游限流。

### 3.2 接口契约（`src-tauri/src/commands/match_cmd.rs` 或 `commands/sync.rs`）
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

### 3.3 两阶段零阻塞水合策略
1. **同步快路径（< 15ms 返回）**：
   - 去重 `arena_ids`（单次上限建议 `<= 250`，防异常载荷）。
   - 一次 SQLite 批量查询（结合 `alt_to_base` 归一化）组装全部 `CardMeta`，并检查本地 `cache/images/` 已有文件路径，**立即返回前端渲染**（无本地图的卡牌先按第 10.1 节颜色径向渐变降级显示，绝不白块或阻塞）。
2. **后台受控补图（当 `fetch_images != Some(false)`）**：
   - 对缺失 `art_crop` 或对应语言正面/背面图的卡牌，去重后投递到有界后台任务队列（并发度上限 `3`，复用既有 `mtgch.com` / Scryfall 限流器）。
   - 每批次（或每 300ms 聚合成一小批）下载落盘完成后，向前端广播 `cards:images_hydrated` 事件（载荷：`Vec<CardMeta>`），前端直接合并进本地 `cardMetaCache`，无感刷新卡图。

---

## 4. 实时对局推送载荷与前端接线

### 4.1 后端推送事件 `overlay:match_update` 载荷（`MatchLiveSnapshot`）
```ts
export interface MatchLiveCardCount {
  arenaId: number;
  initialCount: number;
  remainingCount: number;
  drawProbability: number; // 0 ~ 100，由 Rust engine/probability.rs 超几何计算
}

export interface MatchLiveSnapshot {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  formatKey: string; // 例如 "constructed.traditional_bo3"、"limited.premier_draft"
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
  opponentRevealedHandIds: number[];
  opponentOpenManaTotal: number;
  opponentOpenManaLandIds: number[];
  lastResult: "win" | "loss" | "";
}
```

### 4.2 前端状态与水合设计（`src/stores/matchStore.ts`）
- **双模式清晰隔离**：新增 `dataMode: "live" | "mock"`（默认 `"live"`；当用户在 Dashboard Mock 控制台显式点击模拟操作时切至 `"mock"`，并提供一键「切回实时模式」按钮；当 `live` 收到 `inMatch: true` 时可提示或自动接管）。
- **卡面缓存池（`cardCache: Record<number, CardMeta>`）**：
  - 收到 `overlay:match_update` 后，提取本次新增未缓存的 `arenaId` 集合，**仅调用 1 次 `lookup_cards_batch`**；
  - 监听 `cards:images_hydrated` 增量更新缓存中的本地图片路径；
  - 当用户切换 `preferredArtLang`（卡牌语言）时，按新语言对当前对局已见 `arenaId` 触发 1 次 `lookup_cards_batch` 刷新卡图路径；切换 `locale`（界面语言）时**不触发任何卡图请求**。
- **补齐 `format.*` i18n 词条**：
  - 将 `src-tauri/src/engine/format.rs` 输出的全部 `format_key`（如 `brawl.historic`、`brawl.standard`、`limited.premier_draft`、`limited.quick_draft`、`limited.trad_draft`、`limited.sealed`、`constructed.traditional_bo3`、`constructed.ranked`、`constructed.ai_bot` 等）完整补入 `src/i18n/zh.json` 与 `src/i18n/en.json`，缺失 key 时兜底展示原 key，严禁空白。

### 4.3 `follow_focus` 策略
- Phase 3b 接入真实对局后，保留设置项与持久化；若用户此前未手动改过配置，可在真实对局启动时按需自动拉起 `overlay` 窗口，对局结束且未处于 Mock 模式时保持克制（避免干扰主菜单）。

---

## 5. 测试与验收门禁（Go / Hold 标准）

### 5.1 必补自动化测试
1. **Rust 单元测试 / 集成测试**：
   - `repo::upsert_match` 幂等性测试（同一 `match_id` 写入两次不报错、不产生重复行、终局字段正确更新）。
   - `lookup_cards_batch` 去重、异画 `alt_to_base` 归一化、未知 `arena_id` 降级占位与 `<= 250` 边界校验测试。
   - `MatchService` 节流合并测试（单轮喂入多条 GRE 帧只触发 1 次回调）与取消信号优雅退出测试。
2. **前端类型与构建**：
   - `pnpm.cmd run check:all`（`tsc` + `check_layout` + `arch_guard` 全部 **0 FAIL**，无新增 `DEBT`）。
   - `pnpm.cmd run build` 成功。
3. **实机验证（1 局完整 MTGA 对局，人机或匹配均可）**：
   - 启动 `pnpm.cmd tauri dev`，开局自动识别赛制与己方牌表，抓牌/出牌/洗牌余量与超几何抽牌率实时准确、零漂移；
   - 对局结束后 `matches` 表成功落库 1 条记录；
   - 点击 `dashboard` 右上角关闭按钮，任务管理器中 `mtga-tracker.exe` 彻底退出无残留。

---

## 6. 审查反馈交换区（供独立审查 Agent 填写）

### 一、审查方意见（Round 1）

- [ ] **Go**（无 P1/P2，按本规范进入 Phase 3b 编码）
- [x] **Hold**（请按 P1/P2/P3 列出需修订的接口、边界或并发风险）

**结论摘要（2026-12-08，基线 `12d8650`）**：**2 × P1 + 8 × P2 + 8 × P3**。

- **P1-1** `MatchEngine::feed` 在返回前已清空 `completed_match`（`match_state.rs:612-621`），`current_match_id` 亦无私有无访问器 → §2.2 拿不到完赛摘要与 `matchId`。需新增 `take_completed_match()` / `match_id()` 或改 `feed` 返回结构。
- **P1-2** `upsert_match(&db, &summary)` 与 `matches` 表不匹配：`CompletedMatch` 只有 9 字段，表却要求 `match_id`/`format_label`/`deck_json`/`opp_cards_json`/`played_at` 且无 `format_key`、`game_number` 列（`schema.sql:59-77`）；`repo` 也还没有 `upsert_match`。
- **P2**：① 无 `match_id` 时幂等落库不成立；② `drawProbability` 规格写 0~100 而 `hypergeom_at_least_one` 返回 0~1 且 `draws` 未定义；③ `MatchLiveSnapshot` 与现有 `MatchOverlayState`（`types/tracker.ts:176-203`）字段不兼容，会打断 4 个面板；④ `opponentRevealedHandIds`/`opponentOpenManaLandIds` 在引擎中无对应数据（后者实际是 grpId）；⑤ 关闭窗口「停线程」缺少取消机制（`manager.rs:701-708` 是裸 `loop`）；⑥ `manual_open_mana`「迁移或镜像」产生双源竞态；⑦ `dataMode` 默认 `live` 后无对局空态与 Mock 切换语义未定义；⑧ `format_label NOT NULL` 与「后端不落本地化文案」冲突。

详见 **[`reviews/phase3/review-phase3b-round-1.md`](../reviews/phase3/review-phase3b-round-1.md)**（含逐条证据、最小修复方案与 6 个待裁决问题）。

### 二、被审方回应与修订记录
（待填写）
