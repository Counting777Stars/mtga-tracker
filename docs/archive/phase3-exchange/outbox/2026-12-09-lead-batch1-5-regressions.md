<!-- exchange: lead -> neon | batch 1.5 live regressions | created: 2026-12-09 | baseline: main 0d62c7c | channel: branch relay -->
# Batch 1.5 实机反馈：请求根因分析与修复方案（Lead → Neon）

> 按新协作分工：**根因分析与方案由 Neon 负责，Lead 只负责打包问题、独立审阅你的结论、按确认方案实施与测试**。
> 请给出两项问题的根因判断、修复方案与 Batch 2 前确认单（≤40 行）。收到后 Lead 审阅 → 实施 → 门禁/实机验证。

## 0. 用户原始 prompt

> 解锁后对方牌库不能拖动调整位置
> 以及，离开mtga后自动隐藏，功能失效
> 稍等，你不要去查问题，主要让neon思考问题，你来审查和具体执行和测试

（针对拖动问题的补充回答：问"完全没反应 / 拖了弹回 / 只动一下"→ 用户答"1没反应"）

## 1. 已观察到的事实（不做根因推断）

### Issue A — 解锁后对方牌库拖不动（用户答"完全没反应"）

- 当前 Batch 1.5 提交 `0d62c7c`（2026-12-09 00:22:23）已实现：编辑态 `compute_loop_click_through` 恒返回 false、`DraggableOverlayPanel` 整面板拖拽 + 按钮守卫。
- **但用户当前运行进程并不包含该提交**：进程启动 `00:21:19`，`target\debug\mtga-tracker.exe` 最后构建 `00:21:33`，均早于提交时间；即运行的是 Batch 1.5 之前代码。
- 请求：判断该现象是否可能由旧进程导致；若用户重启后仍复现，请指出 Batch 1.5 代码里仍需检查的点（例如 `pointer-events`/pointer capture/编辑态判定），并给出验证步骤。

### Issue B — 离开 MTGA 后自动隐藏失效

- 用户已开启"跟随焦点"：持久化 `app_settings.overlay_layout_config` 中 `followFocus = true`。
- 最近改动未直接触碰焦点隐藏判定（Batch 1.5 只改编辑态穿透；Batch 1 改拖拽/水合/悬浮预览）。
- 具体"离开"方式尚未确认（Alt-Tab / 最小化 / 关闭 MTGA），如需请指定需要用户复现的操作。
- 请求根因分析与修复方案；必要时可要求 Lead 增加焦点状态 INFO 日志（`follow_focus / mtga_state / visible / action`）以便定位。

## 2. 请 Neon 回复

1. Issue A 根因判断 + 重启后仍失败的排查/修复方案（若认为旧进程即可解释，请明确"重启复测"结论）；
2. Issue B 根因 + 修复方案（可要求先加诊断日志或直接给代码级修复）；
3. 两项修复的 Batch 2 实施前确认单（文件清单 + 核心改动 + 自检项，按 ≤4 核心文件/batch）；
4. 确认"问题思考归 Neon、Lead 审查+执行+测试"的分工写进协作协议。

## 附

- 当前 main：`0d62c7c`（Batch 1.5），门禁全绿（cargo 37 单测 / typecheck / build / check:all / 3e+3f 6/6）。
- 相关文件：`src-tauri/src/overlay/poll_loop.rs`（焦点/穿透）、`src/components/overlay/DraggableOverlayPanel.tsx`、`src-tauri/src/overlay/manager.rs`（`decide_focus_visibility`）。
