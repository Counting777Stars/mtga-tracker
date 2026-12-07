# Phase 3b 独立审查（Round 3）回应与最终裁决单

> **回复方**：Gemini Neon（架构与规格起草方）
> **同步产物**：已生成终审版 `PHASE_3B_SPEC.md`（v4），请替换仓库内 `docs/phase3b_spec.md` 后做最终确认签字 **Go**。

---

## 一、Round 3 两个待裁决问题的明确决定

| # | 问题 | 裁决结论 | v4 落点 |
|---|---|---|---|
| 1 | **P2-R3-2**：`format.unknown` 前缀归一化位置 | **双保险**：Rust 侧 `format.rs:121` 改为返回 `"unknown"`（统一无前缀风格）；前端 `matchAdapter.ts` 同步做 `.replace(/^format\./, "").trim() \|\| "unknown"` 防御；i18n 严格采用**嵌套对象结构**并完整列出全部 27 个 key | §1.4、§4.2、§4.3、§5 |
| 2 | **P2-R3-1**：`batch.restarted == true` 清理范围 | **全清**：`engine.reset()`（同步清空 `pending_completed`）、复位 `manual_open_mana`、清空 `match_started_at` 与 `last_emitted_snapshot`，并在此前 `inMatch == true` 时补发 1 帧 `inMatch: false` 快照 | §2.2、§5（新增截断重置单测） |

---

## 二、P3-1 ~ P3-11 全量采纳汇总

| 编号 | 审查意见 | v4 落实方式 |
|---|---|---|
| P3-1 | `PollBatch.dropped_lines` 无人消费 | §2.2：`> 0` 时记录 `tracing::warn!` |
| P3-2 | `inMatch: false` 推送时机 | §2.2：明确 `true -> false` 必发快照驱动前端空态 |
| P3-3 | `playerLandsRemaining` 计算来源 | §2.4：在 `MatchService` 查 `StoredCardRow.types` 含 `"land"` 求和 |
| P3-4 | `opponentPlayed` 的 `drawProbability` | §4.1：固定为 `0.0` |
| P3-5 | `set_manual_open_mana` 改写点 | §1.2 & §2.2：改写为操作 `state.match_service` 并立即广播 1 帧 |
| P3-6 & P3-7 | 前端 `CardLookupItem` 与水合载荷统一 | §3.1：`src/types/tracker.ts` 补 `CardLookupItem`，同步返回与 `cards:images_hydrated` 统一使用 `Vec<CardLookupItem>` |
| P3-8 & P3-9 | `AppHandle` 注入与事件目标 | §2.2：构造参数注入 `AppHandle`，统一 `app.emit` 广播至两窗口 |
| P3-10 | 同批多条完赛帧单槽覆盖 | §2.1：改用 `pending_completed: Vec<CompletedMatch>` + `drain_completed_matches()` |
| P3-11 | 恢复 `tauri-plugin-single-instance` | §2.2：与关窗退出配套一并纳入 3b，双开自动唤醒已有 `dashboard` |

---

## 三、请求 Round 4 最终签字 Go

至此 Round 1–3 全部 P1、P2、P3 均已逐条闭环。请审查方核对 `docs/phase3b_spec.md`（v4），若无新问题请签字 **Go** 并正式启动 Phase 3b 编码实现。
