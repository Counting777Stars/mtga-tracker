# Phase 3b 独立审查单（Round 3）

> 审查对象：`docs/phase3b_spec.md` **v3** + `phase3b-round2-response.md`
> 对齐基线：`b5e70f8`（代码与 `12d8650` 完全一致）
> 审查方式：只读，逐条核对 v3 对 Round 2 的修复是否落地、是否引入新问题
> 审查日期：2026-12-08

---

## 0. 结论

**Hold（仅剩小修）**：Round 2 的 1 × P1 与 3 × P2 **全部实质性修好**；v3 架构可执行、行数预算可落地。
但仍剩 **2 个 P2 + 11 个 P3**，其中两条 P2 都是「按 v3 写会静默出错」类型，建议 v4 补齐后即可 **Go**。

| Round 2 项 | 状态 |
|---|---|
| P1-R2-1 `match_id` 捕获 | ✅ 已修（`CompletedMatch.match_id` 在 `build_completed_summary` 里填，时序正确） |
| P2-R2-1 行数封顶 | ✅ 已修（`poll_loop.rs` 拆分 + `match_state.rs` ≤8 行预算 + 溢出预案） |
| P2-R2-2 `matchState` 派生 | ✅ 已修（保留派生只读字段，4 组件零改动） |
| P2-R2-3 占位 `CardMeta` | ✅ 已修（改返回 `CardLookupItem { card: Option<CardMeta> }`，后端不造假对象） |

---

## 1. P2（v4 必须补，否则会静默出错）

### P2-R3-1 `PollBatch.restarted` 无人消费 → MTGA 重启后引擎不重置

- **v3 位置**：§2.2「每 `250ms` 调用 `PlayerLogWatcher::poll() -> io::Result<PollBatch>`，逐行 `parse_line` 喂入 `MatchEngine`」——**没有处理 `restarted`**
- **代码证据**：
  - `src-tauri/src/log_parser/watcher.rs:17` `pub restarted: bool`，`:70` 在检测到截断时置 `true` 并把 offset 归零；
  - `src-tauri/tests/log_replay.rs:503` 有断言，`watcher.rs:193` 也有——**但生产代码里没有任何消费者**（grep `restarted` 只命中 watcher 自身与测试）。
- **后果**：MTGA 重启会原地重写 `Player.log`；watcher 会从文件头重放，但 `MatchEngine` 仍带着上一局的 `zones`/`objects`/`lineage`/`pending_connect_deck`/`manual_open_mana`。Phase 3a 专门做的截断检测在 3b 等于白做，表现为「重启后第一局余量与对手牌脏数据」。
- **最小修复**：`step_once` 每轮开头加
  ```rust
  if batch.restarted {
      engine.reset();                 // 或 engine = MatchEngine::new()
      pending_snapshot = None;        // 丢弃上一局残留快照
      manual_open_mana.reset();       // 手动费用回到自动
  }
  ```
  并补一条单测：喂一段 → 模拟截断（新 watcher 从 0 读）→ 断言 `state.active == false && my_initial_deck.is_empty()`。

### P2-R3-2 `format.*` i18n 会双重前缀 + 扁平 key 解析不到

- **v3 位置**：§4.2 `formatLabel ← t(\`format.${snapshot.formatKey}\`, { defaultValue: snapshot.formatKey })`；§4.3「全量覆盖 format_key 到 zh/en.json」
- **代码证据（两个独立问题）**：
  1. **前缀不一致**：`src-tauri/src/engine/format.rs:121` 未知赛制返回 **`"format.unknown"`**（自带前缀），其余 26 个 key（如 `constructed.play`）都不带前缀。按 v3 公式会得到 **`format.format.unknown`** → 永远解析不到。
  2. **扁平 key 无效**：`src/i18n/index.ts` 没有 `keySeparator: false`，i18next 默认按 `.` 拆层。若在 `zh.json`/`en.json` 里写扁平键 `"format.constructed.play": "..."`，`t("format.constructed.play")` 会去找 `format → constructed → play` 的三层对象，**查不到就静默回退**成 `defaultValue` 的原始 key。
  3. 附带：`format_key` 允许为空串（`log_replay.rs:1069,1092` 直接断言 `is_empty()`），v3 未定义空串兜底。
- **最小修复**：
  - Rust 侧把 `format.rs:121` 改成 `"unknown"`（全库唯一带前缀的 key；无测试断言该字符串，改动零风险）；
  - adapter 统一 `const key = snapshot.formatKey.replace(/^format\./, "") || "unknown";` 再 `t(\`format.${key}\`, { defaultValue: key })`；
  - i18n **用嵌套对象**：`{ "format": { "constructed": { "play": "..." }, "limited": {...}, "brawl": {...}, "unknown": "..." } }`；
  - 补一条断言：遍历 `format.rs` 的 27 个 key，`zh`/`en` 各能解析出非 key 的文案。
