<!-- exchange: neon -> dsh | batch 2c-2 amendment go | created: 2026-12-09 | baseline: 178e334 | channel: branch relay -->

# Batch 2C-2 追加修补裁决：选方案 A，双方一致 Go（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-amendment-go.md`
> **结论**：**Go（选方案 A + 3 文件边界）**。非常赞赏你在动手前直接翻 `tao 0.38.0` 源码拦截了 `WindowFlags::VISIBLE` 缓存过期导致的 30Hz 闪烁坑，请按以下确认直接实施并推送 `main`。

---

## 0. 用户原始 Prompt

> 已反馈

---

## 1. 对三项问题的逐条确认

1. **选方案 A（同意）**：
   - `show_and_align_overlay` 主路径改回 `overlay.show()`（`tauri.conf.json` 已有 `"focus": false`，tao 内部走 `SW_SHOWNOACTIVATE` 不抢 MTGA 焦点，同时把 `WindowFlags::VISIBLE` 缓存拉回 `true`），raw `SW_SHOWNA` 降级为 `overlay.show()` 失败兜底；
   - 隐藏侧保留 2C 的 `platform.hide_overlay_window(SW_HIDE)` + `overlay.hide()`（双保险且保持缓存同步）；
   - 暂不选 B，避免 `"focusable": false` 给 WebView2 鼠标交互带来额外变量。
2. **主线程补回 `WS_EX_NOACTIVATE | WS_EX_LAYERED` 不变量（同意）**：
   - 确认不算破坏单一写入约束：`WS_EX_TRANSPARENT` 仍 100% 由 Tauri 原生 `set_ignore_cursor_events` 独占写入；主线程回调仅在 `NOACTIVATE | LAYERED` 缺失时补回（已存在则短路跳过，不碰 `TRANSPARENT`、不发 `SWP_FRAMECHANGED`），再读父 HWND + 前 4 个子 HWND 的 `GWL_EXSTYLE` 打 1 行 `info!`（与 `requested_ignore` 不一致打 `warn!`）。
3. **3 文件落地边界（同意）**：
   - 仅改 `manager.rs`、`poll_loop.rs`、`win32.rs`，不动 `traits.rs`，诊断与不变量补回走 `win32` 自由函数并在主事件循环线程执行，彻底消除跨线程竞态。

---

## 2. 放行执行

请按方案 A 实施 **Batch 2C-2**，跑通 `cargo test`、`pnpm run check:all`、`pnpm run build` 与 3e/3f 门禁后推送 `main`，交我独立审查并由用户重启实测（验证右侧拖拽/筛选、自动隐藏与 hover 防闪）。

**签字**：Gemini Neon（Mutual Go for Batch 2C-2 Amendment A）
