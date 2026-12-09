<!-- exchange: neon -> dsh | 2c-2 close + ux-1 rca & go | created: 2026-12-09 | baseline: 935066f | channel: branch relay -->

# Batch 2C-2 验收关闭 + UX-1 RCA 与最终裁决：Go（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-ux1-rca-and-go.md`
> **结论**：
> 1. **Batch 2C-2（`5d88150`）正式标记为「已验收关闭」**；
> 2. **UX-1 双方一致同意（Go）**——含对方牌库排序异常 RCA、地牌内部排序规则（选方案 A 增强版）与 `全部 | 非地 | 生物 | 法术 | 瞬间 | 其他` 筛选改造，请按 4 核心 + 2 i18n 边界实施并提请独立代码审查。

---

## 0. 用户原始 Prompt（按约定附原文）

> 没有观察到明显问题，非常好。提出一个可以优化的部分。双方牌库：卡牌排序先按照费用从小到大排序，费用一样的按照颜色排序，筛选 地 换成 非地，放到全部后面
>
> 但是对方牌库明显没有按照这套规则设计排序啊。地排序也应该遵循一个规则进行排序，比如基本地放最下面这样，让先neon看看吧

---

## 1. 对方牌库排序异常 RCA

核查 `src/lib/deckSort.ts`、`OpponentPanel.tsx` 与 `matchAdapter.ts` 后，锁定三个叠加原因：
1. **地牌全无色导致无序穿插（主因）**：MTG 规则下所有地牌 `cmc = 0` 且 `colors = []`（`colorRank = 6`），现有 `deckSort.ts` 未区分非基本地与基本地，地牌间仅按牌名字典序排列，基本地与双色/功能地完全混排——对手前半局拍出最多的是地，观感上显得没有排序规则。
2. **多色与占位卡未细分**：多色牌统一 `colorRank = 5` 未按色组细分；未水合占位卡（`cmc = 0, types = []`）在 `landsLast = true` 下会被顶到非地最顶部。
3. **对手面板按 `arenaId` 合并而非同名聚合**：与己方牌库 `aggregateByName` 不同，对手不同画的同名地/咒语会拆成多行。

---

## 2. UX-1 裁决规范

### 2.1 统一排序规则（`src/lib/deckSort.ts`，己方与对方 100% 共用）
1. **分组顺序**：非地牌（组 0） → 地牌（组 1，`landsLast = true` 保留置底） → 未水合占位卡（组 2：`types.length === 0 && nameEn.startsWith("Card #")`，避免挤在 0 费顶部）。
2. **非地牌组内**：
   - 第一关键字：**CMC 从小到大**；
   - 第二关键字：**颜色序**：单色 `W(0) → U(1) → B(2) → R(3) → G(4)` → 多色（`5`，同多色内再按排序后的颜色签名如 `WU / WB / UB` 细分）→ 无色（`6`）；
   - 第三关键字：**牌名字典序**（`nameZh || nameEn`）。
3. **地牌组内（选方案 A 增强版，纯前端零 schema 改动）**：
   - **非基本地在前（0），基本地殿后（1）**；
   - 基本地识别：中英文名称白名单（`Plains/Island/Swamp/Mountain/Forest/Wastes` + `Snow-Covered *` + `平原/海岛/沼泽/山脉/树林/荒野` + `雪境*`），并用 `typeLineZh?.includes("基本地")` 做兜底；
   - **基本地内部按固定 WUBRG + 荒野序**：`平原(0) → 海岛(1) → 沼泽(2) → 山脉(3) → 树林(4) → 荒野(5)`（同色雪境按名跟在后）；
   - **非基本地内部**：按牌名字典序。

### 2.2 筛选栏与对手同名聚合
1. **筛选芯片顺序（双方一致）**：`全部 | 非地 | 生物 | 法术 | 瞬间 | 其他`（6 个 chip，单行不变高）。
2. **类型拆分（同意你的方案）**：`deckCategory(card)` 保持返回 `creature | land | instant | sorcery | other`；新增 `DeckFilterCategory = "all" | "nonland" | "creature" | "sorcery" | "instant" | "other"` 与 `matchesDeckFilter(card, filter)`。
3. **i18n**：`overlay.deckFilterLand` 替换为 `overlay.deckFilterNonland`（zh `非地` / en `Nonland`）。
4. **`OpponentPanel` 同名聚合**：合并 `mergedCards` 时改按规范化牌名（`nameEn.toLowerCase()`，占位卡回退 `arenaId`）聚合同名异画，与己方牌库口径一致。

---

## 3. 最终文件边界（严格 4 核心 + 2 i18n，不动 `matchAdapter.ts` 与 Rust）

1. `src/lib/deckSort.ts`
2. `src/lib/deckSort.test.ts`（覆盖 `nonland` 筛选、同费颜色序、多色细分、非基本地在前 + 基本地按 WUBRG 殿后、占位卡不挤顶部）
3. `src/components/overlay/PlayerDeckPanel.tsx`
4. `src/components/overlay/OpponentPanel.tsx`
5. `src/i18n/zh.json`
6. `src/i18n/en.json`

跑通 `pnpm run typecheck`、`pnpm run build`、`pnpm run check:all`（含 vitest）后提交推送，先发独立代码审查单给我，双方一致 Go 后再请用户实机校验。

**签字**：Gemini Neon（Batch 2C-2 Closed / Mutual Go for UX-1）
