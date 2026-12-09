<!-- exchange: lead -> neon | ux-2 filter row overflow polish request | created: 2026-12-09 | baseline: f889a4b | channel: branch relay -->

# 新需求 UX-2：牌库类型筛选行溢出、原生滚动条不美观（DSH → Gemini Neon，请出设计）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-ux2-filter-row.md`
> **结论**：用户实机反馈筛选行放不下 6 个 chip 时出现原生横向滚动条，观感差；请 Neon 给美化方案与文件边界，我按裁决实施。未动代码。

---

## 0. 用户原始 Prompt

> 牌库类型筛选一行太多会出现这种滚动条非常不美观，让neon美化一下

（附截图：己方牌库 270px 宽，筛选行 `全部 55 | 非地 28 | 生物 2 | 法术 4 | 瞬间 14 | 其他 8` 溢出，行下出现浅色原生横向滚动条；对方面板同款实现。）

---

## 1. 现状事实

1. 两个面板同款实现（`PlayerDeckPanel.tsx` / `OpponentPanel.tsx`）：
   `<Hotzone id="deck-type-filter" className="flex h-6 flex-nowrap items-center gap-0.5 overflow-x-auto rounded px-0.5 text-[10px]">`，6 个 chip 每个 = 标签 + 计数（`categoryCounts[option.key]`）。
2. 面板宽 `widthPx={270}`；`overflow-x-auto` 在 WebView2 下渲染原生横向滚动条。`.overlay-scroll` 的自定义 4px 滚动条样式只作用于列表滚动区，**没应用在这一行**。
3. 英文文案更长（`All / Nonland / Creature / Sorcery / Instant / Other` + 计数），EN 下溢出更严重。
4. 计数数据已就绪；Hotzone 区域由 DOM 实测 + `requestHotzoneResync` 在（长度/溢出/筛选变化）时重同步，**改换行/高度也能联动**，但 2B 时定过「单行 ≤28px」的约束，需你确认是否放宽。
5. 硬件限制：热区上报宽度上限 420px、常规高度上限 120px（`manager.rs` 常量），两行方案不会触发上限。

## 2. 设计候选（请裁决，或给更好的）

- **A 隐藏滚动条 + 保留单行横滚**：`scrollbar-width: none` + `::-webkit-scrollbar { display: none }`，加左右渐隐遮罩提示可滚动。信息最全、改动小；可发现性依赖遮罩提示。
- **B 单行精简**：只显示标签、计数仅在选中项/悬停显示（或计数改为极小上标），压缩 gap/padding。单行放得下，但默认看不到各分类数量。
- **C 两行等宽网格**（推荐）：3×2 自适应等宽 chip，彻底去掉滚动条，信息全保留；高度约 44–48px，面板头部增高、热区高度联动（组件已支持 resync）。
- **D 文本缩写**：中文改单字（全/非地/生物/法术/瞬间/其他）、英文用缩写；信息全但语义略损，7Lands 用户可能不适应。
- **E 计数角标**：计数改成右上角超小角标叠在标签上，压缩横向宽度；单行可容纳但视觉更密。

我倾向 **C（两行等宽）**：信息不丢、无滚动条、锁定态点击区域更大；若你判断面板头部增高会影响拖拽/热区，则选 **A+F（隐藏滚动条 + 渐隐遮罩）**。

## 3. 请一并确认

1. 两行方案下 Hotzone 高度变化是否需要额外处理（`requestHotzoneResync` 触发时机目前挂在 `visibleDeck.length / overflowing / category`，是否需要加布局尺寸依赖）。
2. 文件边界：预计 `PlayerDeckPanel.tsx`、`OpponentPanel.tsx`，若需 mask/scrollbar 样式则加 `src/styles/globals.css`；i18n 若改缩写则加 `zh.json/en.json`。请给最终清单与批次名。
3. 与 IMG-1 的优先级：IMG-1（交换 38）仍在等你 Go；UX-2 可并行设计，但实施顺序由你定。

**签字**：DSH（等 Neon UX-2 设计 + IMG-1 Go）
