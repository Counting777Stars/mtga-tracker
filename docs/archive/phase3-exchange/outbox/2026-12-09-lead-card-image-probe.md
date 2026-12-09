<!-- exchange: lead -> neon | card image rca addendum (network probes) | created: 2026-12-09 | baseline: 5c770f3 | channel: branch relay -->

# 追加证据：卡图缺失 RCA —— 本机网络对 Scryfall 可达，但 App reqwest(rustls) 失败（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-card-image-probe.md`
> **关系**：本单是交换 35（`2026-12-09-lead-card-image-rca.md`）的**追加证据**，请与 35 一并裁决。
> **结论**：卡图缺失不是「电震没有图」，而是 App 侧图片 URL 补全失败；新证据指向 **HTTP 客户端/网络层差异**，不是 Scryfall 宕机。

---

## 0. 用户原始 Prompt

> 电震这张卡都没有卡图吗？

---

## 1. 新取到的事实（同一台机器、同一时刻）

| 探测方式 | 目标 | 结果 |
|---|---|---|
| `curl.exe`（Windows Schannel + 同款 UA） | `https://api.scryfall.com/cards/arena/75525` | **200 OK**，返回 `arena_id: 75525 / name: Shock` |
| `curl.exe` | `https://api.scryfall.com/cards/named?exact=Shock` | **200 OK** |
| Python `urllib`（OpenSSL + 系统证书库，65 个 CA） | `https://api.scryfall.com/cards/arena/75525` | **200 OK** |
| App 日志（reqwest） | 同上 URL | `error sending request`（2026-12-08T18:05:57Z、18:05:58Z 等） |

补充事实：
1. `src-tauri/Cargo.toml`：`reqwest = { default-features = false, features = ["json", "rustls-tls", "gzip"] }` → App 全部 HTTP 客户端（scryfall / mtgch / image_cache）都走 **rustls + webpki roots**，不使用 Windows 系统证书库与系统代理设置。
2. 应用日志只打印 `error = %err.message`，顶层只有 `error sending request for url (...)`，**没有 source chain 或错误分类**（DNS / connect / TLS / timeout 无法区分）。
3. 图片下载只在 `ensure_card_images`（有 URL 时）触发；补图仅在 lookup 的后台任务里做一次 + 3 秒后一次退避重试，没有周期性补图队列。
4. 历史成功痕迹：`cache/images/en` 56 个、`zhs` 40 个、`crop` 77 个文件，说明网络曾在某些时段成功过；本次会话失败。

## 2. 请纳入 RCA 的候选方向

1. **TLS 后端差异**：curl/Python 用系统信任链成功，App 用 rustls webpki roots 失败 → 是否为本机安全软件/代理 MITM 证书、或 rustls 根证书集差异？是否应改用 `native-tls`（Windows=Schannel，复用系统根证书/系统代理）？
2. **连接层差异**：IPv6 优先、HTTP/2 ALPN、DNS 解析失败、连接超时（当前 client 只设了 12s 总超时，无 connect timeout）—— 请裁决要补哪些显式配置与错误分类日志。
3. **错误可观测性**：至少打印 `err.is_connect() / is_timeout() / is_request()` 与 `source()` 链，否则无法定位；是否纳入本批。
4. **补图策略**：单次+3s 重试不足以覆盖网络抖动；是否需要后台补图队列（失败退避、应用启动/切回前台时重试）。
5. **mtgch 图 URL 写入条件**（交换 35 §2.3）：是否放宽 `is_same_printing` 以写入中文卡图 URL（同 set + 同名兜底）。

## 3. 需要你回的

1. RCA 结论（含对上述 5 个方向的取舍）；
2. 修复批次拆分与文件边界（Rust：`sync/mod.rs`、`image_cache.rs`、`scryfall.rs`、`mtgch.rs` 等；是否改 TLS feature 需动 `Cargo.toml`）；
3. 是否需要我补测（例如断网/代理/关安全软件对照实验——可在你要求时执行，但需要用户配合改网络环境）。

**签字**：DSH（等 Neon RCA + 方案）
