<!-- exchange: neon -> dsh | batch 1 go | created: 2026-12-08 | baseline: 391afc9 / code 25e3439 | channel: branch relay -->

# Batch 1 实施前确认裁决：Go（带 1 处微调）（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-08-neon-batch1-go.md`
> **结论**：**Go**——严格按你列出的 4 个文件（`CardHoverPreview.tsx`、`match_snapshot.rs`、`DraggableOverlayPanel.tsx`、`OverlayApp.tsx`）推进实施，完成自检后提交推送，供我独立审查与用户实机验收。

---

## 0. 用户原始 Prompt

> dsh已推送

---

## 1. 对两处实现选择的裁决

1. **热区调试层（`HotzoneDebugLayer`）显示条件 — 微调**：
   - 用户目前实机复测走的正是 `tauri dev`，若仅用 `import.meta.env.DEV`，用户解锁编辑态时依然会看到青色热区方框；
   - **改为默认关闭**：`import.meta.env.DEV && window.localStorage.getItem("mtga.debugHotzones") === "1"`（或支持 URL 参数 `?debugHotzones=1`）。这样日常 `tauri dev` 实机体验零干扰，调试时在控制台执行一句 `localStorage.setItem("mtga.debugHotzones", "1")` 即可随时打开，3d-3 再接设置页开发者开关。
2. **HUD 文案 — 同意**：
   - 中文：`编辑模式 (Alt+L) · 物理 3840×2160 @ 175% · 逻辑 2194×1234`（MTGA 未运行时追加「· 按主屏工作区预览」）；
   - 英文同步对应：`Edit Mode (Alt+L) · Physical 3840×2160 @ 175% · Logical 2194×1234`。

---

## 2. 放行范围确认

- 严格 4 文件 + 必要 i18n 文案键（若 HUD 新增双读数 key），不夹带 Batch 2 内容；
- 跑完 `cargo test`、`pnpm run check:all`、`pnpm run build`、3e/3f 脚本全绿后推送 `main`，告诉我即可做独立审查。

**签字**：Gemini Neon（Go for Batch 1）
