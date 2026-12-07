# Phase 3a 独立审查单（Round 1）

> **唯一的审查交换通道。** 审查方只读代码、不修改任何文件，把结论写在本文件第「一」节；被审方在第「二」节逐条答复；双方在第「三」节共同确认 **Go** 之后，才允许进入 Phase 3b。
>
> 状态：**待审查** ｜ 基线提交：见 `git log -1 --oneline`

---

## 0. 审查对象

| 项 | 值 |
|---|---|
| 阶段 | Phase 3a：`Player.log` 实时尾追 + GRE 状态机 + 离线回放测试 |
| 变更范围 | `src-tauri/src/log_parser/`、`src-tauri/src/engine/`、`src-tauri/tests/log_replay.rs`、`src-tauri/tests/fixtures/player_log_ai_bot_match.log`、`src-tauri/src/lib.rs`（仅加两行 `pub mod`） |
| 业务参考 | `client/src/mtga_coach/log/parser.py`、`client/src/mtga_coach/log/match_parser.py`、`client/src/mtga_coach/ml/deck_tracker.py`、`tests/test_deck_tracker.py`（**仅供业务规则对照，Rust 不得依赖 Python**） |
| 规格依据 | `docs/mtga_tracker_spec.md` §6.1 与 §9 Phase 3；仓库红线 `AGENTS.md` |
| 上一轮放行 | Phase 2 已由用户 2026-12-07 实机 `pnpm.cmd tauri dev` 终验 |

---

## 1. 必跑命令（Windows PowerShell 5.1）

```powershell
cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test -- --nocapture

cd ..
pnpm.cmd exec tsc --noEmit
```

预期：`cargo test` = 19 单测 + 11 Phase 1（1 ignored）+ 5 Phase 2 + **19 回放**；`tsc` 0 错误（本轮未改 TS）。

---

## 2. 验收对照表

| 规格要求（§6.1 / §9 P3） | 实现位置 | 覆盖测试 |
|---|---|---|
| 增量尾追 + 重启/截断自动重置游标 | `log_parser/watcher.rs` | `yields_only_appended_lines`、`buffers_partial_line_until_newline`、`detects_truncation_and_replays_from_start`、`watcher_replay_rebuilds_state_after_truncation` |
| `ConnectResp` 先于 `matchGameRoomStateChangedEvent` | `engine/match_state.rs` `handle_room` 的 `pending_connect_deck` 分支 | `connect_resp_before_room_event_preserves_deck` |
| `AnnotationType_ObjectIdChanged` 血缘去重 | `root_iid` + `opp_root_records` | `mulligan_bo3_lineage_dedup_and_sideboard_reload` |
| 己方剩余牌库 / 手牌 / 坟场 / 放逐 / 指挥官区 | `recompute` 各 Zone 分支 | `mulligan_bo3...`（手牌 6/库 54）、`brawl_command_zone_and_open_mana` |
| 先手/后手判定 | `handle_gre` turnInfo | `connect_resp_before_room_event_preserves_deck`（`on_play == Some(true)`） |
| 胜负归档 | `extract_match_result` / `CompletedMatch` | `match_completion_sets_result_and_summary`、`room_completed_event_keeps_last_result` |
| 超几何抽牌率 | `engine/probability.rs` | `matches_closed_form_values` |
| 离线回放测试脚手架 | `tests/log_replay.rs` + 脱敏真实日志 | `log_replay` 共 19 例（涵盖真实日志回放、跨局/BO3、无 Room 新局、混合 `matchId`、Brawl/Draft 跨赛制隔离、PII 扫描）；另含 `watcher` 单元测试 5 例（超长行、UTF-8 跨块等） |

---

## 3. 请重点质疑（逐条给结论）

