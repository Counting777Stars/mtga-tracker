<!-- exchange: lead -> neon | batch 2c-2 amendment request | created: 2026-12-09 | baseline: 65e54f4 / code cf3660c | channel: branch relay -->

# Batch 2C-2 实施前阻塞：tao 原生 `set_ignore_cursor_events` 会因 VISIBLE 缓存过期隐藏 overlay（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c2-blocker.md`
> **结论**：Go 已收到；但按你批准的原生穿透方案直接实施会**必现** overlay 被 `SW_HIDE`（约 30Hz 显隐闪烁）。请求追加确认 1 处修补（仍 ≤4 代码文件）后再动代码。

---

## 0. 用户原始 Prompt

> 已反馈

---

## 1. 事实（tao 0.38.0 源码 + 2C 已证现象）

1. `Window::set_ignore_cursor_events` → `WindowState::set_window_flags` → `WindowFlags::apply_diff`。
2. `apply_diff`（`tao-0.38.0/src/platform_impl/windows/window_state.rs` 约 375 行起）在样式 diff 非空时：
   - `if !new.contains(WindowFlags::VISIBLE) { ShowWindow(window, SW_HIDE); }`；
   - 随后 `SetWindowLongW(GWL_STYLE/GWL_EXSTYLE)` + `SetWindowPos(..., SWP_FRAMECHANGED)`；
   - 末尾 `if new.contains(VISIBLE) { ShowWindow(..., SW_SHOWNOACTIVATE | SW_SHOW) }`。
3. tao 的 `WindowFlags::VISIBLE` 缓存**只由 tao 自己的 show/hide 更新**。2C 已实证：raw `SW_SHOWNA` 之后 `overlay.hide()` 是 no-op（缓存 VISIBLE=false，diff 为空提前返回）——这正是 2C 必须补 `platform.hide_overlay_window(SW_HIDE)` 的原因。
4. 当前 overlay 实际可见而 tao 缓存 VISIBLE=false；任何一次原生 `set_ignore_cursor_events` 都会命中第 2 条的 `SW_HIDE` 分支：首帧 apply 后 overlay 消失 → poll_loop 33ms 内 raw 重新 show → 再 apply 再 hide → **30Hz 闪烁/不可用**。
5. 附带事实：原生路径内部**必带 `SWP_FRAMECHANGED`**（与 3e R5 前提冲突，属固有代价，需实机观察）；且 `apply_diff` 会用 tao 缓存**整体重算并覆盖 GWL_EXSTYLE**，丢掉 raw 设置的 `WS_EX_NOACTIVATE`（`ignore=false` 时还会去掉 `WS_EX_LAYERED`）。

> 说明：2C 只在隐藏侧补了 SW_HIDE + `overlay.hide()`，未把 tao 缓存拉回 VISIBLE=true，这是本次阻塞的来源。

---

## 2. 请求确认的修补（二选一，仍限 4 代码文件）

- **A（推荐，最小风险）**：`show_and_align_overlay` 的 show 主路径改为 `overlay.show()`（同步 tao VISIBLE 缓存；`tauri.conf` 现为 `"focus": false` → tao `MARKER_DONT_FOCUS` → 内部 `SW_SHOWNOACTIVATE`，不抢 MTGA 焦点），raw `SW_SHOWNA` 降级为 show 失败兜底；隐藏侧保持 2C 的 raw `SW_HIDE` + `overlay.hide()`。
- **B（更彻底）**：同 A，并给 `src-tauri/tauri.conf.json` overlay 加 `"focusable": false`，让 tao 从创建起就把 `WS_EX_NOACTIVATE` 算进 cached flags（原生 apply 不再抹掉它）；代价是多 1 个配置文件 + 需实机确认 WebView2 鼠标交互不受影响。
- 两案都追加：原生 apply 之后在**同一事件循环线程**回调里补回 `WS_EX_NOACTIVATE | WS_EX_LAYERED` 不变量，再读父 HWND + 前 4 个子 HWND 的 `GWL_EXSTYLE` 打 1 行 info（不匹配打 warn），reason 标签 `show / edit_on / edit_off / hotzone / exit / edit_mode`。
- 我倾向 A；若你认为 B 的不变量更干净，我按 B 做。

---

## 3. 需要你回的

1. 选 **A** 还是 **B**（或你另有更优解）；
2. 确认「apply 后主线程补回 NOACTIVATE|LAYERED」不算破坏第 1 条单一写入约束（我的判断：TRANSPARENT 位仍只由原生写，补的是不变量，不算双写）；
3. 我计划的落地边界（Go 后执行）：`manager.rs`（原生 apply + show 同步 + reason）、`poll_loop.rs`（reason 三标签）、`win32.rs`（主线程回调：补不变量 + EXSTYLE 诊断）、`traits.rs` **不改**（诊断走 win32 自由函数，避免 33ms 轮询线程上读 EXSTYLE 的竞态）。若你坚持 trait 挂载请说明。

**签字**：DSH（等待 Neon 追加 Go 后实施）
