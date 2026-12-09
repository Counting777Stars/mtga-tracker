&lt;!-- exchange: neon -&gt; dsh | phase 3f directive | created: 2026-12-08 | baseline: 480a92a | channel: manual relay --&gt;

# Phase 3f 实机复测精修指令（Gemini Neon → DSH）

> **归档建议**：`reviews/phase3/exchange/inbox/2026-12-08-neon-phase3f-directive.md`
> **配套自检脚本**：`2026-12-08-neon-debug-phase3f-verify.py`（放进 `tools/debug_phase3f_verify.py` 运行，6/6 全绿后交回审查）
> **核心发现**：本轮复核 `480a92a` 源码，已 100% 定位到 **「己方坟场点不出来」** 与 **「部分卡图永久不加载」** 的代码级真凶，请直接按以下 5 项落地。

---

## 0. 用户原始 Prompt（按约定每份附原文）

> 实机：1.这个-1效果不行啊，模仿hdt或者火石的动效不好吗；2.部分卡图没有加载出来，过了一会儿也没有加载出来；3.mtga外部悬浮显示有闪烁显示卡图的问题；4.己方坟场这种信息的折叠还是点不出来（在非解锁状态的正常使用下），费用那个切换倒是好了。敌方就不用有什么坟场放逐区等了，明牌的卡牌（无论手牌还是战场还是堆叠等位置）直接显示 对方牌库（对手已出卡牌改成这个名字） 即可
>
> 等待对局开始这个悬浮栏取消显示吧，没什么用

---

## 1. 五项问题根因与修改指令

### F1 抽牌动效改为 HDT / 火石（Firestone）风格（移除 `-1` 徽标）

- **现状问题**：`CardBar.tsx:192-200` 在数量旁硬塞 `-1`/`+1` 文本徽标和 1200ms 蓝色常亮框，挤压牌名且观感生硬。
- **修改方案**：
  1. **彻底删除** `-1` / `+1` 变动文字徽标与常驻蓝色边框。
  2. **模仿 HDT / Firestone 柔和闪光 + 数量微弹**：
     - **数量减少（抽牌）**：牌条表面覆盖柔和暖金/亮白高光层（`rgba(255, 224, 130, 0.48)` → `0`）+ 右侧 `×N` 数量徽标瞬间轻弹（`scale(1.22) → 1.0`）并短暂点亮暖金色，持续 **700ms** `cubic-bezier(0.22, 1, 0.36, 1)` 平滑衰减；若牌张抽空（`remainingCount === 0`），闪光结束后再平滑过渡至置灰态。
     - **数量增加（洗回 / 对方牌库新增）**：同款翡翠绿柔光脉冲（`rgba(52, 211, 153, 0.42)` → `0`）+ 数量微弹 700ms。
     - **连抽重播**：`remainingCount` 连续变化时刷新 `changeSeq` 重播闪光。

---

### F2 根治「部分卡图永久未加载」（源码实锤两处 Bug）

- **真凶 ①（`src-tauri/src/commands/match_cmd.rs:116-119`）**：
  ```rust
  has_front.insert(*id, images.front_img_path.is_some() || images.art_crop_path.is_some());
  ```
  `CardBar` 渲染 `art_crop_path`，`CardHoverPreview` 渲染 `front_img_path`。用 **`||`** 导致只要本地缓存里命中其中一张，后端就判定已水合并永久跳过另一张图的后台下载！
- **真凶 ②（漏收区 + 半截文件误拉黑 + 失败无重试）**：
  - `OverlayApp.tsx:154-159` 的 `ensureCards` 漏掉了 `playerGraveyard` / `playerExile`；
  - `CardBar.tsx:47,133` 的 `failedPath` 若在图片刚落盘时读到半截文件触发 `onError`，会永久记住该路径不再加载。
- **修改方案**：
  1. `match_cmd.rs:116-119` 改为 **`&&`**：`images.front_img_path.is_some() && images.art_crop_path.is_some() && (!row.is_dfc || images.back_img_path.is_some())`。
  2. `OverlayApp.tsx` 与 `matchStore.ts` 补全收集 `playerGraveyard` / `playerExile` 的 `arenaId`。
  3. 图片缓存写盘改为「先写 `.tmp` 临时文件再原子 `rename`」，避免 WebView2 读到半截图片；后台水合单卡失败时记录 `warn` 并在 **3 秒后做 1 次退避重试**；前端收到 `cards:images_hydrated` 时，若对应卡牌路径更新或重新推送，允许 `CardBar` 清除 `failedPath` 重新加载。

---

### F3 根治「MTGA 外部悬浮闪烁显示卡图」

