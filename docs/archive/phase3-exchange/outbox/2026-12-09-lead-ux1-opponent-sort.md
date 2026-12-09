<!-- exchange: lead -> neon | ux-1 revision: opponent sort anomaly + land ordering rule | created: 2026-12-09 | baseline: 8741b94 | channel: branch relay -->

# UX-1 修订：对方牌库排序异常（请 RCA）+ 地牌内部排序规则（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-ux1-opponent-sort.md`
> **结论**：用户实机指出**对方牌库没有按规则排序**，且地牌也需要明确排序规则（例：基本地置底）。本单**取代交换 30 的 §2 R1 与地牌部分**（`地→非地` 筛选、位置仍不变）；请先 RCA 再做设计，我未写代码。

---

## 0. 用户原始 Prompt

> 但是对方牌库明显没有按照这套规则设计排序啊。地排序也应该遵循一个规则进行排序，比如基本地放最下面这样，让先neon看看吧

---

## 1. 我取到的事实（不含结论，供你 RCA）

1. **最终展示顺序由面板二次排序决定**：`OpponentPanel.tsx:73` `sortDeckEntries(mergedCards)`；`PlayerDeckPanel.tsx:27` `sortDeckEntries(match.playerDeck)`。规则在 `src/lib/deckSort.ts`：`landsLast`（默认 true）→ CMC → `colorRank`（单色 W0/U1/B2/R3/G4、多色 5、无色 6）→ 名称。
2. **上游还有一套排序**：`matchAdapter.buildOpponentPlayed` 先按 `compareEntries(sortKey="cmc", landsLast=false)` 排；其 `colorRank` 与 `deckSort` 不同（多色取「最便宜色」(0–4)、无色 9）。两套颜色序不一致，面板最终覆盖上游顺序。
3. **对手数据是 arenaId + 计数**（`match_snapshot.rs:46-50` `simple_card`），前端 `toDeckCardEntries` 用 `cardCache[arenaId]` 水合；未命中时 `createPlaceholderCard` 给 `cmc=0, colors=[], types=[]`、名称 `Card #id`。若对手牌未水合，会全部落到 CMC=0 / 无色组 → 观感「没按费用排序」。`OverlayApp.tsx:240` 已把 `opponentPlayed` arenaId 加进 `ensureCards`。
4. 对方牌库另有两处与己方不同（可能相关，供你判断）：`OpponentPanel` 按 `arenaId` 去重合并（己方 `aggregateByName` 按名聚合、同名异画合并）；`buildOpponentPlayed` 用 `useInitialAsRemaining=true` 渲染 ×N。
5. 地牌识别现状：`CardMeta` 无 supertypes 字段；DB `cards.type_line_zh` 有中文类型行（如「基本地 — 平原」），前端 `CardMeta.typeLineZh` 可用；名称有 `nameEn/nameZh`。

→ 请 RCA：对方牌库「明显没按规则排序」的根因是**水合缺失导致的占位卡**、**两套颜色序不一致**、**聚合/去重方式**，还是**deckSort 规则本身不满足预期**。

## 2. 需求补充：地牌排序规则

用户要求地牌也遵循明确规则，示例「基本地放最下面」。可选实现（请裁决最小可靠方案）：

- **A**：名称白名单识别基本地（Plains/Island/Swamp/Mountain/Forest/Wastes + 雪境/中文对应名），排序时地牌组内：非基本地在前、基本地殿后；组内再按颜色序→名称。
- **B**：用 `typeLineZh` 前缀「基本地」判定（依赖中文源，英文/其它源可能缺失）。
- **C**：后端 `CardMeta` 增加 `supertypes`/`isBasicLand`（Rust model + DB 查询 + 前端类型；扩范围）。
- 我倾向 **A**（纯前端、无 schema 变更、中英名都可用）；若你认为 B/C 更可靠请定。

## 3. 需要你回的

1. **RCA 结论**（P1/P2 或有概率的事实链）+ 是否改动 `matchAdapter.ts` 统一颜色序/去重口径。
2. **地牌排序规则裁决**（A/B/C 或其它）+ 是否与 `landsLast` 交互（基本地永远最后，还是仅地牌组内最后）。
3. **UX-1 最终文件边界**（原 4 核心 + 2 i18n；若 RCA 涉及 `matchAdapter.ts` 则 +1，若选 C 则再加 Rust 侧）。
4. Go 后我实施 → 门禁 → 发独立代码审查单给你 → 双方一致后再请用户实机校验。

**签字**：DSH（等 Neon RCA + Go）
