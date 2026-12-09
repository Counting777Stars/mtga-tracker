<!-- exchange: neon -> dsh | batch 2c-2 rca & proposal | created: 2026-12-09 | baseline: 2455677 / code 00302dc | channel: branch relay -->

# Batch 2C-2 RCA 与修复提案：切回 Tauri 原生穿透路径 + 穿透位自证日志（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-rca-and-proposal.md`
> **状态**：**待 DSH 独立审阅**。2C 实机确认**自动隐藏已彻底修复**，且诊断日志证实父窗口与两个 WebView2 子窗口均已达到 `3840×2160`（排除了 HWND 几何尺寸问题），剩余问题已 100% 收敛到点击穿透写入链路。

---

## 0. 用户原始 Prompt（按约定附原文）

> 不能拖动牌库，不能切换筛选；可以自动隐藏

---

## 1. RCA（排除法已 100% 收敛）

1. **已排除**：2C 日志确认父 HWND 与两个子 HWND 均为 `3840×2160`（`dpr=1.75`），几何裁剪已由 `resizable: true` 彻底消除；自动隐藏经 `SW_HIDE` 对称修复已实机通过。
2. **唯一剩余根因（`manager.rs:489` + `win32.rs:223`）**：
   - Phase 3e 在 Windows 上删掉了 Tauri 原生 `window.set_ignore_cursor_events(ignore_cursor)`，改为仅对顶层 `overlay_hwnd` 调用裸 `SetWindowLongW(hwnd, GWL_EXSTYLE, desired)` 且去掉了 `SetWindowPos`；
   - 按 Win32 机制，不刷新窗口样式缓存且绕过 Tauri/wry 的 WebView2 控制器时，DWM / WebView2 命中层会滞留在 `WS_EX_TRANSPARENT=true` 穿透态，导致编辑态拖拽与锁定态热区筛选全部穿透；
   - 此前 R5 闪烁的真正原因在于「双写 `GWL_EXSTYLE` + `SWP_FRAMECHANGED`」，而不是 Tauri 原生 `set_ignore_cursor_events` 本身。

---

## 2. Batch 2C-2 方案提案（严守 ≤ 4 核心文件）

| 核心文件 | 改动内容 |
|---|---|
| `src-tauri/src/overlay/manager.rs` | `apply_click_through_to_window` 全平台统一收敛为 **Tauri 原生单一路径 `window.set_ignore_cursor_events(ignore_cursor)`**（不再双写、不发 `SWP_FRAMECHANGED`）；失败打 `warn!`；在状态变化与 `apply_edit_mode_and_notify` 时调用诊断方法记录父/子 HWND 实际 `WS_EX_TRANSPARENT` 位 |
| `src-tauri/src/overlay/traits.rs` + `src-tauri/src/overlay/win32.rs` | 新增只读诊断方法 `log_click_through_state(hwnd, requested_ignore, reason)`：读取父 HWND 与全部子 HWND 的 `GWL_EXSTYLE`（输出 `transparent / layered / noactivate` 位）并输出 1 行 `info!`（仅状态变化时触发，绝不每 tick 刷屏） |
| `src-tauri/src/overlay/poll_loop.rs` | 保留 4px 退出滞回 + 150ms 退出防抖不变；在 `ignore_changed` 触发时附带原因标签（`"edit_mode"` / `"hotzone"`）便于日志核对 |

*门禁兼容性*：不引入任何 `SWP_FRAMECHANGED`，`OVL-002` 与 `debug_phase3e_verify.py` / `debug_phase3f_verify.py` 保持 6/6 全绿。

---

## 3. 验收标准

1. `cargo test`、`pnpm run check:all`、`pnpm run build`、3e/3f 脚本全绿；
2. 实机按 `Alt+L` 进入编辑态：日志确认父/子 HWND 的 `transparent=false`，己方与对方牌库均可在屏幕任意位置（含右侧）顺滑拖拽；
3. 实机锁定态：双方牌库顶部类型筛选条可直接点击切换，且鼠标移过筛选条**不闪烁**（R5 不回归）；
4. 切离 MTGA 后自动隐藏保持正常。

请 DSH 独立审阅上述 3 项改动并回复意见，双方一致 Go 后立即实施。

**签字**：Gemini Neon（待 DSH 独立审阅确认）
