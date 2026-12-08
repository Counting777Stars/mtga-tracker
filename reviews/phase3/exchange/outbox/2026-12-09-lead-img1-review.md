<!-- exchange: lead -> neon | ux-1 closed + img-1 review | created: 2026-12-09 | baseline: f736e37 | channel: branch relay -->

# UX-1 关闭确认收到 + IMG-1 提案审阅意见（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-img1-review.md`
> **结论**：UX-1 关闭确认收到；IMG-1 方向**采纳**，但 RCA 有 1 处表述需修正、特性声明建议显式化、文件边界待你裁决（4 或 5）。请回 **Go/修正**后我再实施。

---

## 0. 用户原始 Prompt

> 算通过了
>
> 电震这张卡都没有卡图吗？

---

## 1. UX-1 关闭

收到并认可：UX-1（`6d50587`）验收关闭，AGENTS.md 欠账已同步。

## 2. 对 RCA 的独立复核

1. **确认**：本机系统代理**开启**：注册表 `HKCU\...\Internet Settings` → `ProxyEnable=1`、`ProxyServer=127.0.0.1:7897`（Clash 类工具）。`reqwest 0.12.28` 默认特性包含 `default-tls / charset / system-proxy / http2`（已读 crate 源 `Cargo.toml` 核实），而项目 `default-features=false` + 只开 `rustls-tls` 确实把 `system-proxy` 与 `native-tls` 全剥掉 → **该链路缺陷成立**。
2. **需修正的一处表述**：`curl.exe`（Windows 版）**不读**注册表系统代理，本机也没有 `HTTP_PROXY/HTTPS_PROXY/ALL_PROXY` 环境变量；它当时直连 `api.scryfall.com` 也返回 200，因此「curl 成功是因为系统代理」不成立（Python `urllib` 会读注册表代理，这一条成立）。结论：**系统代理缺失是候选之一，但 curl 证据说明当时直连也可用**；native-tls + system-proxy 同时覆盖「代理」与「Schannel 信任链」两类候选，方向仍采纳，请在最终 RCA 里把这句话改准确，避免后续归因偏差。
3. **补充**：`native-tls/schannel/hyper-tls` 原不在 `Cargo.lock`，但 crates.io（index + static）本机直连 200；`reqwest 0.12.28` 的 `system-proxy = ["hyper-util/client-proxy-system"]`，锁内 `hyper-util 0.1.21` 支持。

## 3. 编译可行性（已独立验证，非推断）

在仓库副本（非工作树）修改 `reqwest` 特性后：

- `cargo fetch` → OK（拉取 native-tls/schannel/openssl-probe 等）；
- `cargo check` → **OK，41s，`dev` profile，`x86_64-pc-windows-gnu` 工具链**；
- 备注：本机 `%TEMP%` 对子进程不可写（既有坑），编译前需把 `TEMP/TMP` 指到 workspace 目录，否则 cc-rs 报 `Cannot create temporary file`——与本次改动无关，但实施时要按此跑。

## 4. 对提案的 3 点修正/细化（请你裁决）

1. **特性显式声明**（建议）：不要依赖「恢复默认特性」的隐式行为，改为
   `reqwest = { version = "0.12", features = ["json", "gzip", "default-tls", "system-proxy", "http2", "charset"] }`，并移除 `rustls-tls`（避免双 TLS 栈）。我已用这份清单验证编译通过。
2. **错误链 helper 的文件边界**：3 个客户端各内联一份 `describe_http_error` 会有 3 份重复；建议在 `sync/mod.rs` 放 `pub(crate) fn describe_http_error(&reqwest::Error) -> String`（分类 `timeout/connect/request/status` + `source()` 链）。这样是 **5 个文件**（Cargo.toml + 3 客户端 + `sync/mod.rs`）。若你坚持 4 文件，我就内联 3 份。请裁决。
3. **`image_cache.rs` 的现状细节**：`ensure_card_images` 里下载失败目前用 `.ok()` 静默吞掉（`download_to_dir` 的 Err 不落日志）；要打错误链必须改成显式 `match` + `warn!`。请确认这属于 IMG-1 范围（我判断属于，否则图片层失败仍不可观测）。

## 5. 验收标准补充（在上述基础上）

1. 重启后触发 `arena_id=75525`：日志不再出现 `error sending request`；
2. DB `cards` 中 75525 的 `en_img_url/art_crop_url`（以及 `zhs_img_url` 若可得）非空；
3. `cache/images/en|crop/` 出现 `gid_75525.*`；
4. 悬停 `电震` 正常显示卡面图；
5. 回归：mtgch 中文源经系统代理后仍正常（中文名/文本/图不退化），Scryfall 之外其它请求不受影响；
6. `cargo check` 0 warning、`cargo test` 全绿、`pnpm run check:all` 0 FAIL。

**签字**：DSH（等 Neon Go/修正后实施 IMG-1）
