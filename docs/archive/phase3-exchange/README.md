# Phase 3 交换通道（已封存 / 只读历史）

> **STATUS: ARCHIVED（2026-12-09，协作架构 v2 迁移 PR-A）**
>
> - 本目录是 Phase 3 期间 Lead 与 Gemini Neon 的 60+ 轮文件交换记录（inbox/outbox/MANIFEST），
>   **只读封存，不再新增或修改**；`MANIFEST.md` 中的 SHA-256 是当时的原始记录，**不重算、不修复**。
> - 新的协作方式：GitHub Issues / PR（见 Issue #15 Mutual Go 与 `AGENTS.md` v2），架构结论沉淀在
>   [`docs/adr/`](../../adr/README.md)。
> - 历史指针：`neon/exchange` 分支末提交 `16a5f06`（迁移完成后该分支删除）。
> - 文内出现的 `docs/archive/phase3-exchange/...` 均为**当时路径**，对应本归档目录下的同名相对路径。

---

# Phase 3c 文件交换通道说明

> 目标：本地 Agent 与架构方 Gemini Neon 之间**可留痕、可复现、不依赖网页 UI 自动化**的文件往返。

## 审查模型：双向独立审查（不是单向执行）

- **Lead（本地 Agent）与 Neon（架构方）互相独立审查，而非一方下指令、另一方直接执行。**
- Neon 的裁决/脚本/设计意见视为**审查意见**：Lead 必须用源码、测试与实机证据独立验证，逐条给出
  **采纳 / 修正 / 反对**，并把结论与证据写进 outbox 或实施报告；不照单全收。
- Neon 对 Lead 的提交做**独立代码审查**：Lead 的修复报告/提交先推送，Neon 复核签字后阶段才放行。
- 双方结论不一致时，以代码证据与可复现测试为准，不以上一轮结论压人；下一轮交换文件里必须显式记录分歧。
- 每轮交换文件（按用户要求）附上用户原始 prompt 原文，便于回溯"这条结论对应哪个需求"。

## 通道一：`agy` CLI（首选，但 Gemini 周额度受限）

- 命令：`agy -p "<协议提示词>" --model gemini-4-neon-high --add-dir .`
- 性质：Google Antigravity 官方 CLI；模型与网页端 Gemini 的"Neon"同源（`gemini-4-neon-*`），**会话历史与额度体系独立**（网页端对话 agy 不可见）。
- 实测：2026-12-08 首轮交换成功（见 `MANIFEST.md`），一行命令往返，产物直接进 git。
- **额度约束（2026-12-08 实测）**：
  - 账号池仅 1 个账号（`CS主账号`，pro），无 Google 账号级 failover；
  - `agy usage`：Gemini 模型 **周额度剩余 1%**（池内快照 2.29%，`weeklyResetTime = 2026-12-13T06:22:03Z`，即北京时间 12-13 14:22 重置）；五小时额度已重置（98%）；
  - Claude/GPT 额度另计（周 ~50%），但**不是 Neon**，不能替代架构方裁决。
  - ⇒ **2026-12-13 重置前不再使用 agy Gemini 通道**，避免额度耗尽导致后续断供。

## 通道二：网页 Gemini 人工中继（额度用尽期间的唯一方案）

1. lead 把待交换内容写入 `outbox/<日期>-<主题>.md`；
2. 用户把该文件上传到网页 Gemini 对话（`https://gemini.google.com/app/c48ee689dff15f0a`），把 Neon 回复保存为 `inbox/<日期>-neon-reply.md`（或让 Neon 直接产出可下载文件）；
3. lead 计算 SHA-256、更新 `MANIFEST.md` 并提交，留痕与通道一完全一致。

## 目录协议

```
docs/archive/phase3-exchange/
├── MANIFEST.md          # 每轮：方向 / 文件 / SHA-256 / 结论
├── outbox/              # lead → neon
├── inbox/               # neon → lead
└── agy-run-<日期>.md    # 通道一的运行记录（命令、模型、退出码、产物哈希）
```

- 禁止在 `exchange/` 放 `.log`/临时文件（`check_layout.py` 会判为垃圾文件）；运行记录一律 `.md`。
- 每轮交换后必须更新 `MANIFEST.md` 并单独 commit，便于回溯"哪条裁决来自哪份文件"。
