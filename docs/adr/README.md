# ADR 索引（Architecture Decision Records）

> 本目录沉淀**不可轻易推翻**的架构决策与不变量。新决策一律先开 RFC Issue（GitHub Issue）走 Mutual Go，
> 通过后新增 ADR 而不是改旧 ADR 的结论；旧 ADR 只能被标记 `Superseded by ADR-xxx`。

## 状态约定

| 状态 | 含义 |
|---|---|
| `Proposed` | RFC 讨论中，尚未生效 |
| `Accepted` | 已 Mutual Go 且已合入 `main`，是当前约束 |
| `Superseded by ADR-xxx` | 被新决策取代，保留历史 |
| `Deprecated` | 不再适用但暂未取代 |

## 已完成

| ADR | 决策 | 状态 | 关联 |
|---|---|---|---|
| [ADR-001](ADR-001-overlay-click-through.md) | 悬浮窗穿透 / 焦点 / 热区 / DPI 机制：原生穿透单一路径 + show 侧 VISIBLE 缓存同步 + EXSTYLE 自证 | Accepted | Issue #15 迁移前提；Batch 2C-2 `5d88150` |
| [ADR-002](ADR-002-card-image-sync.md) | 卡图三层同步与 P2-1/P2-2 不变量：中文严格同印制、英文/裁切图可同名兜底、请求必须带 `default-tls`+`system-proxy` | Accepted | IMG-1 `1baca89`、IMG-2 `b880d67` |
| [ADR-003](ADR-003-opponent-count.md) | 对手计数口径：同帧最大并存实例数（信息论下界）+ 前端 `Math.max` 合并；×N = 已证实并存张数上界 | Accepted | FIX-OPP-COUNT `696862a`、`e8c16f7`、`5042264` |
| [ADR-004](ADR-004-phase4-prediction-and-meta-data.md) | Phase 4 威胁预测 IPC 契约（轻量信封 + 重数据走独立命令）、威胁互动区内嵌 `OpponentPanel`（不新增锚点）、17Lands 评分显式触发/TTL/12 天 embargo、4B Meta 静态快照来源与托管（4B-1 修订：仅 MTGTop8、5 赛制、manifest-first） | Accepted | Issue #53（Mutual Go 2026-12-10）、Issue #96（Mutual Go 2026-12-11）、Phase 4A-1 |

## 新增 ADR 的流程

1. 在对应 Issue（`tier-2-rfc` / `status:rfc-review`）里写清 Context / Decision / Consequences 草案；
2. Neon 独立审查 + DSH 独立审查 → Mutual Go；
3. 新增 `docs/adr/ADR-<三位序号>-<kebab-slug>.md`（模板见下），PR 合入；
4. 若改动影响 `AGENTS.md` 红线或 `arch_guard` 规则，必须在同一 PR 内同步更新（属 Tier 2）。

## 模板

```markdown
# ADR-xxx：标题

- 状态：Proposed / Accepted
- 日期：YYYY-MM-DD
- 关联：Issue #N / commit / PR
- 影响层级：Tier 1 / Tier 2（若涉及 Tier 2 必须注明）

## Context（为什么必须做决定）

## Decision（决定了什么）

## Consequences（后果、红线、禁止事项）

## References（源码、测试、历史交换/取证）
```

## 与历史归档的关系

Phase 3 的 60+ 轮 exchange 通道记录已封存于
[`docs/archive/phase3-exchange/`](../archive/phase3-exchange/README.md)（只读历史，含原始 SHA-256 清单）。
本目录的 ADR 是从那些讨论里提炼出的结论，两者冲突时以 ADR + 当前代码为准。
