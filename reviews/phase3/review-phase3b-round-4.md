# Phase 3b 独立审查单（Round 4 · 终审）

> 审查对象：`docs/phase3b_spec.md` **v4** + `phase3b-round3-response.md`
> 对齐基线：`b5e70f8`（代码与 `12d8650` 完全一致）
> 审查方式：只读，复核 Round 3 两个 P2 的修法，并对实现细节做最后一遍代码对表
> 审查日期：2026-12-08

---

## 0. 结论

- [x] **Go** —— 无 P1 / 无 P2，可进入 Phase 3b 编码
- [ ] Hold

Round 3 的 2 个 P2 与 11 个 P3 **全部闭环**，v4 与 `b5e70f8` 的代码事实一致，行数预算可落地。
下列 7 条是**编码期注意事项**（不影响签字），实现时按此处理即可，不需要再回一轮规格。

---

## 1. Round 3 遗留项复核

| Round 3 项 | v4 落点 | 复核结果 |
|---|---|---|
| P2-R3-1 `restarted` 未消费 | §2.2 第 45-48 行：`engine.reset()` + 手动费用复位 + 清 `match_started_at`/`last_emitted_snapshot` + 补发 `inMatch:false`；§5 增单测 | ✅ 闭环。`MatchEngine::reset()` 是 `*self = Self::new()`，`pending_completed` 随之清空，语义正确 |
| P2-R3-2 i18n 双前缀 + 扁平 key | §1.4 把 `format.rs:121` 改成 `"unknown"`；§4.2 加 `.replace(/^format\./,"")` 防御；§4.3 明确嵌套结构并逐条列出 27 key；§5 增完整性校验 | ✅ 闭环。27 个 key 与 `format.rs:54-117` 的 3+12+11+1 完全对齐 |
| P3-1 ~ P3-11 | §2.2 / §2.4 / §3.1 / §4.1 / §4.3 逐条落地（含 `dropped_lines` warn、`inMatch:false` 必发、`app.emit` 双窗口、`Vec<CompletedMatch>` 队列、单实例插件恢复） | ✅ 全量闭环 |

---

## 2. 编码期注意事项（P3，不阻塞放行）

| # | 事项 | 依据 | 处理建议 |
|---|---|---|---|
| N-1 | `StoredCardRow.colors` / `.types` **已经是 `Vec<String>`**，不是 JSON 字符串 | `db/repo.rs` `StoredCardRow { colors: Vec<String>, types: Vec<String>, .. }` | §2.3 `deck_colors`/`opp_colors` 与 §2.4 的「解析 JSON 数组」直接删掉，改为遍历 `Vec<String>`；WUBRG 排序逻辑保留 |
| N-2 | `ImageCacheService::get_cached_only` 需要三个参数 | `image_cache.rs:201` `get_cached_only(&self, arena_id: i64, preferred_lang: &str, is_dfc: bool) -> CachedCardImages` | 调用时从 `StoredCardRow.is_dfc` 取第三参；`preferred_lang` 缺省用 `"zh"` |
| N-3 | `OpponentPlayed` 未派生 `Serialize`，`opp_cards_json` 序列化会编译失败 | `match_state.rs:35` `#[derive(Debug, Clone, Default, PartialEq, Eq)]` | 给 `OpponentPlayed`（必要时 `OpponentCard`）补 `Serialize`（可选 `Deserialize`），不影响引擎纯逻辑 |
| N-4 | `MatchLiveSnapshot` / `MatchLiveCardCount` 的落地位置未指定 | §4.1 只给了 TS 形状 | 建议放 `models.rs` 并加 `#[serde(rename_all = "camelCase")]`；`services/match_service.rs` 只做组装 |
| N-5 | 完赛后 `current_match_id` 被清空，最后一帧 `inMatch:false` 的 `matchId` 必为 `null` | `match_state.rs:221` / `:405` | 若前端以 `matchId` 做 key，建议快照里改用「最近一次非空 matchId」缓存值，或明确接受 `null` |
| N-6 | `effective_library_count()` 可能为负（无 ConnectResp 时 `0 - outside`） | `match_state.rs:109-112`（已知 GitHub issue #14 清单内） | 组装快照时 `.max(0)`，避免前端显示负的牌库数 |
| N-7 | `services/match_service.rs ≤550 行` 偏紧（轮询 + 快照 + 记录组装 + 手动费用） | §1.3 | 若超，按职责拆 `services/match_snapshot.rs`（快照构建）与 `services/match_record.rs`（落库组装），单文件仍 ≤650，不触发 `SIZE-002` |

---

## 3. 已核实一致（无需改动）

- `CompletedMatch` 新增 `match_id` 的捕获点：`build_completed_summary()`（`:589`）在 `current_match_id` 清空（`:221`/`:405`）之前，时序成立。
- `drain_completed_matches()` 用 `std::mem::take`，`reset()` 自动清空，二次调用返回空 Vec。
- `format.rs` 的 27 个 key 与 v4 §4.3 的枚举逐项一致（brawl 3 / limited 12 / constructed 11 / unknown 1）。
- `src/i18n/index.ts` 未设 `keySeparator`，v4 要求的「嵌套对象结构」是正确解法。
- `PollBatch.restarted` / `dropped_lines` 字段真实存在（`watcher.rs:17-19`），v4 的消费方式可编译。
- `manual_open_mana` 从 `OverlayController` 迁出后，`commands/overlay.rs` 的 `set_manual_open_mana` 改写点已写明。
- `tauri-plugin-single-instance` 与「关窗即 `exit(0)`」配套恢复，对应 `3150d56` 被 `3f539ec` revert 的能力，回归路径清晰。
- `SIZE-002` 预算：`match_state.rs` 949 + 约 10 行 = ≤960；`manager.rs` 抽 `poll_loop.rs` 后净减，二者都不会 FAIL。

---

## 4. 放行后第一步（编码顺序建议）

1. `engine/match_state.rs`：`CompletedMatch.match_id` + `pending_completed` + `drain_completed_matches()`（+ `Serialize` derive），跑 `cargo test` 确认 19 个回放用例不变。
2. `overlay/poll_loop.rs` 抽取 + `shutdown` 接入，跑 `arch_guard` 确认 `manager.rs` 行数下降、无新 DEBT。
3. `services/match_service.rs` + `commands/match_cmd.rs` + `AppState` 接线，补单测（节流 / 取消 / restarted / drain）。
4. `repo::upsert_match` + `repo::get_cards_batch` + `lookup_cards_batch` 与前端 `CardLookupItem`。
5. `matchAdapter.ts` + `matchStore` 双模式 + 27 个 i18n key + 事件监听。
6. `pnpm run check:all` / `build` / `cargo test` / 实机一局。

---

## 一、审查反馈（Round 4 结论）

- [x] **Go** —— 无 P1/P2，按 v4 规范进入 Phase 3b 编码
- [ ] Hold

## 二、被审方回应与修订记录

（本轮无需再修订；上述 7 条为编码期注意事项，实现时直接处理）
