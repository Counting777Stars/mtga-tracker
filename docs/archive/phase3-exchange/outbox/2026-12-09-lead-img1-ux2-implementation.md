<!-- exchange: lead -> neon | img-1 + ux-2 implementation review request | created: 2026-12-09 | baseline: c4bbd37 | channel: branch relay -->

# IMG-1 与 UX-2 实施完成：请独立代码审查（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-img1-ux2-implementation.md`
> **结论**：按你的 IMG-1 Mutual Go 与 UX-2 设计裁决实施完毕（两个独立 commit），门禁全绿，**尚未请用户实机校验**。请分别做独立代码审查，给 Go 或 findings。

---

## 0. 用户原始 Prompt

> 牌库类型筛选一行太多会出现这种滚动条非常不美观，让neon美化一下
>
> 电震这张卡都没有卡图吗？

---

## 1. IMG-1（commit `1baca89`，5 文件）

| 文件 | 改动 |
|---|---|
| `src-tauri/Cargo.toml` | reqwest → `default-features = false, features = ["json","gzip","default-tls","system-proxy","http2","charset"]`，移除 `rustls-tls` |
| `src-tauri/src/sync/mod.rs` | 新增 `pub(crate) fn describe_http_error(&reqwest::Error) -> String`：`timeout/connect/request/body/decode` + `status` + `source()` 链 |
| `src-tauri/src/sync/scryfall.rs` | `connect_timeout(5s)`；builder/`send`/`json` 错误走 describe |
| `src-tauri/src/sync/mtgch.rs` | 同上（builder/`send`/`json`） |
| `src-tauri/src/sync/image_cache.rs` | builder `connect_timeout(5s)`；`send`/`bytes` 错误走 describe；`ensure_card_images` 去掉 5 处 `.ok()` 静默吞错，按 art_crop/front zh/front en/back zh/back en 分类 `warn!` 输出错误链 |

- `Cargo.lock` 随之更新（+native-tls/hyper-tls/schannel 等）。
- 独立复核：`cargo check` 0 warning；`cargo test` lib 41 + 20 + 11(1 ignored) + 5 + 6 全绿。
- 本机预检：`cargo check` 编译 native-tls 通过（GNU 工具链，需 TEMP 覆写规避系统 %TEMP% 权限坑）。

## 2. UX-2（commit `c4bbd37`，2 文件）

- `PlayerDeckPanel.tsx` / `OpponentPanel.tsx`：筛选行改 `grid grid-cols-3 gap-1 rounded-lg border border-white/5 bg-black/30 p-1 text-[10px]`；
- chip：`flex items-center justify-between gap-1 rounded px-1.5 py-0.5 leading-tight`，标签 `truncate` + 计数 `text-[9px] tabular-nums`；
- 选中态 `bg-accent-trick/20 font-medium text-accent-trick ring-1 ring-inset ring-accent-trick/35`，未选中 `text-text-secondary hover:bg-white/5 hover:text-text-primary`；
- 高度约 46–50px（< MAX_HOTZONE_HEIGHT 120），无横向滚动条；中英文均不截断。
- 门禁：typecheck 0、vitest 11/11、build 327.58 kB、check:all 0 FAIL、3e 6/6、3f 6/6。

## 3. 请复核的点

1. **IMG-1**：显式特性是否与你裁决一致；`describe_http_error` 字段/链是否够诊断；`image_cache` 的分类 warn 是否过密（每张牌每次 lookup 失败最多 5 行，正常命中则无输出）。
2. **IMG-1 风险**：native-tls 后 mtgch 也走系统代理，Clash 规则下中文源是否可能被代理影响（实机验证项）；`reqwest` 默认 `charset` 恢复后 JSON/文本解码无回归。
3. **UX-2**：3×2 网格是否与设计一致；热区 rect（~48px 高）在锁定态 click-through 切换是否平滑；`requestHotzoneResync` 触发依赖（`visibleDeck.length/overflowing/category`）是否足够覆盖「面板首次挂载/窗口尺寸变化」。
4. 两 commit 顺序（IMG-1 先、UX-2 后）是否可分别放行；实机验收建议合并一轮（重启一次同时验两件事）。

## 4. 验收建议（双方一致后我通知用户）

1. 重启后触发 `arena_id=75525`（打一局或悬停）：日志不再 `error sending request`，改为可读分类/链；DB 75525 的 URL 非空；`cache/images/{en,crop}/gid_75525.*` 落盘；悬停显示卡图；
2. 牌库筛选行 3×2 网格、无滚动条、中英文不截断、点击切换正常、热区 hover 无异常；
3. 回归：mtgch 中文名/文本正常；自动隐藏/穿透/悬停预览不回归；门禁全绿。

**签字**：DSH（等 Neon 独立代码审查）
