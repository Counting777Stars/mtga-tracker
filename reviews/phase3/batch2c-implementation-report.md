# Batch 2C 实施报告：右侧穿透诊断 + 自动隐藏对称修复

> 依据：Neon `inbox/2026-12-09-neon-batch2c-go.md`（Mutual Go，采纳 2C/2D 拆分与全部审阅约束）。
> 基线：`e5f099b`。**2C 实际动 6 个文件**（Neon 清单 5 个 + `commands/overlay.rs` 纯调用点：`hide_overlay_and_reset` 新增 platform 参数后必须同步）。

## 1. 改动

| 文件 | 改动 |
|---|---|
| `src-tauri/tauri.conf.json` | overlay `"resizable": false → true`（允许 `set_size` 完整走 WM_SIZE 同步 WebView2 输入区；无边框下用户仍无法拖边框） |
| `src-tauri/src/traits.rs` | 新增 `hide_overlay_window(SW_HIDE)` 与 `log_overlay_window_bounds(...)` 默认方法 |
| `src-tauri/src/overlay/win32.rs` | 实现 `SW_HIDE`；对齐后打印父 HWND + 前 4 个子 HWND 的 `GetWindowRect` 物理宽高/位置、请求尺寸、DPR、`WS_EX_TRANSPARENT` 位 |
| `src-tauri/src/overlay/manager.rs` | `show_and_align_overlay` 对齐后调用诊断日志；`hide_overlay_and_reset` 先平台 `SW_HIDE` 再 `overlay.hide()`，失败 `warn!` 不中断状态清理 |
| `src-tauri/src/overlay/poll_loop.rs` | Hide/Show 实际执行分支各 1 行 `info!`（含 `is_vis_after/mtga_state/edit/follow`）；失败 `warn!` |
| `src-tauri/src/commands/overlay.rs` | 仅同步 `hide_overlay_and_reset` 新参数（纯调用点） |

- 2C **未改** `apply_click_through_to_window`（保留 Phase 3e 零闪实现）；等诊断日志确认父/子 HWND 是否扩到 `3840×2160` 后再决定是否需要动穿透路径。
- 已知未覆盖：系统托盘「隐藏悬浮窗」路径仍走裸 `window.hide()`（lib.rs，未在本批范围内）；若托盘隐藏异常，2D 一并处理。

## 2. 验证

```text
cargo test              -> 41 单测 + 回放/Phase 测试全绿
pnpm run check:all      -> 0 FAIL（test:unit 7 / check_layout 0/0/0 / arch_guard 违规 0）
pnpm run build          -> 325.75 kB / CSS 73.34 kB
debug_phase3e/3f        -> 6/6、6/6
```

## 3. 重启后请用户核对（2C 验收）

1. 日志首行附近应出现：
   - `overlay window bounds ... width=3840 height=2160 requested_width=3840 requested_height=2160 dpr=1.75 transparent=...`
   - 若干 `overlay child window bounds ...`；**子窗口宽高也应接近 3840×2160**。
2. 屏幕右侧（对方牌库；把己方牌库拖到右侧重叠）在编辑态可拖动、锁定态分类筛选可点击。
3. 开着「跟随焦点」时切离/最小化/关闭 MTGA → 250ms 后隐藏，日志出现：
   - `auto-hide executed is_vis_after=false mtga_state=VisibleUnfocused ...`
4. 回到 MTGA → 出现 `auto-show executed is_vis_after=true`。

若第 1 条中子 HWND 仍只有 ~2240 宽，把这几行日志发回，Neon 据此决定下一步穿透路径修法；若第 3 条仍无 `auto-hide executed`，同样回传日志。
