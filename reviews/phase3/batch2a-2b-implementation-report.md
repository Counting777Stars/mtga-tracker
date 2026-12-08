# Batch 2A / 2B 实施报告

> 依据：Neon `inbox/2026-12-09-neon-batch2-go.md`（Mutual Go，采纳 2A/2B 拆分与全部约束）。
> 基线：`670c465`。2A 单独提交 `88a3d43`；2B 本批。

## 1. Batch 2A — 自动隐藏修复（`poll_loop.rs` 单文件）

- **根因（Neon 定位，Lead 已核实）**：`overlay_is_foreground` 在最外层短路 `mtga_state`，只要 overlay 持有前台焦点，
  即便 MTGA 已最小化/关闭也会被当成 `VisibleFocused` → `follow_focus` 自动隐藏永久不触发。
- **修复**：新增纯函数 `classify_mtga_focus(mtga, overlay_is_foreground)`：
  - `None` → `NotFound`；`Minimized` → `Minimized`（均不可被 overlay 前台覆盖）；
  - 未最小化且（MTGA focused 或 overlay 前台）→ `VisibleFocused`；否则 `VisibleUnfocused`。
- **单测**：4 组（None/最小化/overlay 前台/focused 与 unfocused），重点断言 `Minimized`/`None` 不被覆盖。
- **诊断日志**：焦点四元组 `(mtga_state, is_edit_mode, follow_focus, is_vis)` 变化时输出 1 行 `info!`
  （含 `action / fg_hwnd / overlay_hwnd / mtga_focused / mtga_present`），不刷屏。
- 验证：`cargo test` 41 单测全绿；`check:all` 0 FAIL。

## 2. Batch 2B — 分类筛选 + 移除己方坟场/放逐

| 文件 | 改动 |
|---|---|
| `src/lib/deckSort.ts`（新） | 分类（生物 > 地 > 瞬间 > 法术 > 其他）+ 默认排序（CMC 升序 → WUBRG → 多色 → 无色 → 名称；全量视图地牌置底）；`DECK_FILTER_OPTIONS` 共享给双面板 |
| `src/lib/deckSort.test.ts`（新） | 4 组 Vitest：复合类型归类、颜色/费用排序、地牌置底、不修改原数组 |
| `src/components/overlay/PlayerDeckPanel.tsx` | 移除己方坟场/放逐 `ZoneSection` 与旧排序按钮；顶部改单行类型分类栏（六类带剩余数量、`<Hotzone id="deck-type-filter">`、`h-6` 不换行）；按 `deckSort` 默认排序 |
| `src/components/overlay/OpponentPanel.tsx` | 去掉正文重复「对方牌库」子标题；新增同款单行分类栏（`<Hotzone id="opp-type-filter">`）；共用 `deckSort` 排序 |
| `src/i18n/{zh,en}.json` | 新增 `deckFilter*`、`deckFilterEmpty` 中英文案 |
| `ZoneSection.tsx` | 已无引用，删除（3e 自检 R4 同步移除该检查） |
| `package.json` | `test:unit` 从单文件改为 `vitest run src/lib`（让新单测进入 `check:all`；**唯一超出确认清单的改动**，仅门禁接线，无功能变化） |
| `tools/debug_phase3e_verify.py` | R4 移除 `ZoneSection` 检查（随产品删除同步） |

- 保留 `OverlayApp` 的 graveyard/exile 水合与 `debug_phase3f_verify.py`（3f F2 继续绿灯，缩小爆炸半径）。
- 保留后端 `match_deck_view` 存储兼容（前端不再写旧排序 UI）。

## 3. 验证

```text
cargo test                                -> 41 单测（2A 新增 4 组）+ 回放/Phase 测试全绿
pnpm run test:unit                        -> 2 文件 / 7 tests（deckSort 4 + hotzone 3）
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 325.75 kB / CSS 73.34 kB
pnpm run check:all                        -> 0 FAIL（check_layout 0/0/0 / arch_guard 违规 0）
debug_phase3e_verify / debug_phase3f_verify -> 6/6、6/6
```

## 4. 用户实机验收清单

1. 开启「跟随焦点」后：**Alt-Tab 离开 / 最小化 / 关闭 MTGA** → 悬浮窗自动隐藏；回到 MTGA 自动出现。
2. 解锁后可拖拽己方与对方牌库（需运行包含 2A/2B 的新构建）；编辑态无重复青色条。
3. 己方牌库顶部：单行分类栏「全部/生物/法术/瞬间/其他/地」带数量，锁定态可直接点；无坟场/放逐栏。
4. 对方牌库同样有单行分类栏，锁定态可点。
5. 默认排序：CMC 升序 → 同费 W→U→B→R→G→多色→无色 → 名称；「全部」视图地牌置底；对方同排序。
6. 若自动隐藏仍异常：把 `%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log` 最后几行发我（现在有焦点状态变化日志可定位）。
