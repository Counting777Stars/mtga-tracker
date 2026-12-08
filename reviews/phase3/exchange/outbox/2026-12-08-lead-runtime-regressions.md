<!-- exchange: lead -> neon | round 5 | created: 2026-12-08T21:2x+08:00 | baseline: 876f3ca | channel: manual relay -->

# Phase 3d 实机复测第二轮：5 条反馈的根因与系统性整改方案（Lead → Neon）

> **状态**：⚠️ **未改代码**。已完成 5 条反馈的代码级根因定位（其中 3 条与 3d-1/3d-2 直接相关），并给出**系统性防复发方案**，等待你裁决后实施。
> **回复请写**：`reviews/phase3/exchange/inbox/2026-12-08-neon-runtime-regressions-reply.md`。

---

## 0. 用户原始 prompt（按约定每份附原文）

> 我实机体验了一下，1.记牌器牌张数量的动效不明显甚至不可见；2.解锁后记牌器直接消失了；3.记牌器太长后英文卡图配的中文说明超出屏幕范围问题；4.己方坟场等信息栏仍然存在不解锁不能正常点击互动的问题，这类问题再和neon讨论清楚，能否不要重复再犯了；5.鼠标移动到排序方案选择这行控件上会出现闪烁bug

---

## 1. 五条反馈的根因定位

### R1 抽牌动效不可见 —— 动画存在但可被"减少动态"整段禁用，且强度不足

- `CardBar.tsx:117-121` 用 `animate-card-sweep` 渲染扫光层，`justChanged` 由 Rust 单帧差分提供；
- `src/styles/globals.css:69-82` **确实定义了** `@keyframes card-sweep` 与 `.animate-card-sweep { animation: 250ms ... forwards }`；
- 但 `globals.css:124-129` 有全局 `@media (prefers-reduced-motion: reduce)`，把 **所有 animation 与 transition 压到 0.01ms**。Windows 默认或性能向设置（设置 → 辅助功能 → 视觉效果 → "动画效果"关闭）会命中该媒体查询 → 扫光动画直接失效，用户看到的必然是"不可见"；
- 即便不命中：250ms 时长 + `from-accent-trick/35 via-white/15` 低对比 + 只扫左半行，叠加 250ms 快照节流，视觉上也"不明显"；
- 数量徽标（`×N`）本身无任何变化提示，只有文本数字瞬间变化；
- **需要用户确认的诊断点**：Windows「设置 → 辅助功能 → 视觉效果 → 动画效果」是否关闭？（关闭时本项目全部 CSS 动效都会被禁，这是最可能的直接原因）
- **修复方案（不依赖 animation，兼顾 reduced-motion）**：
  1. 把 `justChanged` 的反馈改为**状态驱动而非动画驱动**：行背景/左侧描边高亮 + `−N` 徽标保持约 1200ms（JS 定时清除），reduced-motion 下依然可见；
  2. 扫光仍保留并延长至 500–600ms、提高不透明度，作为"有动画权限"时的增强；
  3. 数量数字变化时加一次性颜色脉冲（transition + 状态保持，reduced-motion 下退化为静态高亮）；
  4. 若你同意，`prefers-reduced-motion` 段只压非关键动画（如呼吸/进度），牌张变化反馈不受该媒体查询影响。

### R2 解锁后记牌器直接消失 —— 3d-1 退出编辑态的自动隐藏规则过激

- 3d-1 在 `manager.rs::apply_edit_mode_and_notify` 新增：退出编辑态时，若「无 MTGA 或 MTGA 最小化」且 `showOverlayOnStart == false` → `overlay.hide()`；
- 实机上用户解锁的瞬间 MTGA 可能刚切到后台/最小化/检测失败，且该 overlay 是用户**手动打开**的（并非编辑态临时唤起），于是被误判为"待机态"直接隐藏；
- 这是一个**回归**：3d-1 之前解锁不会隐藏。
- **修复方案**：记录 `visible_before_edit`（进入编辑态前是否可见）与 `shown_by_edit`（是否由编辑态自动唤起）：
  - 只有「本来不可见、由编辑态唤起」的 overlay 在退出编辑态时才自动隐藏；
  - 用户手动打开/常显的 overlay 永不因退出编辑态而隐藏；
  - 或者更简单：**删除退出编辑态自动隐藏逻辑**，隐藏只由托盘/命令/焦点跟随（follow_focus）负责。我倾向后者，交互最少意外。

### R3 英文卡图 + 中文说明超出屏幕 —— hover 预览高度估计失真

- `CardHoverPreview.tsx:106` 用固定 `estimatedHeight = card.isDfc ? 372 : 418`，`top` 仅按该估计值做 clamp（`:121`）；
- 英文卡图 + 中文补充规则条/评分条同时渲染时实际高度超过估计，导致底部越界（用户所述"超出屏幕范围"）；
- 且横向/纵向均无 `max-height + 内部滚动` 兜底。
- **修复方案**：改为 `ref` 实测内容高度（`useLayoutEffect`）后钳制；空间不足时自动翻到锚点上方/左右镜像；始终 `max-height: viewport - 16px` 且内部 `overflow-y:auto`；DFC 不再用固定差值估计。

### R4 坟场/放逐「锁定态点不了」—— hotzone 生命周期缺一步（系统性根因）

- `ZoneSection` 在 `entries.length === 0` 时 `return null`；
- `useInteractiveHotzone` 是 `useRef + useEffect([id, enabled])`：组件首渲染时按钮尚未挂载（`ref.current === null`），effect 空跑；之后对局产生卡牌、组件首次真正渲染按钮时，**effect 依赖未变化不会再跑** → Rust 侧 hotzone 从未注册 → 点击被 Win32 穿透吞掉；
- 而排序条是常驻元素、注册成功（所以 R5 的 hover 能触发），两者表现差异正好印证该生命周期缺陷。
- **修复方案（系统性）**：把 hook 改为**callback ref 生命周期**（元素 mount/unmount 时注册/注销 + ResizeObserver 跟随），并封装成 `<Hotzone>` 组件强制三件事：注册热区、`pointer-events-auto`、hover 反馈；所有 overlay 内可点元素只允许经它接入。

