# Phase 3g 热修实施报告：悬浮卡图 / 对方牌库 / 移除坟场放逐 / 按类型分类

> ⚠️ **已回退（2026-12-08）**：本批改动（连同 Phase 3h）在实机引发回归——顶部类型筛选锁定态点不动、
> 编辑态显示异常；代码已回退到 `25e3439`（Phase 3f 基线）。本报告与提交仅留档供 Neon 审查，勿视为已交付。

> 依据：Neon Phase 3g 热修指令（`reviews/phase3/exchange/inbox/2026-12-08-neon-phase3g-hotfix.md`，
> baseline `40b42ca`）+ 用户实机反馈。
> 状态：**H1–H4 全部完成**，3e/3f 自检脚本 6/6，待实机复测。

## 1. H1 悬浮卡图闪现一帧后消失

- **根因确认**：`useLayoutEffect`（measure → `setPaintReady(true)`）先于 `useEffect`
  （`setPaintReady(false)`）执行；绘制后被动 effect 又把 opacity 清 0，且 layout effect 依赖
  未变不会重跑 → 卡图只闪一帧。
- **修复**：删除 `paintReady` 状态，改为派生可见性：
  `measured: { key, height }`，`isMeasured = measured.key === hoverKey && height > 0`；
  `opacity: isMeasured ? 1 : 0`，`estimatedHeight` 在实测前用旧估值兜底。
  切换新卡首帧天然隐身、同帧 measure 后立即稳定显示，零闪跳、不消失。

## 2. H2 对方牌库漏掉法术 / 瞬间 / 已进坟卡牌

- **根因确认**：`match_snapshot.rs` 仍保留旧版分栏过滤
  `.filter(|played| played.zone != "graveyard" && played.zone != "exile")`；
  法术/瞬间结算后立即进坟场、阵亡生物进坟场，被整行筛掉，只剩战场上的生物和地。
- **修复**：删除该 filter，`opponent_played` 完整输出本局所有已暴露/使用过的非衍生物卡牌
  （战场/堆叠/坟场/放逐/统帅区）。
- **回归单测**：新增 `opponent_played_keeps_graveyard_and_exile_entries`，构造
  graveyard/exile/battlefield 三条记录，断言全部出现在 snapshot.opponent_played。
- 指令中的「顺手收口 `requestHotzoneResync` 到 useEffect」已在上一轮 `25e3439` 完成
  （其 baseline `40b42ca` 早于该提交），本轮确认无遗留。

## 3. H3 取消显示己方/敌方坟场、放逐区

- `PlayerDeckPanel` 移除两个 `ZoneSection` 渲染与 import；`ZoneSection.tsx` 已无引用，**删除文件**；
- `OverlayApp` 的 `ensureCards` 不再收集 `playerGraveyard` / `playerExile`（无 UI 需求，避免无谓水合）；
- 同步更新两个自检脚本的产品预期：
  - `debug_phase3e_verify.py` R4 不再要求 `ZoneSection.tsx` 使用 `<Hotzone>`；
  - `debug_phase3f_verify.py` F2 不再要求 `OverlayApp` 收集 `playerGraveyard`。
  （这是需求变更而非放宽门禁：对应的 UI 已删除，检查项随产品同步。）

## 4. H4 牌库排序改为「按类型分类查看 + 固定默认排序」

- 新增 `src/lib/deckSort.ts`（己方牌库与对方牌库共用）：
  - 复合类型主类优先级 **生物 > 地 > 瞬间 > 法术 > 其他**；
  - 默认排序：**CMC 升序 → 同费颜色序 W→U→B→R→G→多色→无色 → 同名按牌名字典序**；
  - 「全部」视图地牌固定置底。
- `PlayerDeckPanel`：
  - 删除旧「费用/类型/颜色/名称/地置底」按钮与 `landsLast` UI；
  - 顶部新增分类筛选条：**全部 / 生物 / 法术 / 瞬间 / 其他 / 地**（带该类剩余张数，`<Hotzone id="deck-type-filter">` 锁定态可直接点）；
  - 选中分类只显示该分类；空分类显示占位提示。
- `OpponentPanel` 的「对方牌库」同样使用默认排序，保持一致体验。
- 旧后端 `match_deck_view` 配置保持向后兼容（不再有 UI 写入，不影响旧 JSON 反序列化）；
- i18n 补齐 `deckFilterAll / Creature / Sorcery / Instant / Other / Land / deckFilterEmpty` 中英文。

## 5. 验证

```text
cargo test                                -> 76 项：34 单测 + 20 回放 + 11 Phase1（1 ignored）+ 5 Phase2 + 6 Phase3b
                                             （新增 1 条 opponent_played 坟场/放逐回归单测）
python tools/debug_phase3e_verify.py .    -> 6/6 PASSED（检查项随 H3 产品变更同步）
python tools/debug_phase3f_verify.py .    -> 6/6 PASSED（同上）
pnpm run typecheck                        -> 0 error
pnpm run build                            -> 待本轮门禁输出
pnpm run check:all                        -> 0 FAIL（test:unit 3 / check_layout 0/0/0 / arch_guard 违规 0）
```

## 6. 实机复测清单（Phase 3g）

1. 悬停卡图：稳定显示、不再一帧后消失；中英混排预览不越界。
2. 对方牌库：法术、瞬间、已阵亡生物、已进坟/放逐的牌都出现，不再只有生物和地。
3. 己方/敌方坟场、放逐折叠栏消失；牌库、对方牌库布局不受影响。
4. 牌库顶部出现类型筛选条（全部/生物/法术/瞬间/其他/地，带数量）；锁定态可直接点。
5. 默认排序：CMC 从小到大，同费按 W→U→B→R→G→多色→无色，同费同色按名称；「全部」视图地牌置底。
6. 对方牌库排序与己方一致。
