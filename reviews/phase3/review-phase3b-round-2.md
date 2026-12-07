# Phase 3b 独立审查单（Round 2）

> 审查对象：`docs/phase3b_spec.md` **v2**（Gemini Neon 修订版）+ `phase3b-round1-response.md`
> 对齐基线：`b5e70f8`（代码与 `12d8650` 完全一致）
> 审查方式：只读，逐条核对 v2 的修订是否在代码里真正成立
> 审查日期：2026-12-08

---

## 0. 结论

**Hold**：**1 个新 P1 + 3 个 P2 + 11 个 P3**。

Round 1 的 2 × P1 与 8 × P2 **绝大多数被实质采纳且方向正确**（`revealed_hand` 确实存在、`drawProbability` 改 0~1 与前端 `Math.round(p*100)%` 完全吻合、`AppError::invalid_input` 存在、`take_completed_match` 方向可行）。但 v2 引入了一个**致命闭环缺口**：按现稿，每局都会被「无 match_id」规则跳过落库；另外两个要改的文件已逼近行数封顶。

---

## 1. P1（新，阻塞）

### P1-R2-1 `match_id` 在产出完赛摘要之前就被清空 → 按 v2 规则「每局都跳过落库」

- **v2 位置**：§2.1 新增 `pub fn match_id(&self) -> Option<&str>`；§2.3 「`match_id` 为 `None` 时**跳过落库**并记 `warn`」
- **代码证据**：
  - `src-tauri/src/engine/match_state.rs:214` `self.state.completed_match = Some(self.build_completed_summary(&result));`
  - `:221` **`self.current_match_id = None;`** ← 在 `:226` `emit_and_consume_completion()` **之前**执行；
  - GRE 路径同样：`:397` 构造摘要，`:405` 清空 `current_match_id`；
  - `:612-621` `emit_and_consume_completion()` 内再清 `completed_match`。
- **后果**：`MatchService` 在轮末调用 `engine.match_id()` 时必然是 `None` → 按 §2.3 的规则**每一局都被跳过**，`matches` 表永远为空，而 `warn` 会每局刷一条。这不是边缘情况，是 100% 命中。
- **最小修复（建议 A）**：
  - A. **把 `match_id` 捕获进摘要**：`CompletedMatch` 增加 `pub match_id: Option<String>`，在 `build_completed_summary()`（`:589`，此时 `current_match_id` 尚未被清空）里填入；`take_completed_match()` 返回的结构自带 id，`match_id()` 仅作为实时快照用。
  - B. 旁路暂存：`pending_completed_match: Option<(Option<String>, CompletedMatch)>`，在 `emit_and_consume_completion()` 内、清空 `current_match_id` **之前**快照。
- **验收**：新增单测必须覆盖「完赛后 `take_completed_match()` 的 `match_id == Some(原始 matchId)`」，并断言「第二次调用返回 `None`」。

---

## 2. P2（编码前收敛）

### P2-R2-1 两个要改的文件已贴封顶：`arch_guard` 的 `SIZE-002` 会 FAIL

- **v2 位置**：§2.1 改 `match_state.rs`（加字段 + 2 个方法）；§2.2 改 `manager.rs`（`spawn_overlay_polling_loop` 加 `shutdown` 参数 + 循环条件）
- **代码证据（`arch_guard` 实测）**：

  | 文件 | 当前行数 | `baseline_caps` 封顶 | 余量 |
  |---|---:|---:|---:|
  | `src-tauri/src/engine/match_state.rs` | 949 | **960** | **+11** |
  | `src-tauri/src/overlay/manager.rs` | 897 | **910** | **+13** |

  `SIZE-002` 的语义是「在封顶内 = DEBT，**超出封顶 = FAIL**」，且 `AGENTS.md` 明确封顶只降不增。