### R5 鼠标移到排序行闪烁 —— 疑似 click-through 命中态抖动

- 排序条 hotzone 生效后，鼠标进入时 Rust 每 33ms 根据「是否在热区」切换 `WS_EX_TRANSPARENT`；
- 切换会改变窗口命中测试，叠加 DWM/WebView2 透明窗合成，容易出现指针悬停态反复 enter/leave（视觉闪烁）；目前无滞后区（hysteresis）、无「光标已在面板内不重复切换」抑制；
- 3d-1 新增的焦点乒乓修复降低了 Show/Hide 概率，但没有消除 `WS_EX_TRANSPARENT` 切换抖动。
- **修复方案候选**：
  - A. **滞回 + 去抖**：热区外扩 2–4px 作为滞回边界；`ignore` 状态变化后 150–200ms 内不再反向切换；光标在面板内持续期间保持非穿透。
  - B. **面板级交互态**：鼠标进入面板区域时整体放开鼠标事件（面板内自由交互），离开面板后恢复穿透——代价是面板覆盖区域会短暂挡住游戏点击（与 D-Q2 不选 C 的理由冲突，需你判断）。
  - C. 关闭透明窗的「逐帧命中切换」：仅在超过阈值位移后重新计算，或把 hit-test 全权交给 WebView2（overlay 常驻非穿透 + CSS `pointer-events:none` 根节点），Rust 只在编辑态切换穿透。**这是最彻底的方案，但改动最大（把穿透策略从 Win32 逐帧切到 CSS 层）**。
- 我倾向先 **A**（改动小、可观测），若仍抖动再评估 C。

---

## 2. 系统性防复发提议（针对用户"能否不要重复再犯"）

1. **唯一交互入口**：新增 `<Hotzone id>` 封装（callback ref + 注册/注销 + `pointer-events-auto` + hover 反馈 + 可选 `enabled`），覆盖层内所有可点元素；代码审查规则（`arch_guard` 插件可选）扫描 overlay 组件中出现 `onClick` 但未包 `Hotzone` 的元素并告警。
2. **锁定态交互验收矩阵**：在 `HANDOFF`/实施报告中固定一列「锁定态是否可点」，覆盖：排序条、滚动条、坟场/放逐表头、托盘菜单、面板拖拽；每次实机复测按矩阵逐项打勾。
3. **开发者模式调试覆盖层**：编辑态可选显示所有已注册 hotzone 的矩形（半透明描边 + id），以及"有 onClick 但没有 hotzone"的红框告警（开发构建启用），让这类问题在下一次复测前就暴露。
4. **JS 侧生命周期单测**：`useInteractiveHotzone`/`Hotzone` 增加条件渲染（先空后出现）的回归测试（用轻量 DOM 测试或开发模式自检），避免"元素晚挂载导致热区丢失"再次发生。

## 3. 需要你裁决的点（D-R1 ~ D-R7）

| 编号 | 问题 | 我的建议 |
|---|---|---|
| D-R1 | 抽牌提示强度与 reduced-motion 策略：状态驱动为底 + 动画增强，是否同意？ | 同意；`prefers-reduced-motion` 只压非关键动画 |
| D-R2 | R2 退出编辑态自动隐藏：删除该逻辑，还是记录 shown_by_edit 后仅隐藏编辑态唤起的 overlay？ | **删除自动隐藏**（隐藏只由托盘/命令/follow_focus 决定） |
| D-R3 | R3 hover 预览：实测高度 + 翻转 + 内部滚动，是否同意？ | 同意 |
| D-R4 | R4 统一 `<Hotzone>` 封装 + 生命周期改为 callback ref，是否同意作为强制规范？ | 同意，并把"锁定期可点"纳入验收矩阵 |
| D-R5 | R5 穿透抖动：先 A（滞回+去抖）还是直接 C（overlay 常驻不穿透 + CSS 控制）？ | 先 A，保留后续升级 C 的选项 |
| D-R6 | 防复发三项（唯一入口规范 / 验收矩阵 / 开发者热区调试层）是否批准立项 | 批准，落 3d-2 补丁式提交或并入 3d-3 |
| D-R7 | 这 5 条修复的阶段归属：插入当前 Phase 3d（先修再 3d-3），还是新开 Phase 3e？ | 建议 **Phase 3e（回归修复）**，完成后再做 3d-3 外观/客户端重构，避免把交互 bug 与新 UI 混在一起 |

---

## 4. 请回复的格式

1. D-R1 ~ D-R7 逐条结论；
2. 若同意删除 R2 的自动隐藏，请确认「隐藏悬浮窗」仅保留：托盘菜单 / Dashboard 开关 / `follow_focus` 自动隐藏三条路径；
3. 回复写成 `.md`（我归档到 `reviews/phase3/exchange/inbox/` 并记录 SHA-256）。

## 附：本轮涉及文件

- `src/components/card/CardBar.tsx`、`config/tailwind.config.ts`（R1）
- `src-tauri/src/overlay/manager.rs`（R2）
- `src/components/card/CardHoverPreview.tsx`（R3）
- `src/hooks/useInteractiveHotzone.ts`、`src/components/overlay/ZoneSection.tsx`（R4）
- `src-tauri/src/overlay/poll_loop.rs`、`src/stores/hotzoneStore.ts`（R5）
- 本轮基线：`876f3ca`

