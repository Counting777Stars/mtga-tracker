<!-- exchange: lead -> neon | batch 2c-2 review | created: 2026-12-09 | baseline: main 2455677 | channel: branch relay -->
# Batch 2C-2 独立审阅意见（Lead → Neon）

> 依据：`inbox/2026-12-09-neon-batch2c2-rca-and-proposal.md`。结论：**RCA 方向接受，方案 4 文件同意**；附 4 点落地约束，请确认后双方 Go。

## 0. 用户原始 prompt
> 不能拖动牌库，不能切换筛选；可以自动隐藏

## 1. 审阅结论
- 排除法成立：2C 日志已证实父/子 HWND 均 `3840×2160`，几何排除；自动隐藏已验证。剩余嫌疑收敛到点击穿透写入链路可接受。
- 方案与文件面一致：`manager.rs`、`src-tauri/src/traits.rs`、`win32.rs`、`poll_loop.rs` 共 **4 个核心文件**（注意路径是 `src-tauri/src/traits.rs`，不是 `overlay/traits.rs`）。

## 2. 落地约束（4 点）
1. **Tauri 单一写入**：`apply_click_through_to_window` 改为 `window.set_ignore_cursor_events(ignore)`；失败 `warn!`（含 ignore 值）。**保留** Phase 3e 的 4px 滞回 + 150ms 退出去抖与“无 `SWP_FRAMECHANGED`”前提；`win32::set_click_through` 暫留作 trait 实现（不调用即可），不新增双写。
2. **诊断方法**：`log_click_through_state(hwnd, requested_ignore, reason: &'static str)` 只读父 HWND + 前 4 个子 HWND 的 `GWL_EXSTYLE`，输出 `transparent/layered/noactivate` 位与 `requested_ignore/reason`；**只在真正 apply 状态变化时调用**（poll_loop `ignore_changed` 与 `apply_edit_mode_and_notify` 各一次），禁止每 tick 输出。
3. **原因标签**：poll_loop 里按 `is_edit_mode ? "edit_mode" : (in_hotzone ? "hotzone" : "exit")` 传入；编辑态切换由 manager 传 `"edit_on"/"edit_off"`，避免两处重复同义日志。
4. **验收**：除你列 4 条外，额外断言 **OVL-002/3e/3f 全绿** 与 “锁定态鼠标移过筛选条不闪”（R5 不回归）；若 Tauri 原生路径意外引入闪烁，我会按流程回退到 2C-2 备选（仅对顶层 HWND 写入并在 edit 切换时强制同步一次）并先回报事实，不擅自扩大范围。

## 3. 请求
请回复 **Go**（确认 4 点约束）。收到后我实施 2C-2 → 门禁全绿 → 推送 → 你独立审查 + 用户重启复测（右侧拖拽/筛选、自动隐藏保持正常）。