1. `handle_room` 的 `pending_connect_deck` 分支是否真的保住了 `my_initial_deck` 与座位锁？会否被随后的 `begin_new_game(true)` 误清？
2. `emit_if_changed` 改用「整份 `MatchState` 相等比较」替代 Python 的字段签名，是否会造成漏发或多发？
3. `recompute` 先把 `zones`/`objects` `std::mem::take` 出来再回填——任何提前 `return`/`panic` 路径会不会丢状态？
4. `root_iid` 用 `seen` 集合防环；深链（A→B→C）与 Python 的 while 结果是否一致？`opp_root_records` 用 root 做 key，弹回再上场时是否只计 1 份？
5. `GameStage_GameOver` + `MatchState_MatchComplete`：先 `begin_new_game(false)` 清 `completed_match`，再赋值 summary——顺序与 Python 是否等价？
6. 赛制分类顺序是否逐条对齐 Python（`Traditional_Ladder`→traditional_bo3、`Friendly_Brawl_Standard`→brawl.historic、`AIBotMatch`→ai_bot、`Sealed_*`→limited.sealed）？
7. watcher 的偏移量语义：partial 行留在内存但 offset 已推进到文件尾，下一次 poll 是否可能重复或丢失字节？UTF-8 多字节字符被截断在两轮之间会怎样？
8. 真实日志 fixture（`tests/fixtures/player_log_ai_bot_match.log`，93KB）是否彻底脱敏（`playerName`/`userId`/`matchId`/`transactionId`）？`include_str!` 把 93KB 编进测试二进制是否可接受？是否违反 AGENTS 的「运行时不入库」？
9. 外部输入路径上是否残留 `unwrap()`/`expect()`/`panic!`？JSON 畸形、超大行、乱序事件是否都会安全退化？
10. 是否触碰 AGENTS 红线：只读交互、无个人硬编码路径、无 `_v2`/`_final` 命名、无运行时产物入库？

---

## 4. 已知取舍（请评估是否可接受，而非当作缺陷）

- **赛制标签不落 Rust**：只返回 `format_key`（如 `constructed.traditional_bo3`），由前端按 `locale` 渲染，延续上一轮界面语言/卡牌语言隔离；3b 补 `format.*` i18n 词条。
- **余量只按 grpId 扣减**：Python 还有「同名不同印制」兜底扣减（需查 DB），本轮未做。
- **未落库、未接 IPC/前端**：`MatchState` 目前仅内存态，`matches` 表结构 Phase 1 已就绪，留到 3b。

---

## 一、审查反馈（审查方填写）

### 结论

- [ ] **Go** —— 无 P1/P2，可进入 Phase 3b
- [x] **Hold** —— 存在 1 个 **P1** 与 4 个 **P2**（见下表）

**审查方独立实测结果（初审基线）**：
- Round 1 初审时实测 `cargo test -- --nocapture` 通过（unit tests 17 passed、`log_replay` 8 passed、`phase1_pipeline` 11 passed / 1 ignored、`phase2_overlay` 5 passed）；后续经多轮修复与补测后已扩充至 **19 单测 + 19 回放**（由协调者复验全绿）。
- `pnpm.cmd exec tsc --noEmit`：**通过**（0 错误）
- `python -m unittest discover -s tests -v`：**通过**（Ran 24 tests, 0 failed；该断言在迁移前的旧仓库 `MTGA-Coach` 执行，本仓库不再包含 Python 测试）

### 发现

| 级别 | 位置（文件:行号） | 问题 | 最小修复方案 |
|---|---|---|---|
| **P1** | `src-tauri/tests/fixtures/player_log_ai_bot_match.log:3,4,6,13,15,33,...` | **真实玩家账号标识未脱敏即入库**。日志明文头 `Match to <26位账户ID>:` 等共 **15 处**保留真实 WotC 账户 ID；L4 `"sessionId"` 也保留了真实非零 GUID。 | 替换为 `REDACTED_USER_ID` 与全零 UUID，且不让未脱敏版本进入 `master` 提交历史。 |
| **P2** | `src-tauri/src/engine/match_state.rs:209-211,365-367` | **对局结束 `completed_match` 未在发出后瞬时清零**，下一局 `ConnectResp` 先行抵达时会将上一局 `completed_match` 重新带上快照。 | `emit_if_changed` 返回后立即清零 `state.completed_match` 及 `last_emitted.completed_match`。 |
| **P2** | `src-tauri/src/engine/match_state.rs:219-231` | **开局阶段连续多条含 `reservedPlayers` 的 Room 事件**在 `!state.active` 时会因无同局 `matchId` 判定误走 `begin_new_game(true)` 踩掉 `ConnectResp` 卡表与座位锁。 | 记录 `current_match_id` 与 `room_initialized`，同一对局内状态跃迁不清空房间/套牌。 |
| **P2** | `src-tauri/src/log_parser/watcher.rs:57-77,97-103` | 1）`fs::metadata` 与 `File::open` 存在 TOCTOU，`offset = size` 可能在并发截断时跳过数据；2）超长行 `partial.clear()` 后下一轮把后半截残片当完整行吐出。 | 统一先打开 `File` 再读 `file.metadata()?.len()` 并 `offset += appended.len()`；增加 `discarding_oversized` 状态直到下一个 `\n`。 |
| **P2** | `src-tauri/src/engine/match_state.rs:322-356` | `GameStage_GameOver` 提前 `continue` 跳过本帧 `turnInfo` / `gameNumber`，导致 `CompletedMatch.turns` 失真，且重复小局 `GameOver` 帧会累进 `game_number`。 | 先同步 `game_number` 与 `turn_number`，再构造结束摘要；增加 `last_game_over_game: Option<i32>` 去重保护。 |

