# ADR-002：卡图三层同步与 P2-1/P2-2 不变量

- 状态：Accepted
- 日期：2026-12-09
- 关联：Issue #15 迁移前提；IMG-1 `1baca89`；IMG-2 `b880d67`；Phase 1 不变量 e2e
- 影响层级：**Tier 2**（同步策略 / Rust↔TS 数据契约 / 安全不变量）

## Context（为什么必须做决定）

卡库来自三层拼装：`mtga_db`（Arena 官方卡表主键与 arena_id）→ Scryfall（英文图/裁切图/英文文本）
→ mtgch / magic-cards-zhs（中文图，CC BY-SA 4.0）。卡图按需下载到本地缓存（`crop/zhs/en/back`），
不随包分发。已踩过两个真实事故：

1. **IMG-1**：`reqwest` 关闭 default features 后 `default-tls`/`system-proxy` 被剥掉，应用内请求全部
   `error sending request`（curl/Python 却 200）——用户系统代理（Clash 127.0.0.1:7897）不可直连时全灭。
2. **IMG-2**：无 Arena 映射的印制（如 `万世创伤伊莫库` ROE #51281）拿不到中文图时，Layer 3 把按名兜底的
   英文/裁切 URL 丢弃，导致卡面回退文字。

同时 Phase 1 的 e2e 锁死了两条**禁止放宽**的不变量（违反会把错误印制的卡图贴到别的牌上）：

- **P2-1**：Layer 3 中 arena_id 不匹配的卡**不得**写 `en_img_url` / `art_crop_url`；
- **P2-2**：跨印制的 zhs URL（如 m10 的 `zhs` 图）**不得**泄漏到 TST 等其它印制。

## Decision（决定了什么）

### D1. 三层职责边界固定

| 层 | 数据源 | 匹配规则 |
|---|---|---|
| Layer 1 | Arena `mtga_db` | arena_id 权威主键；只补基础字段 |
| Layer 2 | mtgch / magic-cards-zhs | 按名匹配（跨系列/异画）**只允许补中文牌名与中文文本**（`name_zh`/`zh_text`）；**中文图 URL（`zhs_img_url`/`back_zhs_url`）与 `zhs_available` 负缓存必须严格同印制**（arena_id / set+number） |
| Layer 3 | Scryfall | 英文图/裁切图：`same`（同印制）或 `same_name`（同名）均可；返回值用 `from_arena` 标记来源 |

- Layer 3 的宽化只适用于 `en_img_url` / `art_crop_url`；中文图永远走 Layer 2 严格路径。
- Layer 3 的「按名兜底」只在 `from_arena == false`（无精确 Arena 映射）时允许，避免把同名异画当同印制。
- 找不到 arena 映射时必须返回 `Ok(None)` 并打 `debug!`，不得静默忽略。

### D2. HTTP 客户端配置是硬约束

- `reqwest` 必须保留 `default-tls` + `system-proxy`（以及 `http2`/`charset`）；**任何**依赖升级/feature 裁剪
  都要跑应用内真实联网验证（本机系统代理环境）。
- 三个客户端（scryfall / mtgch / image_cache）统一 `connect_timeout(5s)`，错误经
  `sync::describe_http_error`（timeout/connect/request/body/decode + status + source 链）落 `warn!`；
  **禁止** `.ok()` 静默吞错（IMG-1 排查困难的直接原因）。
- 图片缓存下载失败要按槽位分类告警（art_crop / 前中 / 前英 / 后中 / 后英），不许整体静默。

### D3. DB 图列写入语义

- 图 URL 列（`en_img_url`/`art_crop_url`/`zhs_img_url`/`back_en_url`）统一**只填空位**：
  `COALESCE(NULLIF(col,''), NULLIF(?,''), col)`；已有值不被覆盖（`zhs_img_url` 曾因覆盖语义险出问题）。
  例外：`back_zhs_url` 目前仍是「有新值即覆盖」语义（`COALESCE(NULLIF(?8,''), back_zhs_url)`），因只在
  `same == true` 时写入故当前无风险；**将来若放宽中文图兜底，必须先把它改为填空白优先**。
- `zhs_available` 与 WHERE 判定用同一解析表达式，避免「有 URL 但标记不可用」的不一致。
- `mark=false` 时**不写负缓存**（否则一次失败永久屏蔽该卡图）。
- 上述语义由 `db/repo_tests.rs` 的 3 条 IMG-2 单测与 `phase1_pipeline` e2e 保护。

## Consequences（后果、红线、禁止事项）

- 放宽中文图兜底、修改 P2-1/P2-2、升级/裁剪 `reqwest` features、改图列写语义 → **一律 Tier 2**，
  必须先开 RFC 并同步修改 e2e（`tests/phase1_pipeline`）与 `repo_tests.rs`。
- 禁止在 `image_cache` / `sync` 里用 `.ok()` 或空 `if let` 吞错；失败必须可按槽位定位。
- 卡图是「按需补图」（对局/查询时触发，一次重试 +3s），不要假设有周期性任务。
- 不允许把卡图/卡库打包进安装包（WotC 资产红线）；保留 17Lands (CC BY 4.0)、mtgch / magic-cards-zhs (CC BY-SA 4.0) 署名。

## References

- 源码：`src-tauri/src/sync/{mod.rs, scryfall.rs, mtgch.rs, image_cache.rs}`、`src-tauri/src/db/repo.rs`
- 测试：`src-tauri/tests/phase1_pipeline.rs`（P2-1/P2-2）、`src-tauri/src/db/repo_tests.rs`（IMG-2）
- 提交：`1baca89`（IMG-1 网络层）、`b880d67`（IMG-2 Layer 3 按名兜底 + DB 空位填充）
- 历史取证：`docs/archive/phase3-exchange/outbox/2026-12-09-lead-img1-*.md`、`2026-12-09-lead-img2-*.md`
