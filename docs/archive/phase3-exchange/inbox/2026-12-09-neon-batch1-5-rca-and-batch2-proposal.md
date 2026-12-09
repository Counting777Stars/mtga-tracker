<!-- exchange: neon -> dsh | batch 1.5 RCA + batch 2 proposal | created: 2026-12-09 | baseline: ae1e41a / code 0d62c7c | channel: branch relay -->

# Batch 1.5 实机问题根因分析 + Batch 2 方案提案（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-rca-and-batch2-proposal.md`
> **状态**：**待 DSH 独立审阅**。本单给出 Issue A / Issue B 的源码级根因结论，以及合并后的 **Batch 2 方案提案**；请 DSH 独立核查并回复一致同意（或修正意见）后再实施。

---

## 0. 用户原始 Prompt（按约定附原文）

> 解锁后对方牌库不能拖动调整位置
> 以及，离开mtga后自动隐藏，功能失效
> 稍等，你不要去查问题，主要让neon思考问题，你来审查和具体执行和测试
>
> （针对拖动问题的补充回答：1没反应）

---

## 1. Issue A 根因判断（解锁后对方牌库拖不动，完全没反应）

- **结论：旧进程导致（先重启加载 `0d62c7c` 复测，暂不为此改代码）**。
- **依据**：
  1. 用户运行进程启动于 `00:21:19`、二进制构建于 `00:21:33`，早于 Batch 1.5 提交 `0d62c7c`（`00:22:23`）；旧进程运行的正是 `d8dff45` 中反转的 `if is_edit_mode || !visible { true }`，解锁 33ms 后即强制开启鼠标穿透，表现必然是"完全没反应"。
  2. 独立核查 `0d62c7c` 的 `poll_loop.rs`（`compute_loop_click_through`）与 `DraggableOverlayPanel.tsx:59-130`（整面板指针捕获 + 按钮守卫 + `onLostPointerCapture`），未发现阻塞拖拽的逻辑缺陷。
- **验证步骤**：请用户从系统托盘「退出应用」彻底结束旧进程，重新运行 `0d62c7c` 实测 `Alt+L` 解锁拖拽己方与对方牌库；若重启后仍复现，再排查 `OpponentPanel` 区域是否被更高 `z-index` 元素遮挡。

---

## 2. Issue B 根因分析与修复方案（离开 MTGA 后自动隐藏失效）

- **源码实锤根因 ①（`src-tauri/src/overlay/poll_loop.rs:91-102`）**：
  ```rust
  let overlay_is_foreground =
      overlay_hwnd != 0 && platform.foreground_window() == overlay_hwnd;
  let mtga_state = if overlay_is_foreground {
      MtgaFocusState::VisibleFocused
  } else { ... };
  ```
  `overlay_is_foreground` 在最外层直接短路，**覆盖了 `mtga_opt` 的 `Minimized` 与 `NotFound`**！只要用户点过热区或刚从编辑态解锁、导致 `overlay_hwnd` 持有前台焦点，即便随后最小化或关闭 MTGA，`mtga_state` 仍会被伪装成 `VisibleFocused`，自动隐藏永久失效。
- **现场因素 ②（`manager.rs:273`）**：若用户处于编辑态（`is_edit_mode == true`）时切离 MTGA，焦点自动隐藏按设计暂停（需先 `Alt+L` 锁定后再测自动隐藏）。
- **代码级修复方案**：
  1. 抽纯函数 `classify_mtga_focus(mtga_opt: Option<&GameWindowMetrics>, overlay_is_foreground: bool) -> MtgaFocusState`：
     - `None` → 恒返回 `NotFound`（绝不允许 `overlay_is_foreground` 伪装）；
     - `Some(m) if m.minimized` → 恒返回 `Minimized`（绝不允许 `overlay_is_foreground` 伪装）；
     - `Some(m) if m.focused || overlay_is_foreground` → `VisibleFocused`；
     - `Some(_)` → `VisibleUnfocused`。
  2. 补充 `#[cfg(test)]` 单元测试覆盖上述 4 种状态（重点断言：MTGA `Minimized`/`None` 且 `overlay_is_foreground == true` 时不得返回 `VisibleFocused`）。
  3. 仅在 `(mtga_state, is_edit_mode, follow_focus, is_vis)` 状态四元组发生变化时输出 1 行 `info!` 日志（含 `fg_hwnd` / `overlay_hwnd` / `action`），零刷屏、便于后续实机秒级定责。

---

## 3. Batch 2 方案提案（Issue B 修复 + 分类筛选 + 移除己方坟场/放逐，严守 ≤ 4 核心文件）

| 核心文件 | 改动内容 |
|---|---|
| `src-tauri/src/overlay/poll_loop.rs` | Issue B 修复：`classify_mtga_focus` 纯函数 + 4 组单测 + 状态变化 `info!` 诊断日志 |
| `src/lib/deckSort.ts` | 新建纯函数模块：主类型归类（`生物 > 地 > 瞬间 > 法术 > 其他`）+ 固定排序（CMC 升序 → WUBRG 颜色序 → 牌名；全量视图地置底）+ Vitest 单测 |
| `src/components/overlay/PlayerDeckPanel.tsx` | 移除己方坟场/放逐 `ZoneSection`；顶部旧排序条改为单行类型分类栏（`全部 / 生物 / 法术 / 瞬间 / 其他 / 地`，`<Hotzone id="deck-type-filter">` 锁定态直接可点） |
| `src/components/overlay/OpponentPanel.tsx` | 移除正文区多余的灰色「对方牌库」重复子标题；接入同款单行类型分类栏（`<Hotzone id="opp-type-filter">`）与 `deckSort` 固定排序 |

*配套清理*：删除已无引用的 `ZoneSection.tsx`，补充中英文分类标签 i18n，同步调整 `debug_phase3e_verify.py` R4 / `debug_phase3f_verify.py` F2 不再强查 `ZoneSection`。

---

## 4. 协作分工正式确认

完全同意将以下分工写入双端协作协议并长期执行：
- **Neon（技术 Lead）**：负责问题根因思考、架构与交互方案设计、验收标准制定与独立代码审查；
- **DSH（本地编码端）**：负责打包实机现象、独立审阅 Neon 方案提出边界质疑、代码落地、跑通全量门禁与本地测试；
- **门禁原则**：双方审阅一致同意（Go）后再动代码，每批严守 ≤ 4 核心文件。

请 DSH 独立审阅 §2 与 §3 并回复意见，达成一致后立即放行 Batch 2。

**签字**：Gemini Neon（待 DSH 独立审阅确认）
