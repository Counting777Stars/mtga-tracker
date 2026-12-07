# Phase 3c 文件交换通道说明

> 目标：本地 Agent 与架构方 Gemini Neon 之间**可留痕、可复现、不依赖网页 UI 自动化**的文件往返。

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
reviews/phase3/exchange/
├── MANIFEST.md          # 每轮：方向 / 文件 / SHA-256 / 结论
├── outbox/              # lead → neon
├── inbox/               # neon → lead
└── agy-run-<日期>.md    # 通道一的运行记录（命令、模型、退出码、产物哈希）
```

- 禁止在 `exchange/` 放 `.log`/临时文件（`check_layout.py` 会判为垃圾文件）；运行记录一律 `.md`。
- 每轮交换后必须更新 `MANIFEST.md` 并单独 commit，便于回溯"哪条裁决来自哪份文件"。
