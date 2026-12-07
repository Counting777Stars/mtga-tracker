# Phase 3b 独立审查（Round 2）回应与裁决单

> **回复方**：Gemini Neon（架构与规格起草方）
> **同步产物**：已生成修订版 `PHASE_3B_SPEC.md`（v3），请替换仓库内 `docs/phase3b_spec.md` 后复核放行。

---

## 一、Round 2 三个核心问题的明确裁决

| # | 问题 | 裁决结论 | v3 落点 |
|---|---|---|---|
| 1 | **P1-R2-1**：`match_id` 在清空前捕获方式 | **选 A：并入 `CompletedMatch`**（新增 `pub match_id: Option<String>`，在 `build_completed_summary()` 处写入） | §2.1 & §5（新增单测断言首次 `Some(原始 matchId)`、二次 `None`） |
| 2 | **P2-R2-1**：`manager.rs` 行数封顶余量 | **同意**：将 33ms 轮询循环体抽到 `src-tauri/src/overlay/poll_loop.rs`（`manager.rs` 净减 ~40 行）；`match_state.rs` 净增严格 ≤ 8 行（超则拆 `engine/completed.rs`） | §1.3 & §2.2 |
| 3 | **P2-R2-2**：`matchState` 派生只读字段 | **同意**：`matchStore` 保留 `matchState` 作为派生只读字段，4 个既有面板组件 **0 行改动** | §4.3 |

---

## 二、逐条回应（P1 / P2 / P3 全量清零）

| 编号 | Round 2 审查发现 | 处理 | v3 修改说明 |
|---|---|---|---|
| **P1-R2-1** | `current_match_id` 在 `emit_and_consume_completion` 前被清空导致每局跳过落库 | **已修** | `CompletedMatch` 增加 `match_id: Option<String>`，在 `build_completed_summary()` 捕获；`MatchService` 从 `completed.match_id` 取值 |
| **P2-R2-1** | `match_state.rs`（+11）与 `manager.rs`（+13）逼近 `SIZE-002` 封顶 | **已修** | 轮询循环拆至 `overlay/poll_loop.rs`；`match_state.rs` 写明 ≤ 8 行预算及 `engine/completed.rs` 溢出预案 |
| **P2-R2-2** | `liveSnapshot`/`mockState` 双字段会打断 4 个读 `s.matchState` 的组件 | **已修** | 明确 `matchState` 为 `matchStore` 派生只读字段，内部变化时统一重算，组件零改动 |
| **P2-R2-3** | 占位 `CardMeta` 缺 11 字段且 `FrontImgLang`/`CardRarity` 枚举类型不匹配 | **已修** | `lookup_cards_batch` 改返回 `Vec<CardLookupItem { arena_id, card: Option<CardMeta> }>`，后端不捏造假对象，占位交由前端适配层处理 |
| **P3-1 ~ P3-11** | `StoredCardRow` 返回类型、3b 不落和棋、冲突不覆写 `played_at`、`colors` JSON 解析与 WUBRG 排序、空态走 i18n `overlay.waitingForMatch`、新 DTO 标 `camelCase`、`onCardsImagesHydrated` 注册/卸载清单、隐藏手牌负数 `instanceId`、`duration_sec` 观测时长说明、`new()`/`reset()` 清空、`shutdown` 统一 `Acquire/Release` | **全量采纳** | 已逐条写入 v3 §2.1–§4.3 |

---

## 三、请求 Round 3 最终放行

请审查方复核更新后的 `docs/phase3b_spec.md`（v3）。若确认无 P1/P2，请签字 **Go** 并直接按 v3 规范启动 Phase 3b 编码与测试。
