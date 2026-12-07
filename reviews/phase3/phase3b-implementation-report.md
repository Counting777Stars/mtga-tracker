# Phase 3b 实施报告（Lead，2026-12-08）

> 依据：[`docs/phase3b_spec.md`](../docs/phase3b_spec.md) v4（Round 4 **Go**）+ [`reviews/phase3/review-phase3b-round-4.md`](review-phase3b-round-4.md) §2 的 N-1 ~ N-7。
> 状态：**6 步全部完成，门禁全绿，待用户实机一局 MTGA 终验。**

---

## 1. 六步完成情况

| 步骤 | 交付 | 验证 |
|---|---|---|
| 1. `engine` & `format` | `CompletedMatch.match_id`（在 `current_match_id` 清空前捕获）、`OpponentPlayed: Serialize`、`pending_completed: Vec<CompletedMatch>` + `drain_completed_matches()` / `match_id()`、`CompletedMatch` 拆至 `engine/completed.rs`、`format.rs` 未知赛制改无前缀 `unknown` | `match_state.rs` **950 / 960** 封顶内；`log_replay.rs` **20 passed**（含新增 `match_id` 捕获 + 队列一次性消费用例） |
| 2. `overlay` & 退出/单实例 | 33ms 循环抽至 `overlay/poll_loop.rs`（221 行）、`shutdown: Arc<AtomicBool>`（写 `Release` / 读 `Acquire`）、恢复 `tauri-plugin-single-instance`、`dashboard` 关窗即 `shutdown + app.exit(0)` | `manager.rs` **897 → 677**（封顶 910 内，只降）；`cargo check` 0 warning |
| 3. `services` & `commands` | `services/match_service.rs`（505 行）：250ms 独立 OS 线程、`restarted` 全量重置、`dropped_lines` 告警、`manual_open_mana` 唯一所有者、节流 `app.emit`、启动先发一帧基线快照、`MatchRecord` 组装 + 幂等落库、异画/同名余量兜底；`commands/match_cmd.rs` 的 `lookup_cards_batch` | 4 个 `EnginePump` 单测（批量合并/`restarted` 复位/完成队列/无关行不触发）；`MatchLiveSnapshot`/`CardLookupItem` 均 `camelCase` 且落 `models.rs` |
| 4. `db` & 批量水合 | `db/match_repo.rs`：`upsert_match`（冲突**不覆写** `played_at`）、`get_cards_batch`（一批 SQL + `alt_to_base` 回退）、`count_matches`/`get_match`；`lookup_cards_batch` 首帧只查缓存、后台 3 并发补图并广播 `cards:images_hydrated` | `repo.rs` **774 → 584**（回落 650 以下，WARN 清零）；3 个集成测试覆盖幂等/批量/异画映射 |
| 5. 前端 | `lib/matchAdapter.ts`（181 行纯适配层）、`matchStore` 派生只读 `matchState` + `live/mock` + `cardCache`、两窗口注册/卸载事件、27 个嵌套 `format.*` + `overlay.waitingForMatch` 空态胶囊 | typecheck 0 error；build 通过；JS 316.34 kB（+2.25%）、CSS hash 未变 |
| 6. 自检与提交 | 见下 | `check:all` 0 FAIL；`build` 通过；`cargo test` 65 项（64 passed / 1 ignored） |

## 2. 门禁结果

```text
pnpm.cmd run check:all
  项目: mtga-tracker | 错误 0 / 警告 0 / 已知欠账 0 → 通过
  [arch_guard] 13 条规则 | 违规 0 | 警告 1（既有 PORT-001）| 历史欠账 3（均在 baseline_caps 内）| 插件异常 0

pnpm.cmd run build
  dist/assets/index-9EYrZAIf.css   72.04 kB   （hash 未变）
  dist/assets/index-CaLbZJGt.js   316.34 kB   （基线 309.37 kB，+2.25%）
  ✓ built

cargo test
  25 单测 / 20 回放 / 11 Phase 1（1 ignored）/ 5 Phase 2 / 5 Phase 3b
  合计 65 项：64 passed, 0 failed, 1 ignored
```

`arch_guard` 三条 DEBT（均在封顶内，只降不增）：`match_state.rs` 950/960、`overlay/manager.rs` 677/910、`sync/mtga_db.rs` 706/720。

## 3. 实施期决策（规格未写死处）

1. **启动基线帧**：服务启动时先 `app.emit` 一帧 `inMatch:false`，否则 overlay 在真实快照到达前会沿用 mock 数据（规格只规定「变化时发」）。
2. **`effective_remaining`**：做成 `services::match_service` 的公开纯函数（DB + `MatchState` → 余量表），便于集成测试直接覆盖 §2.4 的 alt→base 与同名回退；`snapshot_from` 复用它。
3. **`lookup_cards_batch` 分片**：前端 `ensureCards` 按 250 分片（后端硬上限），常规对局仍是一次调用；同一 id 有 `pendingCardIds` 去重。
4. **`dataMode` 回切**：真实快照 `inMatch:true` 到达时自动从 `mock` 回 `live`；`setDataMode("live")` 保留给后续 UI。
5. **`format.unknown` 归一化双保险**：Rust 侧已改无前缀 `unknown`，适配层仍 `replace(/^format\./,"")` 防御历史脏 key。
6. **线程取消测试**：`shutdown` 线程级退出未做单元测试（构造 `MatchService` 需要 `AppHandle`），改由 `EnginePump` 覆盖循环体、`app.exit(0)` 路径由实机验收覆盖；此为 §5 中唯一未完全自动化的项。

## 4. 待用户实机终验清单

1. `pnpm.cmd tauri dev` 启动，确认窗口正常、无 WebView2 报错（管理员模式若仍受限则沿用之前方式）。
2. 打一局完整 MTGA 对局：悬浮窗余量随抽牌递减、抽牌率随牌库变化、对手已出牌计数正确、`inMatch:false` 时显示空态胶囊。
3. 对局结束后检查 `matches` 表新增 1 条（`match_id` 非空、`format_label` 为 i18n key、`deck_json`/`opp_cards_json` 可解析）。
4. 关闭 dashboard：`mtga-tracker.exe` 应彻底退出，无残留进程。
5. 再次启动：应唤醒已有窗口（单实例），不重复占用 `EBWebView`。
6. 日志截断（重启 MTGA 后再打一局）：余量应从零重建，不得沿用上一局脏数据。

---

## 5. 代码审查（Gemini Neon，`7159dbb`）修复记录 — 2026-12-08

对端零信任只读审查发现 3 × P2 + 2 × P3，**全部采纳并修复**（回应单：`reviews/phase3/phase3b-code-review-response.md`）：

| 编号 | 修复 |
|---|---|
| P2-1 未知卡未入队补查 | `hydration_candidates()`：未知 id 与已知缺图 id 都进入后台 `resolve_card` 队列；新增单测 |
| P2-2 启动基线事件竞态 | 新增 `get_live_match_snapshot` 命令 + 两窗口挂载后主动补拉；live 模式无快照改派生空态（不再回落 Mock），Overlay 空态胶囊条件含 `null` |
| P2-3 同步阻塞 + 伪并发 | 快路径移入 `spawn_blocking`；后台补图改 `tokio::task::JoinSet` 每批 3 路真并发 |
| P3-1 `deck_json` 缺 sideboard/commander | 已补 |
| P3-2 启动日志阶段硬编码 | 改为 `"MTGA Tracker booting"` |

复验：`check:all` 0 FAIL；`build` 通过（JS 317.40 kB）；`cargo test` **66 项：65 passed / 1 ignored**。
