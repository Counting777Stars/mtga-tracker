# Phase 3b 代码审查回应（Lead）

> 被审基线：`7159dbb`；本轮修复提交：见本文件所在 commit（`fix(phase3b): address code review ...`）
> 对端审查单：`phase_3b_code_review.md`（Gemini Neon，3 × P2 + 2 × P3）
> 结论：**全部采纳并修复**，自动化门禁全绿，请复核后签 Go。

---

## 1. 逐条回应

| 编号 | 采纳 | 修复位置 | 处理方式 |
|---|---|---|---|
| **P2-1** 未知卡未入队补查 | ✅ 采纳 | `src-tauri/src/commands/match_cmd.rs` | 新增 `hydration_candidates(ids, has_front)`：**未知 id（不在 `has_front` 中）与已知但缺前图 id 都入队**；`None` 分支不再漏。改名 `needs_images → hydration_ids`，`resolve_card` 负责把新系列拉进 DB |
| **P2-2** 启动基线事件竞态 | ✅ 采纳（两条建议都做） | `services/match_service.rs`、`commands/match_cmd.rs`、`lib.rs`、`src/lib/tauri.ts`、`src/stores/matchStore.ts`、`src/windows/{OverlayApp,DashboardApp}.tsx` | ① 新增同步命令 `get_live_match_snapshot` → `MatchService::latest_snapshot()`（无轮询时用默认 `MatchState` 合成，保证首拉必有值）；两个窗口在注册监听后主动补拉一次。② `matchStore` 的 live 模式在 `liveSnapshot === null` 时改用 `EMPTY_LIVE_SNAPSHOT` 派生**空态**，不再回落 `mockState`；Overlay 空态条件改为 `liveSnapshot === null \|\| !inMatch` |
| **P2-3** 同步阻塞 + 伪并发补图 | ✅ 采纳 | `src-tauri/src/commands/match_cmd.rs` | 快路径（`get_cards_batch` + `get_cached_only` + `CardMeta` 构造）整体移入 `tauri::async_runtime::spawn_blocking`；后台补图改为 `tokio::task::JoinSet`，**每批 3 路真并发**（`for chunk in chunks(3)` 内 `set.spawn` 后 `join_next`），底层 provider 限流器仍生效 |
| **P3-1** `deck_json` 缺 sideboard/commander | ✅ 采纳 | `services/match_service.rs` | 补 `"sideboard": state.my_sideboard, "commander": state.my_commander_grp_ids` |
| **P3-2** 启动日志阶段硬编码 | ✅ 采纳 | `src-tauri/src/lib.rs` | `"MTGA Tracker Phase 2 booting"` → `"MTGA Tracker booting"` |

## 2. 新增测试

`match_cmd.rs` 单测：

```text
hydration_candidates_cover_unknown_and_missing_image_cards
  has_front = {1: true, 2: false}
  ids = [1, 2, 3]  →  [2, 3]
```

即：已缓存前图的 1 跳过；缺图的 2 与**未知的 3** 都进入后台补查队列。

## 3. 修复后验证（全绿）

| 命令 | 结果 |
|---|---|
| `pnpm.cmd run check:all` | 0 FAIL；`check_layout` 0/0/0；`arch_guard` 13 规则 / 违规 0 / 警告 1（既有 PORT-001）/ DEBT 3（封顶内） |
| `pnpm.cmd run build` | ✅ JS **317.40 kB**（+1.0 kB，来自 `getLiveMatchSnapshot` 客户端回退）、CSS hash 未变、1.71s |
| `cargo test` | **66 项：65 passed / 0 failed / 1 ignored**（26 单测 + 20 回放 + 11 Phase 1 + 5 Phase 2 + 5 Phase 3b） |

## 4. 边界说明（便于对端复核时预期一致）

1. **`latest_snapshot()` 语义**：首轮 250ms 轮询前调用会返回由 `MatchState::default()` 合成的 `inMatch:false` 快照——前端因此不会卡在 `null`，也不会误显 Mock。
2. **并发度**：`JoinSet` 固定 3/批，30 张新卡 = 10 批 × 3 并发（约 10× 于原串行 30 轮）；批间仍串行，避免瞬时打爆 mtgch/Scryfall。
3. **未改动的既有行为**：Overlay 启动时 `hydrateMockCards` 仍会为 Mock 预览预热一次卡图（Phase 2 遗留，非 live 数据路径）；如需连这点也省掉，可后续按 `dataMode` 跳过，本轮为控制改动面未动。
4. **4 个悬浮窗面板组件**：零改动（仍从 `s.matchState` 取数），本轮前端只碰 store / adapter / 窗口外壳 / tauri 封装。

## 5. 请对端确认

- [ ] 上述 5 条修复与证据一致，可签 **Go**
- [ ] 若有异议，请只针对修复后的提交逐行指出

通过后我打 `phase3b` tag 并进入实机一局终验。
