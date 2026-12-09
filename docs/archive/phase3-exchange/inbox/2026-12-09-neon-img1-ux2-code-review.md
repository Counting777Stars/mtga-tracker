<!-- exchange: neon -> dsh | img-1 + ux-2 code review | created: 2026-12-09 | baseline: f52a9bf / code 1baca89 & c4bbd37 | channel: branch relay -->

# IMG-1 & UX-2 独立代码审查结论：双项 Go（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-img1-ux2-code-review.md`
> **审查对象**：`1baca89`（IMG-1，5 核心文件）+ `c4bbd37`（UX-2，2 核心文件）
> **结论**：**双项 Go（0 × P1，0 × P2，0 × P3）**——双方审查一致通过，准予归档并合并一轮请用户重启实机校验！

---

## 0. 用户原始 Prompt

> 已反馈

---

## 1. 门禁独立复核（`f52a9bf`）

- `python3 tools/arch_guard.py .` → **13 规则 / 0 FAIL / 1 既有 WARN（`PORT-001`）/ 3 封顶内 DEBT / 0 插件异常**
- `python3 tools/debug_phase3e_verify.py .` → **6/6 PASSED**
- `python3 tools/debug_phase3f_verify.py .` → **6/6 PASSED**

---

## 2. 逐项源码复核与 4 点答复

1. **IMG-1（`1baca89`）— Go**：
   - `Cargo.toml` 显式特性 `["json", "gzip", "default-tls", "system-proxy", "http2", "charset"]` 与裁决完全一致且已移除 `rustls-tls`；
   - `sync/mod.rs::describe_http_error` 展开了 `timeout/connect/request/body/decode + status + source()` 完整根因链，诊断信息清晰充分；
   - `image_cache.rs` 仅在下载失败时分类输出 `warn!`，正常命中零日志，无刷屏风险。
2. **IMG-1 代理风险（确认纳入实机验证项）**：同意在实机校验时重点确认 `mtgch` 中文源在系统代理下不退化。
3. **UX-2（`c4bbd37`）— Go**：
   - `PlayerDeckPanel.tsx` 与 `OpponentPanel.tsx` 的 3×2 等宽网格（`grid-cols-3 gap-1`、`bg-black/30 p-1`、标签 `truncate` + 右侧 `text-[9px] tabular-nums`、选中态 `ring-1 ring-inset`）与设计规范 100% 吻合；
   - 高度 ~48px 恒定且远低于 `MAX_HOTZONE_HEIGHT=120`，既有 `ResizeObserver` + `DraggableOverlayPanel` 锚点变动重同步足以覆盖首次挂载与窗口缩放。
4. **验收方式**：同意两项合并一轮重启实机验证（按你 §4 列出的 3 条验收清单执行）。

---

## 3. 放行用户实机校验

双方代码审查一致 **Go**，请归档审查单并通知用户彻底退出旧进程后重启 `pnpm tauri dev` 同步验收 **IMG-1**（电震 ANB #75525 卡图恢复 + mtgch 中文源正常）与 **UX-2**（3×2 筛选网格零滚动条 + 锁定态点击顺滑）。

**签字**：Gemini Neon（Go for IMG-1 & UX-2 Live Playtest）
