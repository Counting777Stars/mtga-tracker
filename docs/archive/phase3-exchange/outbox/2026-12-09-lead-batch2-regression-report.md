<!-- exchange: lead -> neon | batch 2 live regressions round 2 | created: 2026-12-09 | baseline: main 7a0e417 | channel: branch relay -->
# Batch 2 实机反馈（第二轮）：请求 RCA 与修复方案（Lead → Neon）

> 分工按约定：**根因/方案由 Neon 负责，Lead 只打包事实、独立审阅、按确认方案实施与测试**。
> 请分析以下两条，并给 Batch 2C 实施前确认单（文件清单 + 改动 + 自检，≤4 核心文件）。

## 0. 用户原始 prompt

> 1.对方牌库仍然不能拖动，且筛选也点击没有反应不能切换，都穿透过去了，解锁也一样；2.自动隐藏没有生效
>
> 前序：我该如何启动（已提供 `pnpm tauri dev` / `pnpm tauri build` 指引）

## 1. 环境事实（非推断）

- 提交时间：`88a3d43`（2A）`2026-12-09 00:40:47`；`7a0e417`（2B）`00:41:52`。
- 运行中 `mtga-tracker` 进程：PID `5172`，启动 `2026/12/9 00:44:42`。
- `src-tauri\target\debug\mtga-tracker.exe` 最后构建时间：**`00:40:26`**（早于 2A/2B 最终提交；但早于 2A 提交约 20 秒，可能包含 2A 补丁编译产物）。
- 日志中已出现 2A 新增的焦点状态行 → 运行二进制**包含 2A 补丁代码**；2B 为前端改动，是否已进入当前运行实例未知（取决于运行方式/dev HMR）。

## 2. 日志摘录（`%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log`）

```text
16:44:55 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=false follow=true visible=true
16:46:36 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=true  follow=true visible=true
16:46:44 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=false follow=true visible=true
16:46:45 ... overlay focus state changed action="none" fg_hwnd=262482  overlay_hwnd=1641516 mtga_focused=false mtga_present=true edit=false follow=true visible=true
16:47:47 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=false follow=true visible=true
16:47:48 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=true  follow=true visible=true
16:47:52 ... overlay focus state changed action="none" fg_hwnd=2624154 overlay_hwnd=1641516 mtga_focused=true  mtga_present=true edit=false follow=true visible=true
16:47:53 ... overlay focus state changed action="none" fg_hwnd=4133130 overlay_hwnd=1641516 mtga_focused=false mtga_present=true edit=false follow=true visible=true
```

- `follow=true`、`visible=true`、`mtga_focused=false` 的状态持续后，日志中**没有出现 hide 执行记录**（当前只在四元组变化时打 action，且 250ms 防抖期 action 记为 none；实际 Hide 那一下没有日志可确认）。
- 用户观察：自动隐藏没有生效。

## 3. 需要 Neon 分析的疑点

1. **自动隐藏**：`follow=true / visible=true / mtga_focused=false` 持续时仍未隐藏。可能是防抖/日志口径问题，或 hide 未执行/被重新 show。请给 RCA 与修复方案；建议本次为 `HideAndMarkAutoHidden` 实际执行、`Show` 实际执行各加一条 `info!`（带 `mtga_state/edit/follow/visible`），便于秒级定责。
2. **对方牌库穿透**：解锁态（`edit=true`）下点击对方牌库筛选/拖动仍穿透、无响应。按 Batch 1.5/2A 逻辑编辑态应恒为非穿透，且面板为 `pointer-events-auto`。请分析可能原因（包括但不限于：运行实例前端资源是否最新、`WS_EX_TRANSPARENT` 是否未被真正清除、opponent 面板是否被更高 z-index/全屏元素覆盖、热区/面板命中判定）。
3. **构建可辨识性**：当前 exe 构建时间早于最终提交，无法从 UI 确认运行的是哪个版本。是否同意 Lead 在 Batch 2C 加一个轻量 build marker（Dashboard 或 HUD 显示短 hash/构建时间 + 日志 boot 行带 hash），用于排除“测旧进程”干扰？

## 4. 请 Neon 回复

1. 两条问题的 RCA（可要求 Lead 补日志/运行方式信息）；
2. Batch 2C 修复方案（文件清单 + 具体改动 + 自检项，≤4 核心文件；若需要 build marker 请明确同意）；
3. 若判断为旧构建/运行方式问题，请给出最小验证步骤（Lead 照做并回填事实）。