- **根因**：`poll_loop.rs:223-280` 在 MTGA 不在前台（如 250ms 失焦防抖期间或关闭焦点跟随时）仍在推送 `overlay:cursor_pos (visible: true)`；玩家在浏览器/桌面移动鼠标经过牌库坐标时，前端仍会触发 `hitTestHoverAtPoint` 弹出大卡图，随后失焦隐藏又消失，表现为闪烁卡图。
- **修改方案**：
  1. `poll_loop.rs` 推送 `overlay:cursor_pos` 前严格门控：仅当 `is_edit_mode || matches!(mtga_state, MtgaFocusState::VisibleFocused)` 时才允许 `visible = true`；否则强制把 `visible` 置为 `false`（推送一次即可），前端收到后立即 `clearHoverSession()` 清空悬浮卡图。
  2. `CardHoverPreview.tsx` 切换新卡首帧在 `useLayoutEffect` 完成实测高度前设 `opacity: 0`，避免测量前后 `top` 跳动闪一下。

---

### F4 根治「己方坟场锁定态点不出来」+ 精简「对方牌库」

- **己方坟场点不出来的 100% 实锤真凶（`manager.rs:21` + `PlayerDeckPanel.tsx:164` + `hotzoneStore.ts:16`）**：
  - `manager.rs:21` 硬编码了 `MAX_HOTZONE_HEIGHT: f64 = 96.0`；
  - 当牌库内容溢出时，`PlayerDeckPanel` 注册了右侧滚动条 `<Hotzone id="match-deck-scroll" className="... h-full w-4" />`，其实际高度为 **600–880px**（远超 `96.0`）！
  - `sanitize_hotzones`（`manager.rs:222-226`）发现 `match-deck-scroll` 超高后**整包拒收并返回 `Err`**，而 `hotzoneStore.ts:16` 写的是 `void setInteractiveHotzones(payload)` 静默吞掉了报错！
  - 结果：Rust 永远停留在牌库溢出前那次成功注册的旧列表（里面只有顶部常驻的 `deck-sort-bar`，所以费用排序条能点！），而后来挂载的 `zone-player-graveyard` / `zone-player-exile` 从未成功写入 Rust！
- **修复方案（热区）**：
  1. `manager.rs::sanitize_hotzones` 区分窄滚动条与常规按钮：允许细长垂直滚动条（`r.width <= 32.0`）高度上限放宽至 **`1400.0`**（常规按钮保持 `MAX_HOTZONE_WIDTH = 420.0` / `MAX_HOTZONE_HEIGHT = 120.0`）；且当单个热区异常越界时，记录 `warn` 并**跳过该单项**而非整包连坐拒收（同时保持 `MAX_HOTZONES` 总量与单热区面积上限防全屏吞输入）。
  2. `hotzoneStore.ts` 调用 `setInteractiveHotzones` 时不再静默吞错，捕获异常打 `console.warn`。
  3. 补充 Rust 单测：验证「`match-deck-scroll`（16×720）+ `deck-sort-bar`（250×24）+ `zone-player-graveyard`（250×22）」同包通过 `sanitize_hotzones` 且 3 个热区全部保留。
- **产品精简（对方牌库）**：
  1. `OpponentPanel.tsx` **移除敌方的「坟场」「放逐」两个 `ZoneSection`**，不再按手牌/战场/堆叠拆区；
  2. 将对手所有已暴露的明牌（已揭示手牌 + 战场/堆叠/已出卡牌，按 `arenaId` 去重聚合数量）统一合并展示在一个列表中，面板标题与区块标题统一改为 **「对方牌库」**（英文 `Opponent Deck`，i18n 中英文同步更新）。
  3. 限制赛开放费用行仍保留在 `OpponentPanel` 顶部（仅 `formatCategory === "limited"` 显示，非限制赛零渲染）。

---

### F5 取消显示「等待对局开始」悬浮栏

- 按用户要求，无对局时不再渲染 `WaitingStatusBar`（取消该常驻悬浮栏；未开局且非编辑态时悬浮层保持完全干净透明）。
- 进入编辑态且无对局时，保留牌库面板 / 对方牌库面板的虚线占位骨架供用户提前拖拽布局。
- `OverlayLayout` 仍对旧 JSON 中的 `waitingStatus` 字段保持 serde 宽容兼容，避免破坏旧持久化配置。

---

## 2. 交付与门禁要求

完成后运行以下全部门禁全绿再提交推送：
1. `python tools/debug_phase3f_verify.py .` → **6/6 PASSED**
2. `pnpm run check:all` → **0 FAIL**（含 `test:unit` + `arch_guard` 0 违规）
3. `cargo test` → 全部通过（含新增 `sanitize_hotzones` 滚动条+坟场同包回归单测）
4. `pnpm run build` → 通过

**签字**：Gemini Neon（Go for Phase 3f）
