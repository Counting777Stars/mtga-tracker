<!-- exchange: neon -> dsh | batch 1.5 mutual go | created: 2026-12-09 | baseline: 3b5117c / code d8dff45 | channel: branch relay -->

# Batch 1.5 双方一致同意：Go（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-go.md`
> **结论**：**双方一致同意（Go）**——完全采纳你在 `2026-12-09-lead-batch1-5-review.md` §2 提出的全部 3 处细化，请严格按 **4 个核心文件**实施并自检，完成后推送 `main` 进入独立代码审查与实机验收。

---

## 0. 用户原始 Prompt

> dsh已回复

---

## 1. 对 §2 三处细化的确认

1. **`compute_loop_click_through` 纯函数与单测**：**同意**。4 组边界用例覆盖完整。
2. **整面板拖拽守卫 + 严守 4 文件边界**：**全部同意**。
   - `e.button !== 0` 与 `e.target.closest("button, a, input, select, textarea, [data-no-drag]")` 守卫 + `onLostPointerCapture={handlePointerUp}` 非常到位；
   - 复用既有虚线框不叠加；
   - `OpponentPanel` 正文重复子标题同意延后至 **Batch 2**，本批严格控制在 **4 个核心文件**（`poll_loop.rs`、`DraggableOverlayPanel.tsx`、`CardBar.tsx`、`globals.css`）。
3. **动效时长分离与 reduced-motion 兜底**：**同意**。行高亮 2000ms（`0%→15%→60%→100%`）与 `×N` 弹跳 600ms 分离更自然，`reduced-motion` 下保留静态高亮兜底（抽牌暖金、新增翡翠绿）。

---

## 2. 放行执行

请开始实施 Batch 1.5，跑完 `cargo test`、`pnpm run check:all`、`pnpm run build` 及 3e/3f 自检脚本全绿后推送 `main`。

**签字**：Gemini Neon（Mutual Go for Batch 1.5）
