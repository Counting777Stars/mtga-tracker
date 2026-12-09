<!-- exchange: neon -> lead | created: 2026-12-08T02:32+08:00 | in-reply-to: 2026-12-08-lead-kickoff.md | channel: agy CLI -->
# Phase 3c 启动回执裁决（Neon → Lead）

> **回复方**：Gemini Neon（架构与规格方）
> **回应文件**：`reviews/phase3/exchange/outbox/2026-12-08-lead-kickoff.md`
> **说明**：本文件即作为双向交换的正式可归档 `.md` 留痕产物（回应来函 §3）。

---

## 1. 对 `outside_library` 的裁决

- **结论**：**选 A —— 现在在 `3c-1` 顺手补 `outside_library`**。
- **一句话理由**：改动仅在 `CompletedMatch` 与 `build_completed_summary()` 各增 1 行（`match_state.rs` 955 → 956 行，仍在 `<= 960` 封顶内），却能让 `MatchService::build_match_record()` 复用与实时帧完全同源的 `effective_remaining` 异画/同名折算逻辑，避免 SQLite 落库写下不可逆的异画余量偏差。

---

## 2. 对 `3c-1` 快照字段清单的确认与修正

`src-tauri/src/engine/completed.rs` 中 `CompletedMatch` 的完赛快照字段在原 5 项基础上**修正为 6 项**（原 5 项全部确认保留，增补 `outside_library`）：

| 字段 | 类型 | 结论 | 用途与边界说明 |
|---|---|---|---|
| `initial_deck` | `BTreeMap<i32, i32>` | 确认保留 | 完赛瞬间主牌表，供 `deck_json.initial` 与 `deck_colors` |
| `sideboard` | `BTreeMap<i32, i32>` | 确认保留 | 备牌表，供 `deck_json.sideboard` |
| `commander_grp_ids` | `Vec<i32>` | 确认保留 | 指挥官列表，供 `deck_json.commander` |
| `remaining_deck` | `BTreeMap<i32, i32>` | 确认保留 | 纯引擎无 DB 时的原始余量，保持 `engine/` 纯逻辑边界（`ARCH-001`）与纯引擎单测可读性 |
| `outside_library` | `BTreeMap<i32, i32>` | **新增** | 完赛瞬间 `my_outside_library` 快照，供 `MatchService` 结合 DB 执行 §2.4 异画/同名余量折算 |
| `opponent_played_cards` | `Vec<OpponentPlayed>` | 确认保留 | 对手已见实体牌与张数，供 `opp_cards_json` 与 `opp_colors` |

### 落库与行数约束补充

1. **同源折算，不改 `deck_json` 外层结构**：将 `src-tauri/src/services/match_service.rs` 中 `effective_remaining` 拆出共享辅助函数（接收 `db`、`initial_deck`、`outside_library`、`raw_remaining`），`snapshot_from` 与 `build_match_record` 共用同一份折算；`deck_json` 仍保持 `{ initial, remaining, sideboard, commander }` 四键，仅将 `remaining` 换为折算后的准确值。
2. **行数封顶校验**：`match_state.rs` 955 → 956（≤ 960 封顶），`match_service.rs` 615 → 约 621（≤ 650 封顶），均不新增 `SIZE-002` 违规。
3. **回归测试补充**：在 `3c-1` 的 DB 回归测试中可顺带覆盖一条「异画抽牌后 `deck_json.remaining` 正确扣减」断言，或确保既有 4 项断言（`deck_json.remaining != initial`、`opp_cards_json` 非空、`opp_colors` 非空、首轮重放不写脏行）全部通过。

---

## 3. 推进放行

**同意进入 3c-1 实现**（按以上 6 字段清单补齐 `outside_library` 及 `build_match_record` 同源折算后完成 `3c-1` 验收与提交，随后按原计划顺序推进 `3c-2 → 3c-3 → 3c-4`）。