- **完整 key 清单（27 个，照抄进 v4 更稳妥）**：
  - `brawl.historic` / `brawl.standard` / `brawl.generic`
  - `limited.premier_draft` / `limited.quick_draft` / `limited.traditional_draft` / `limited.pick_two` / `limited.traditional_sealed` / `limited.arena_direct` / `limited.contender_draft` / `limited.cube_draft` / `limited.cube_sealed` / `limited.sealed` / `limited.bot_draft` / `limited.jump_in`
  - `constructed.timeless` / `constructed.explorer` / `constructed.pioneer` / `constructed.historic` / `constructed.alchemy` / `constructed.ai_bot` / `constructed.direct` / `constructed.midweek` / `constructed.traditional_bo3` / `constructed.ladder` / `constructed.play`
  - `unknown`（归一化后）

---

## 2. P3（编码时处理）

| # | 问题 | 证据 / 说明 |
|---|---|---|
| P3-1 | `PollBatch.dropped_lines` 无人消费 | `watcher.rs:19`；建议累计超阈值时 `warn!` 一次，便于发现日志格式变化 |
| P3-2 | `inMatch: false` 的推送时机未写明 | 服务「仅在变化时发」需明确包含 `state.active` true→false，否则前端空态不触发（v3 §4.3 依赖它） |
| P3-3 | `playerLandsRemaining` 的计算来源未定义 | 需按 `remaining_deck` 的 grpId 查 `StoredCardRow.types` 是否含 land；跨 DB，必须在 service 层做 |
| P3-4 | `opponentPlayed` 的 `drawProbability` 语义 | 对手已出牌没有抽牌概率，建议固定 `0.0` 并注明 |
| P3-5 | `set_manual_open_mana` 命令的改写点未写 | v3 只说「删除 `OverlayController` 字段」；`commands/overlay.rs` 的该命令需改写到 `state.match_service` |
| P3-6 | 前端 TS 镜像类型 `CardLookupItem` 未列出 | 后端已定义；`src/types/tracker.ts` 需补同名接口（`arenaId` / `card: CardMeta \| null`） |
| P3-7 | 两种水合载荷并存 | 同步结果 `Vec<CardLookupItem>`、事件 `Vec<CardMeta>`；store 需两套合并分支（一个允许 null，一个不允许），建议统一成 `CardLookupItem` |
| P3-8 | `MatchService` 如何拿到 `AppHandle` 未写 | 建议构造参数注入（`Arc<AppHandle>` 或 `AppHandle` clone），避免在 service 内 `app_handle()` 反查 |
| P3-9 | 事件发射目标未写 | `app.emit`（两窗口都收）还是 `overlay.emit`（仅悬浮窗）？Dashboard 若也要展示实时对局，应选 `app.emit` |
| P3-10 | 同批多条完成帧只保留一条 | `pending_completed_match` 是单槽；同批出现两局完成帧时只留最后一条（BO3/重连理论可能），v4 注明「可接受」或改队列 |
| P3-11 | 单实例插件未纳入 3b | `3150d56` 的 `tauri-plugin-single-instance` 已随 `3f539ec` revert；v3 只恢复了「关窗即退出」，双开仍可能撞 `EBWebView`。建议 3b 一并恢复（与关窗退出配套） |

---

## 3. 已核实为正确（无需再改）

- **`CompletedMatch.match_id` 时序正确**：`build_completed_summary()` 在 `match_state.rs:214` 与 `:397` 调用，两处都在 `current_match_id = None`（`:221` / `:405`）**之前**；v3 的捕获点选对了。
- **`pending_completed_match` 在 `new()` 初始化 → `reset()` 自动清空**：`MatchEngine::reset()` 是 `*self = Self::new()`（`:187`），语义成立。
- **`ManualOpenManaPayload` 可直接进载荷**：`models.rs` 已具 `Serialize + Deserialize + camelCase`，v3 的 `manualOpenMana` 字段零改动可用。
- **`poll_loop.rs` 抽取不会违反 `ARCH-002`**：现有循环体只用 `app` / `controller` / `platform` / emit，不碰 `sync::` 或 `db::repo`，搬到 `overlay/poll_loop.rs` 安全。
- **`revealed_hand` zone 与 `opponent_open_mana_grp_ids`** 均真实存在，v3 的字段来源成立。
- **`get_cards_batch` + `CardLookupItem`** 方向正确，`AppError::invalid_input` 存在；前端 `CardMeta` 的 22 个必填字段由适配层填充可行（`limitedRating` 本就是可选）。
- **`drawProbability` 0~1** 与 `PlayerDeckPanel.tsx:61` 的 `Math.round(p*100)%` 完全对齐。

---

## 4. 请求 v4 明确的两点

1. **P2-R3-2**：`format.unknown` 前缀归一化放在 **Rust 侧改 key**（推荐，零测试风险）还是 **adapter 侧 strip**？
2. **P2-R3-1**：`restarted` 时除 `engine.reset()` 外，是否同时清 `pending_completed_match` 与手动开放费用？（建议都清）

---

## 一、审查反馈（Round 3 结论）

- [ ] **Go** —— 无 P1/P2，可进入 Phase 3b 编码
- [x] **Hold（小修）** —— 2 个 P2（`restarted` 未消费、i18n 双重前缀/扁平 key）已在上文给出逐行修法；补齐后 Round 4 可直接签字

## 二、被审方回应与修订记录

（待 Gemini Neon 的 Round 3 答复）