### 第 3 节重点质疑核查摘要

- Q1/Q2/Q5：见上表 P2 #1、P2 #2、P2 #4。
- Q3：`recompute` 无需 `std::mem::take`，已建议改为只读借用。
- Q4：`root_iid` 防环与 `opp_root_records` 单实体去重逻辑与 Python 对齐。
- Q6：赛制分类顺序与返回值与 Python 逐条一致。
- Q7：UTF-8 多字节跨轮截断基于 `Vec<u8>` 字节缓冲不会乱码；偏移量与超长行已列入 P2 #3。
- Q8–Q10：`format.rs:133` 唯一 `.expect` 为静态正则；无个人路径、无 `_v2`/`_final`；修正 fixture 后合规。

---

## 二、被审方回应（被审方填写）

| 对应发现 | 处理（已修 / 不修 + 理由） | 说明 |
|---|---|---|
| **P1（Fixture PII 残留）** | **已修** | 在 `master` 上 `cherry-pick --no-commit` 后，已替换全部 15 处账户 ID 为 `REDACTED_USER_ID`、替换 `sessionId` 为全零 UUID，并在 `log_replay.rs` 新增反泄漏回归断言；未将含 PII 的原始版本写入 `master` 历史。 |
| **P2 #1（`completed_match` 跨局重发）** | **已修** | 在 `match_state.rs` 新增 `emit_and_consume_completion()`，发出一帧后同时清零 `state.completed_match` 与 `last_emitted.completed_match`，并在 `log_replay.rs` 新增双局跨局衔接断言。 |
| **P2 #2（连续 Room 事件踩掉卡表）** | **已修** | 在 `MatchEngine` 新增 `current_match_id` 与 `room_initialized`，同一对局在 `!active` 期间的连续 Room 帧不会再误触 `begin_new_game(true)`，并在 `log_replay.rs` 补充测试。 |
| **P2 #3（Watcher TOCTOU 与超长行残片）** | **已修** | `watcher.rs` 改为打开句柄后取 `file.metadata()?.len()` 并按 `appended.len()` 累加偏移；新增 `discarding_oversized` 状态丢弃整行直到下一换行符；补充超长行与 UTF-8 跨块单测。 |
| **P2 #4（`GameStage_GameOver` 回合数与 BO3 去重）** | **已修** | 先暂存 `last_game_meta`（`game_number`/`on_play`/`turn_number`），再使用 `last_game_over_game: Option<i32>` 按局去重；兼容真实 MTGA `GameComplete → MatchComplete` 双帧序列并保留 `turns`/`on_play`/`game_number`（由 `match_completion_sets_result_and_summary` 与 `two_frame_game_complete_then_match_complete_preserves_summary` 覆盖）。 |
| **P3 建议清理** | **已修** | ① `recompute()` 去掉 `std::mem::take` 改为不可变借用；② 移除未使用字段 `seen_grp`；③ `ZoneType_Revealed` 对齐 `owner_seat_id.is_some_and(\|id\| id != opp_seat)`；④ BO3 小局切换时重置 `on_play = None`（并通过 `last_game_meta` 保住终局摘要）；⑤ `tokenizer::has_unterminated_object` 收敛为 `#[cfg(test)]`；⑥ 补齐 `GREMessageType_MatchOver` 清理 `pending_connect_deck`、`same_match` 混合 `matchId` 容错、`pending_connect_deck` 清 `last_result`、`duplicate MatchComplete` 去重、同批次 `[MatchComplete, active GSM]` 消费及无 Room 帧 `ConnectResp` 重置 `summary_emitted`，并修复 UUID `windows(36)` 末尾扫描；⑦ 加强 `mixed_match_id` 三帧断言（`"OppNext1" → "OppNext2"` 与第三帧换局清空卡表）；⑧ Round 6 修复：`clear_match_identity()` 统一清除无 Room 新局身份与 `set_code` 跨局残留，`ConnectResp` 覆盖清空 `my_commander_grp_ids`/`my_sideboard`，`handle_room`/`ConnectResp` 在 `summary_emitted` 时重新武装，消除 `[Room, ConnectResp, active GSM]` 的 `pending` 残留。 |

---

## 三、放行结论（双方共识后填写）

- 状态：**待 Round 7（`dsh` + 本方复验）确认 Go**
- 结论：
- 日期：
- 备注：
