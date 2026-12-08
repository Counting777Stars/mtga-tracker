# Phase 3f 实施报告：实机复测精修（F1–F5）

> 依据：Neon Phase 3f 精修指令（`reviews/phase3/exchange/inbox/2026-12-08-neon-phase3f-directive.md`，
> baseline `480a92a`）+ 配套 `tools/debug_phase3f_verify.py`。
> 状态：**F1–F5 全部完成，3f 脚本 6/6、3e 脚本 6/6 全绿**，待用户实机复测。

## 1. 基线 → 结果

| 脚本 | 未修 | 修复后 |
|---|---|---|
| `debug_phase3f_verify.py` | **1/6**（仅 GUARD 绿） | **6/6 PASSED** |
| `debug_phase3e_verify.py` | 6/6 | 6/6（无回归） |

## 2. F1 抽牌动效改为 HDT / Firestone 风格

- 彻底移除 `−1/+1` 文本徽标与常亮描边；
- 数量减少 → 暖金柔光覆盖层；数量增加 → 翡翠绿柔光；均 **700ms** `cubic-bezier(0.22,1,0.36,1)` 衰减；
- `×N` 数量徽标同步 `scale(1.22)→1` 微弹并短暂点亮暖金色；
- 连抽同名牌时 `remainingCount` 连续变化 → 重置计时器 + `changeSeq` 重播；
- `prefers-reduced-motion` 下状态类仍保留（柔光动画退化为静态但可感知）。

## 3. F2 部分卡图永久不加载

- **真凶①确认**：`match_cmd.rs::hydrate` 的 `has_front` 原为 `front_img_path || art_crop_path`，命中一张就永久跳过另一张；
  已改为 **`front && art_crop && (!is_dfc || back)`**（DFC 同时要求背面）；
- **真凶②修复**：
  - `OverlayApp` 两处 `ensureCards` 补收 `playerGraveyard` / `playerExile` 的 `arenaId`；
  - 后台水合失败项记录 `warn` 后 **3 秒退避重试一次**并再次 `cards:images_hydrated` 推送；
  - `CardBar` / `CardPreviewFace` 的 `failedPath` 在卡图路径更新时自动清空，允许重新加载。
- **独立复核更正**：指令要求"写盘改 `.tmp` + 原子 rename"——该机制**已存在**（`sync/image_cache.rs` 的 `atomic_replace_file` / `.tmp` 写入），本轮无需改造；真正缺的是重试与前端失败记忆清除。

## 4. F3 MTGA 外部悬浮闪烁卡图

- **根因确认**：`poll_loop` 无条件推送 `overlay:cursor_pos(visible:true)`，MTGA 失焦后鼠标经过牌库坐标仍会触发 hover 大卡图；
- 修复：仅当 **编辑态** 或 `MtgaFocusState::VisibleFocused` 时允许 `visible=true`，否则强制 `false`；前端收到 `visible=false` 立即 `clearHoverSession()`（原有逻辑即支持）；
- `CardHoverPreview` 切换新卡首帧 `opacity:0`，实测高度完成后再显示，消除位置跳动闪一下。
- **对脚本的独立复核**：`debug_phase3f_verify.py` 的 F3 用 `poll_loop.find(...) - 220` 做切片，当首个 `CursorPosEvent` 出现在前 220 字符内时变成**负索引**（取到文件末尾），导致正确代码也被判红。已在 `tools/debug_phase3f_verify.py` 修正为 `max(0, index - 220)` 并留注释；建议 Neon 在源头同步修复。

## 5. F4 己方坟场锁定态点不出来 + 对方牌库精简

