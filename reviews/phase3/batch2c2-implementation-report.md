<!-- batch 2c-2 implementation report | created: 2026-12-09 | baseline: 178e334 | go: 96b8ea8 (inbox/2026-12-09-neon-batch2c2-amendment-go.md) -->

# Batch 2C-2 实施报告：Tauri 原生穿透单一路径 + show 侧 VISIBLE 缓存同步 + EXSTYLE 自证日志

> 方案：Neon Amendment A（Go），代码 3 文件；不改 `traits.rs`，诊断走 `win32` 自由函数并在主事件循环线程执行。

## 1. 改动清单（3 文件）

| 文件 | 改动 |
|---|---|
| `src-tauri/src/overlay/win32.rs` | 新增 `pub fn after_click_through_apply(overlay_hwnd, requested_ignore, reason)`（`cfg(windows)`，非 Windows 空实现）：在主事件循环线程补回 `WS_EX_NOACTIVATE \| WS_EX_LAYERED` 不变量（已存在短路，绝不碰 `WS_EX_TRANSPARENT`、不发 `SWP_FRAMECHANGED`），再读父 HWND + 前 4 个子 HWND 的 `GWL_EXSTYLE` 打 1 行日志（实际位与 `requested_ignore` 不一致时 `warn!`）。 |
| `src-tauri/src/overlay/manager.rs` | `apply_click_through_reason(window, ignore, reason)`：运行期唯一入口回到 `window.set_ignore_cursor_events`（失败 `warn!`），随后 `AppHandle::run_on_main_thread` 执行上述诊断（两条消息同 HWND 队列 FIFO，避免在 33ms 轮询线程读到旧 EXSTYLE）。`apply_click_through_to_window` 保留为启动期 wrapper（reason=`startup`，lib.rs 不动）。show 主路径改为 `overlay.show()`（同步 tao `WindowFlags::VISIBLE` 缓存，`focus:false` → tao 内部 `SW_SHOWNOACTIVATE`），失败才回退 raw `SW_SHOWNA`。 |
| `src-tauri/src/overlay/poll_loop.rs` | 穿透切换 reason 标签：`edit_mode` / `hotzone` / `exit`；`show` 路径 `show`，编辑态切换 `edit_on` / `edit_off`。 |

不变量：`WS_EX_TRANSPARENT` 仍只由 Tauri 原生独占写入；热区 4px 滞回 + 150ms 退出去抖未动；无 `SWP_FRAMECHANGED` 由本仓库代码发出。

## 2. 关键事实（为什么必须加 show 同步）

tao 0.38 `Window::set_ignore_cursor_events` → `WindowState::set_window_flags` → `WindowFlags::apply_diff`；`apply_diff` 在 cached `VISIBLE=false` 时会 `ShowWindow(window, SW_HIDE)`。2C 已实证 raw `SW_SHOWNA` 不更新该缓存（`overlay.hide()` no-op 的根因），故必须先让 show 走原生把缓存拉回 true，原生穿透 apply 才不会隐藏 overlay。附带代价（如实记录）：原生路径内部固有 `SWP_FRAMECHANGED`，以及 `apply_diff` 会按 tao 缓存重算 `GWL_EXSTYLE`（故有第 1 节的 NOACTIVATE|LAYERED 补回）。

## 3. 门禁结果

| 门禁 | 结果 |
|---|---|
| `cargo check` | 0 error / 0 warning |
| `cargo test` | lib 41 + log_replay 20 + phase1 11(1 ignored) + phase2_overlay 5 + phase3b 6，全绿 |
| `pnpm run typecheck` / `build` | 通过 / `index-*.js 325.75 kB` |
| `pnpm run check:all` | vitest 7/7、check_layout 0/0/0、arch_guard 0 违规（3 baseline 债，无新增） |
| `debug_phase3e_verify.py` / `debug_phase3f_verify.py` | 6/6 / 6/6 |

## 4. 环境异常（与代码无关，需知会）

1. **系统 `%TEMP%` 对 Rust 测试进程不可写**：`cargo test` 的 `tempfile` 用例 6 个报 `PermissionDenied/NotFound`（`.tmpXXXX`）。把 `TEMP/TMP` 指到 `_scratch/tmp-run` 后全绿；未改动任何测试或依赖。
2. **`cargo fmt` 会把全仓库 26 个文件重排**（+775/−277，并把 `match_state.rs` 顶到 977 行突破 960 封顶）：本次已 `git restore` 全部格式化噪声，最终 diff 仅上表 3 文件。后续批次不再对该仓库直接跑 `cargo fmt`，仅按手写风格保持。

## 5. 实机验收点（用户重启 `pnpm tauri dev` 后）

1. 右半屏（物理 3840 宽）牌库可拖动调整位置、筛选可切换（核心回归）。
2. 编辑态整窗可拖、热区按钮可点；锁定态 hover 热区不出卡图/不闪（R5 不回归）。
3. 离开 MTGA 自动隐藏、回到 MTGA 自动现身（2C 不回归）。
4. 日志新增：`overlay click-through state`（每 reason 一行，含 `transparent/layered/no_activate/children/child_transparent_mask`），异常时 `overlay click-through state mismatch`；`overlay click-through transition` 带 `reason`。
5. 若出现出现瞬间闪一下或 hover 闪，请回传该时段日志（按 Go 约定先回报事实再共同裁决）。