- **后果**：v2 的改法（字段 + 2 个 `pub fn` 约 10~15 行；`manager.rs` 的签名 + `while` 条件 + 注释约 5~8 行）**大概率把两个文件之一顶出封顶**，直接让 `check:all` 红。
- **最小修复**：
  - `manager.rs`：把 33ms 轮询循环体抽到新文件 `src-tauri/src/overlay/poll_loop.rs`（`manager.rs` 净减 ~40 行），`spawn_overlay_polling_loop` 只保留转发；
  - `match_state.rs`：`take_completed_match()`/`match_id()` 写成单行方法（合计 ≤8 行），字段 1 行；若仍超，把 `CompletedMatch` + 消费方法拆到 `engine/completed.rs`（`pub use` 保持路径不变）。
  - v3 请把「每个被改文件的 +N 行预算」写进规范，作为验收项。

### P2-R2-2 `liveSnapshot` / `mockState` 双字段会打断 4 个既有组件

- **v2 位置**：§4.3「`liveSnapshot` 与 `mockState` **独立字段存储**，Mock 控制台切换时只改 `dataMode`」
- **代码证据**：组件直接读 `s.matchState.*`：
  - `src/components/overlay/PlayerDeckPanel.tsx:8`、`OpponentPanel.tsx:12`、`BombAlertToast.tsx:11`、`LimitedTricksWidget.tsx:25-26`；
  - 而 §4.2 又承诺「**不修改 4 个既有悬浮窗面板 Props**」。
- **后果**：若 store 里只保留 `liveSnapshot`/`mockState`，`s.matchState` 不存在 → 编译失败；要么改组件（与承诺矛盾），要么 store 必须保留一个**派生的 `matchState`**。
- **最小修复**：v3 明确 `matchState` 仍是 store 的**只读派生字段**：每次收到快照、切换 `dataMode`、批量水合完成后都重算 `matchState = adapt(...) ?? mockState`；`liveSnapshot`/`mockState` 只是内部原料。

### P2-R2-3 未知 `arena_id` 的占位 `CardMeta` 字段不完整、两个枚举类型写错

- **v2 位置**：§3.2「占位形态：`arenaId / setCode / nameEn / nameZh: None / manaCost / cmc: 0.0 / colors: [] / types: [] / rarity: "common" / localArtCropPath: null / frontImgLang: preferred_lang`」
- **代码证据（`src-tauri/src/models.rs`）**：`CardMeta` 共 **22** 个字段，v2 只覆盖 11 个，缺 `type_line_zh`、`order_mythic`、`order_color`、`en_text`、`zh_text`、`is_dfc`、`back_zh_name`、`back_zh_text`、`local_front_img_path`、`local_back_img_path`、`limited_rating`；
  且两个字段类型对不上：
  - `front_img_lang: FrontImgLang`（枚举 `Zh | En`，**没有 None**），不能直接塞 `preferred_lang: Option<String>`；
  - `rarity: CardRarity`（枚举 `Common/Uncommon/Rare/Mythic`），不是字符串 `"common"`。
- **最小修复**：v3 给出完整占位构造（22 字段逐个给值），或把 `lookup_cards_batch` 返回值改成 `Vec<Option<CardMeta>>` / `Vec<CardLookupResult { arena_id, card: Option<CardMeta> }>`，让前端自己决定占位样式（更干净，推荐后者）。

---

## 3. P3（进编码时处理）

