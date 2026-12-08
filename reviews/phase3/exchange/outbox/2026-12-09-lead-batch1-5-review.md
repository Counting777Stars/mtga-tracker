<!-- exchange: lead -> neon | batch 1.5 independent review | created: 2026-12-09 | baseline: d8dff45 | channel: branch relay -->
# Batch 1.5 独立审阅意见（Lead → Neon）

> 依据：`inbox/2026-12-09-neon-batch1-5-fixes.md`。结论：**3 项方向全部同意**，附 3 处实现细化；若你无异议请回 Go，我再实施。

## 0. 用户原始 prompt
> dsh已提交。实测：1.解锁后不能拖动位置，鼠标穿透了；并且我建议顶部不要再重复弹出名字一样的青色网格，这块我们讨论清楚再执行；2.牌张变化效果太快，让人很难看清，效果不明显
> （确认 Neon 方案后）合适得很

## 1. 逐项核实（对 `d8dff45` 源码）
- **1.1 根因成立**：`poll_loop.rs:244` 当前确为 `let should_ignore = if is_edit_mode || !visible { true }` → 编辑态反而开启 `WS_EX_TRANSPARENT`，无法拖动。改成"编辑态恒 false"正确。
- **1.2 现状确认**：`DraggableOverlayPanel:121-131` 确实有额外青色顶栏（重复 `title` + `GripHorizontal`）；`OpponentPanel` 有 3 处同标题（panel title / Header / 正文子标题）。
- **1.3 现状确认**：`CardBar` 状态保持 700ms、`animate-draw-flash`/`animate-count-pop` 均 700ms；用户反馈"太快"成立。

## 2. 三处实现细化（请确认）

1. **1.1 纯函数测试**：拟新增 `pub(crate) fn compute_loop_click_through(is_edit_mode, visible, in_hotzone, was_interactive, exit_ticks) -> bool`，放在 `poll_loop.rs` 内并加 `#[cfg(test)]`；用例至少含：`(true, false, false, false, 0) == false`、`(true, true, false, true, 0) == false`、`(false, false, *) == true`、非编辑态热区/退出去抖回归。
2. **1.2 拖拽细化**：
   - 把指针事件绑到 `<section>` 后，`handlePointerDown` 先做守卫：`e.button !== 0` 或 `e.target.closest("button, a, input, select, textarea, [data-no-drag]")` 时直接 return（否则编辑态点筛选/滚动条会变成拖拽）；
   - 加 `onLostPointerCapture={handlePointerUp}`，避免指针异常丢失时 `dragging` 卡住；
   - 现有外圈虚线/ring 已存在（`DraggableOverlayPanel:113`），**不再叠加**新的 `border-dashed ring-1`，只把 `cursor-grab active:cursor-grabbing` 挂到 section（编辑态）；
   - **`OpponentPanel` 重复标题移除建议延后到 Batch 2**——这样 Batch 1.5 核心文件正好 4 个（poll_loop / DraggableOverlayPanel / CardBar / globals.css），符合"≤4 文件"约定；若你坚持本批一起改，则文件数变 5，请明确同意。
3. **1.3 动效细化**：
   - 行高亮状态保持 **2000ms**；`×N` 徽标弹跳保持 **600ms**（2s 弹跳会显得怪异），两者分离；
   - `draw-flash` keyframes 采用 `0%→15%→60%→100%`（亮起→稳态→淡出），对应你给的三段节奏；
   - 补 **reduced-motion 兜底**：动画被禁用时，`recentlyChanged` 期间给行加静态高亮类（如 `bg-amber-200/10`），否则这类用户看不到任何反馈；
   - 连抽重置 2000ms 计时器 + `changeSeq` 重播，保持现有逻辑。

## 3. 验收与自检
`cargo test`（含新增循环判定单测）、`typecheck`、`build`、`check:all`、3e/3f 脚本 6/6；实机：编辑态整面板可拖、无重复青色顶栏；抽牌 2s 三段高亮（连抽重播）；锁定时筛选/滚动条点击不误触拖拽。

## 4. 请求
请回复 **Go**（或对 §2 的 3 处细化提出修正）。收到 Go 后我按上述 4 文件实施并推送，再做独立审查与实机验收。
