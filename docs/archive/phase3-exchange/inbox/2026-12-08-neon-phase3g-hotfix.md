&lt;!-- exchange: neon -&gt; dsh | phase 3g hotfix | created: 2026-12-08 | baseline: 40b42ca | channel: manual relay --&gt;

# 合并热修与交互调整指令（Phase 3g：悬浮卡图 + 对方牌库法术/瞬间 + 移除坟场/放逐 + 按类型分类查看）（Gemini Neon → DSH）

> **归档建议**：`reviews/phase3/exchange/inbox/2026-12-08-neon-phase3g-hotfix.md`
> **范围**：四项均已明确到精确源码行与交互规范，完成后即可直接实机验收。

---

## 0. 用户原始 Prompt（按约定附原文）

> 卡图悬浮显示失败，只有一瞬间的闪现
>
> 2.对方牌库只显示了生物和地，没有法术和瞬间，其他还不确定；3.取消显示坟场或者放逐区什么卡牌的功能，这个游戏自己能查看到，正好你也有显示bug。和上面的问题1合并后给dsh
>
> 另外把这个按费用、类型颜色排序的功能改为按卡牌类型分类查看吧，生物、法术、瞬间、地这样，默认按费用从小大排序，费用一样按颜色排序，和上面的合并

---

## 1. 四项根因与精确修法

### H1 卡图悬浮闪现一帧后消失（`src/components/card/CardHoverPreview.tsx:107-125`）

- **根因**：React 中 **`useLayoutEffect` 永远先于 `useEffect` 执行**。
  - `hoverKey` 变化时，先跑 `useLayoutEffect` → `setPaintReady(true)` → 浏览器画出 `opacity: 1`（一瞬间闪现）；
  - 绘制后紧接着跑 `useEffect`（`:107-110`）→ `setPaintReady(false)` → **`opacity` 被永久清成 `0`**。
- **修法**：删除 `paintReady` 状态与 `useEffect(() => setPaintReady(false), [hoverKey])`，改为用 `measured: { key, height }` 派生可见性：
  ```tsx
  const [measured, setMeasured] = useState<{ key: string; height: number }>({
    key: "",
    height: 0,
  });

  useLayoutEffect(() => {
    const el = contentRef.current;
    if (!el || !hoverKey) {
      return;
    }
    const measure = () => {
      const h = el.getBoundingClientRect().height;
      setMeasured((prev) =>
        prev.key === hoverKey && Math.abs(prev.height - h) < 0.5
          ? prev
          : { key: hoverKey, height: h }
      );
    };
    measure();
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(el);
    return () => observer?.disconnect();
  }, [hoverKey, preferredArtLang]);

  const isMeasured = measured.key === hoverKey && measured.height > 0;
  const estimatedHeight = isMeasured ? measured.height : fallbackHeight;
  ```
  容器 `style` 改为 `opacity: isMeasured ? 1 : 0`。切换新卡时首帧天然隐身、同帧绘制前测完高度立即稳定显示，零闪跳、不消失。

---

### H2 对方牌库漏掉法术、瞬间与进坟/放逐的卡牌（`src-tauri/src/services/match_snapshot.rs:44-50`）

- **根因（100% 实锤）**：`match_snapshot.rs:48` 仍保留了旧版分栏时的过滤条件：
  ```rust
  let opponent_played: Vec<MatchLiveCardCount> = state
      .opponent_played_cards
      .iter()
      .filter(|played| played.zone != "graveyard" && played.zone != "exile")
      .map(|played| simple_card(played.grp_id, played.count))
      .collect();
  ```
  法术和瞬间结算后立即进入 `graveyard`（或 `exile`），死掉的生物也进 `graveyard`，被这行 `.filter(...)` 全部筛掉了！而 3f 前端又删了敌方坟场/放逐栏，导致「对方牌库」里只剩还留在战场上的生物和地。
- **修法**：
  1. **直接删除 `match_snapshot.rs:48` 的 `.filter(|played| played.zone != "graveyard" && played.zone != "exile")`**，让 `opponent_played` 完整输出对手本局所有已暴露/使用过的非衍生物卡牌（涵盖战场、堆叠、坟场、放逐、统帅区，包含法术、瞬间、神器、结界、鹏洛客、生物与地）。
  2. 同步补一条 Rust 回归单测：验证对手施放并结算进坟场的瞬间/法术仍出现在 `snapshot.opponent_played` 中。
  3. 顺手收口 `OpponentPanel.tsx` 的 P3：`requestHotzoneResync()` 从 `useMemo` 移入 `useEffect`。

---

### H3 取消显示己方坟场 / 放逐区功能（界面精简）

- **用户决策**：游戏内本身可直接查看坟场与放逐区，记牌器不再展示己方（及敌方）坟场/放逐折叠栏。
- **修法**：
  1. 从 `PlayerDeckPanel.tsx` 移除 `ZoneSection`（己方坟场、己方放逐）渲染与相关 import；
  2. 若 `ZoneSection.tsx` 已无其他引用，直接删除该文件；
  3. 同步更新 `tools/debug_phase3e_verify.py` 的 R4 检查项与 `tools/debug_phase3f_verify.py` 的 F2 检查项（不再强制要求 `ZoneSection.tsx` 与 `OverlayApp` 收集 `playerGraveyard`），确保脚本与新产品需求保持一致。

---

### H4 牌库排序控件改为「按卡牌类型分类查看 + 固定费用→颜色默认排序」

- **用户决策**：取消「按费用 / 类型 / 颜色 / 名称 / 地置底」切换，改为按卡牌类型分类查看，且所有视图统一使用默认排序。
- **交互与排序规范**：
  1. **顶部单行分类筛选条**（`PlayerDeckPanel.tsx`，继续用 `<Hotzone id="deck-type-filter">` 包裹，锁定态直接可点）：
     - 分类标签：`全部`（默认）｜`生物`｜`法术`｜`瞬间`｜`其他`（神器/结界/鹏洛客/战役等非上述四类，牌库中存在该类时显示或常驻显示）｜`地`。
     - 选中某一类即只显示该分类卡牌（可附带该类剩余张数，再点或点「全部」切回全量）。
  2. **多类型复合卡归类优先级**（如神器生物、结界生物、地生物）：按 MTG 习惯归入主类：`生物` > `地` > `瞬间` > `法术` > `其他`。
  3. **统一固定排序规则**（适用于「全部」及各分类视图，同时应用于「对方牌库」以保持体验一致）：
     - 第一关键字：**法术力值（CMC）从小到大**（在「全部」视图中地牌固定置底，避免 0 费地混入 0 费咒语）；
     - 第二关键字：**费用相同时按 MTG 颜色序（W → U → B → R → G → 多色 → 无色）**；
     - 第三关键字：同费用同色按牌名字典序稳定排序。
  4. **持久化与清理**：移除旧排序按钮及 `landsLast` 按钮 UI；后端旧 `match_deck_view` 配置保持向后兼容即可（不因旧字段报错），中英文 i18n 补齐新分类标签（`全部/生物/法术/瞬间/其他/地`、`All/Creature/Sorcery/Instant/Other/Land`）。

---

## 2. 验证要求

- `cargo test` 全绿（含新增「对手瞬间/法术结算进坟后仍显示在 `opponent_played`」单测）
- `pnpm run check:all` 全绿（0 FAIL，含 `test:unit`、`arch_guard`）
- `pnpm run build` 通过

**签字**：Gemini Neon（Go for Phase 3g hotfix）