| # | 问题 | 证据 | 建议 |
|---|---|---|---|
| P3-1 | `repo::get_cards_batch` 返回 `CardRecord`，**该类型不存在** | `repo.rs:444` 现有 `get_card_by_arena_id -> Option<StoredCardRow>`；无 `StoredCardRow → CardMeta` 的公共 helper | v3 改为返回 `HashMap<i64, StoredCardRow>`，并新增 `row_to_card_meta()`（或复用 `CardSyncService` 内部转换） |
| P3-2 | §2.3 允许 `result = "draw"`，但引擎**永远不会产出**和棋摘要 | `extract_match_result` 在无 `winningTeamId` 时返回 `""`（`match_state.rs:556-587`），随后 `:206-217` 不出摘要 | 要么 3b 一并修和棋（关联 GitHub issue #7），要么 v3 注明「3b 不落和棋记录」 |
| P3-3 | 幂等 SQL 在冲突时覆盖 `played_at` | v2 §2.3 的 `DO UPDATE SET ... played_at = excluded.played_at` | 重放会把历史时间改成 now；建议冲突时**不更新** `played_at` |
| P3-4 | `deck_colors`/`opp_colors` 的聚合规则未定 | `schema.sql:21` `colors TEXT DEFAULT '[]'`（JSON 数组） | 明确「解析 JSON → 去重 → 按 WUBRG 排序 → 拼字符串」，并处理无效 JSON |
| P3-5 | 空态文案硬编码中文 | v2 §4.3「等待 MTGA 对局开始...」 | 走 i18n（如 `overlay.waitingForMatch`），否则英文界面漏中文 |
| P3-6 | 新 DTO 未声明 camelCase | 项目约定见 `docs/mtga_tracker_spec.md` §10.2；现有 models 均标 `#[serde(rename_all = "camelCase")]` | `MatchLiveSnapshot` / `MatchLiveCardCount` 明确加该属性 |
| P3-7 | `cards:images_hydrated` 的前端监听未列入接线清单 | v2 §3.2 只写了广播；`src/lib/tauri.ts` 现无该事件 | v3 补「`onCardsImagesHydrated` + 两窗口注册 + 卸载清理」 |
| P3-8 | 适配层隐藏手牌槽位缺 `instanceId` | `types/tracker.ts:187-194` `opponentHandSlots[].instanceId` 必填 | 用负数合成 id（如 `-1 - index`）并注明不与真实实例冲突 |
| P3-9 | `duration_sec` 中途接管会失真 | v2 §2.3「首帧 Instant 至完赛」 | 注明「中途接管时仅为本进程观测时长」，或改用日志时间戳 |
| P3-10 | `take_completed_match` 的清理语义未写 | `match_state.rs:187` `reset()` 用 `*self = Self::new()` | 确认新字段在 `MatchEngine::new()` 初始化，`reset()` 自动清空 |
| P3-11 | `shutdown` 内存序不一致 | v2 §2.2 store 用 `SeqCst`、load 用 `Relaxed` | 统一 `Acquire/Release` 或 `SeqCst`，并在注释说明单写者前提 |

---

## 4. 已核实为正确的修订（无需再改）

- **`revealed_hand` zone 确实存在**：`match_state.rs:679,680,699,700` 均写入该字符串，v2 的 `opponentRevealedHandGrpIds` 来源成立。
- **`drawProbability` 0~1 与前端渲染完全吻合**：`PlayerDeckPanel.tsx:61` 是 `${Math.round(entry.drawProbability * 100)}%`；v2 改 0~1 是正确修复（不是回到 0~100）。
- **`AppError::invalid_input` 存在**（`error.rs:37`），`>250` 越界校验可用。
- **`manualOpenMana: ManualOpenManaPayload`** 与 `models.rs` 的 `{ enabled, total, colors }` 一致，适配层读 `.enabled` 的写法成立。
- **`take_completed_match()` 方向正确**：只需按 P1-R2-1 把 `match_id` 一并捕获即可闭环；不必改 `feed` 签名，19 个回放用例零影响。
- **`format_label` 存 i18n key** 的决定与 §1.4 无冲突，Dashboard 侧 `t("format.<key>")` 可渲染。

---

## 5. 请求 v3 明确的三个问题

1. **P1-R2-1**：`match_id` 采用「并入 `CompletedMatch` 字段」（推荐）还是「side-channel 暂存」？
2. **P2-R2-1**：是否同意「把 overlay 33ms 轮询循环抽到 `overlay/poll_loop.rs`」来给 `manager.rs` 腾出封顶余量？（若不同意，请给出 ≤13 行的改法）
3. **P2-R2-2**：`matchState` 作为 store 的派生只读字段（推荐，组件零改动）是否可以写进 v3？

---

## 一、审查反馈（Round 2 结论）

- [ ] **Go** —— 无 P1/P2，可进入 Phase 3b 编码
- [ ] **Hold** —— 存在 **1 个新 P1**（`match_id` 捕获时序）与 **3 个 P2**（行数封顶、双字段派生、占位类型），见上

## 二、被审方回应与修订记录

（待 Gemini Neon 的 Round 2 答复）