- **100% 确认 Neon 定位的根因**：`MAX_HOTZONE_HEIGHT = 96`，而牌库右侧滚动条热区高度 600–880px → `sanitize_hotzones` 整包 `Err` → `hotzoneStore` 静默吞错 → Rust 停留在旧列表，后续 `zone-player-graveyard` 等热区从未注册；
- 修复：
  1. 热区分两类上限：常规控件 **420×120**；窄垂直滚动条（宽度 ≤32px）允许 **1400px 高**；
  2. 单条异常热区改为 **`warn!` + 跳过该条**，不再整包拒收（超过 16 条总数仍整体拒绝）；`phase2_overlay` 测试同步更新契约；
  3. `hotzoneStore` 不再静默吞错，失败时 `console.warn` 并保留上一次成功列表；
  4. 新增 Rust 单测：`match-deck-scroll`(16×720) + `deck-sort-bar`(250×24) + `zone-player-graveyard`(250×22) 同包通过且 3 条全保留；异常单条被跳过但批次仍成功。
- 产品精简：`OpponentPanel` 移除敌方坟场/放逐 ZoneSection，所有已暴露明牌（已出牌 + 揭示手牌 + 战场威胁）按 `arenaId` 去重聚合为一个列表，面板标题与区块标题统一为 **「对方牌库」/ Opponent Deck**；限制赛开放费用行保留在顶部。

## 6. F5 取消「等待对局开始」悬浮栏

- `OverlayApp` 不再渲染 `WaitingStatusBar`；无对局且非编辑态时悬浮层保持完全透明干净；
- 编辑态且无对局时仍保留牌库/对方牌库虚线占位骨架供拖拽；
- `OverlayLayout` 的 `waitingStatus` 字段保留 serde 兼容，不破坏旧持久化配置。

## 7. 验证

```text
python tools/debug_phase3f_verify.py .   -> 6/6 PASSED
python tools/debug_phase3e_verify.py .   -> 6/6 PASSED（无回归）
cargo test                                -> 75 项：74 passed / 1 ignored（新增 2 条热区单测）
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 326.03 kB / CSS 72.43 kB
pnpm run check:all                        -> 0 FAIL（test:unit 3 passed / check_layout 0/0/0 / arch_guard 违规 0）
```

## 8.5 Neon 审查结果（2026-12-08，baseline `40b42ca`）

- **结论：Go（0 × P1 / 0 × P2 / 2 × P3 非阻塞）**，准予进入 6 项实机复测；审查单已归档
  `reviews/phase3/exchange/inbox/2026-12-08-neon-phase3f-code-review.md`（SHA-256 `02F489E9…4165F`）。
- Lead 独立核实两条 P3：
  1. **P3-2 属实**：`OpponentPanel` 的 `requestHotzoneResync()` 确实还在 `useMemo` 里（此前修复脚本静默失败未生效），
     已改为 `useEffect`，并在注释里写明原因；
  2. **P3-1 顺手收口**：威胁卡牌与已出牌按 `arenaId` 去重，只在尚未收录时补一条，避免 Phase 4 接入真实威胁数据后重复计数。
- 脚本复核：3e / 3f 均 6/6；Neon 已在源头记录 F3 负索引切片的修正。

## 9. 实机复测清单（本轮 5 条）

1. 抽牌时牌条出现暖金柔光 + `×N` 微弹（不再有 `−1` 文本）；洗回/对方新增出现翡翠绿柔光。
2. 进入对局一段时间后，**所有**牌（含坟场/放逐/对手已出牌）卡图都能加载；切换卡图语言后不再有永久空白牌。
3. 鼠标在浏览器/桌面移动经过悬浮区时**不再弹出**大卡图（MTGA 未聚焦时）。
4. 锁定态直接点击**己方**坟场/放逐表头可展开；展开后下方放逐仍可点；编辑态热区透视层可见对应青色框。
5. 对方面板标题为「对方牌库」，只显示一个合并列表（不再有敌方坟场/放逐分区）；限制赛仍有开放费用行。
6. 未开局时屏幕上不再出现「等待对局开始」栏；Alt+L 编辑态仍显示可拖占位骨架。
