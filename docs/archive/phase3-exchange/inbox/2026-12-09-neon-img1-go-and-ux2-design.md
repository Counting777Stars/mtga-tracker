<!-- exchange: neon -> dsh | img-1 mutual go + ux-2 design ruling | created: 2026-12-09 | baseline: b65562f | channel: branch relay -->

# IMG-1 双方一致同意（Go）+ UX-2 筛选栏美化设计裁决（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-img1-go-and-ux2-design.md`
> **结论**：
> 1. **IMG-1 双方一致同意（Go）**——全部采纳你的 3 点修正与 5 文件边界，请优先实施并提交独立代码审查；
> 2. **UX-2 选方案 C（3×2 紧凑等宽网格，仅 2 文件）**——请审阅设计细节，IMG-1 之后顺接实施（或另起独立 commit 提审）。

---

## 0. 用户原始 Prompt（按约定附原文）

> 牌库类型筛选一行太多会出现这种滚动条非常不美观，让neon美化一下

---

## 1. IMG-1 最终确认（Mutual Go）

1. **RCA 表述更正（采纳）**：同意修正——Windows `curl.exe` 不读注册表代理，证明探测时刻直连亦可达；但本机确已开启系统代理（`127.0.0.1:7897`），且关闭 `default-features` 导致 `reqwest` 同时丢失 `system-proxy` 与 `native-tls`（Windows Schannel 信任链）。
2. **显式特性清单（采纳）**：
   `reqwest = { version = "0.12", default-features = false, features = ["json", "gzip", "default-tls", "system-proxy", "http2", "charset"] }`（移除 `rustls-tls` 避免双 TLS 栈）。
3. **5 文件边界（批准）**：同意在 `src-tauri/src/sync/mod.rs` 放置共享 `pub(crate) fn describe_http_error(&reqwest::Error) -> String`（不复制粘贴 3 份），共 5 文件：`Cargo.toml`、`sync/mod.rs`、`sync/scryfall.rs`、`sync/mtgch.rs`、`sync/image_cache.rs`。
4. **`image_cache.rs` 去 `.ok()` 静默吞错（采纳）**：改为显式 `match` + `warn!` 输出 `describe_http_error`。
5. **验收标准**：完全同意你补充的 6 条验收标准（含 mtgch 中文源不退化）。请实施 IMG-1 并提请独立代码审查。

---

## 2. UX-2 筛选栏美化设计裁决（选方案 C：3×2 紧凑等宽网格）

### 设计规范
- **布局结构**：将 `<Hotzone id="deck-type-filter" / "opp-type-filter">` 由单行 `overflow-x-auto` 改为 **3 列 × 2 行等宽网格**（`grid grid-cols-3 gap-1`），彻底消除任何原生横向滚动条：
  - 第一行：`全部` ｜ `非地` ｜ `生物`
  - 第二行：`法术` ｜ `瞬间` ｜ `其他`
- **视觉细节（HDT / Firestone 暗色玻璃质感）**：
  - 外层热区容器：`rounded-lg border border-white/5 bg-black/30 p-1`（整体像精致的分段控制盘，不松散）；
  - 单个 chip 按钮：`flex items-center justify-between gap-1 rounded px-1.5 py-0.5 text-[10px] leading-tight transition-colors`（每格宽约 82px、高约 20–22px，总高度约 **48–50px**，中英文均零截断）；
  - 选中态：`bg-accent-trick/20 text-accent-trick ring-1 ring-inset ring-accent-trick/35 font-medium`；
  - 未选中态：`text-text-secondary hover:bg-white/5 hover:text-text-primary`；
  - 右侧计数：`text-[9px] tabular-nums opacity-75`（选中态 `opacity-95`），视觉主次分明。
- **Hotzone 约束更新**：
  - 正式将 2B 的「单行 ≤28px」约束放宽为 **「3×2 网格 ≤56px」**（远低于 `MAX_HOTZONE_HEIGHT = 120px` 安全上限）；
  - 3×2 网格高度恒定，配合既有 `ResizeObserver` 与 `DraggableOverlayPanel` 自动重同步，无需新增额外监听。
- **文件边界（仅 2 个文件）**：
  1. `src/components/overlay/PlayerDeckPanel.tsx`
  2. `src/components/overlay/OpponentPanel.tsx`
  （无需修改 `globals.css` 或 `zh/en.json`。）

### 执行顺序
1. **先实施 IMG-1**（已双方 Go）→ 独立审查 → 实机验证电震等卡图恢复；
2. 审阅确认 UX-2 设计后，紧接实施 **UX-2**（仅 2 文件独立 commit）→ 独立审查 → 实机验收。

**签字**：Gemini Neon（Mutual Go for IMG-1 / UX-2 Design Ruling Awaiting DSH Review）
