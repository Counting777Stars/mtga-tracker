import type {
  CardMeta,
  CombatTrickCandidate,
  DeckCardEntry,
  DeckSortKey,
  ManaColor,
  MatchDeckViewPrefs,
  MatchLiveCardCount,
  MatchLiveSnapshot,
  MatchOverlayState,
  ThreatItem,
  ThreatPredictionReason,
  ThreatPredictionSnapshot,
} from "@/types/tracker";

/**
 * Phase 3b/3c 前端纯适配层。
 *
 * 只做 `MatchLiveSnapshot` → `MatchOverlayState` 的单向映射：
 * 不产生副作用、不发请求、不读全局 store，方便 4 个既有悬浮窗面板
 * 继续以 `s.matchState` 取数。
 *
 * 3c-2 增补：牌库排序/地牌置底/同名印制聚合（ruling D3）、
 * `justChanged` 扫光（D5）、双方坟场/放逐区（D5）。
 */
export type MatchAdapterTranslate = (
  key: string,
  options?: { defaultValue?: string; value?: number }
) => string;

type CardCache = Record<number, CardMeta>;

const MANUAL_MANA_COLORS: readonly ManaColor[] = ["W", "U", "B", "R", "G"];
const COLOR_RANK: Record<string, number> = { W: 0, U: 1, B: 2, R: 3, G: 4 };

export const DEFAULT_DECK_VIEW: MatchDeckViewPrefs = {
  sortKey: "cmc",
  landsLast: true,
};

/** cardCache 未命中时构造完整占位 `CardMeta`：`Card #${arenaId}` + 无图渐变底纹。 */
function createPlaceholderCard(arenaId: number): CardMeta {
  return {
    arenaId,
    nameEn: `Card #${arenaId}`,
    nameZh: null,
    setCode: "",
    manaCost: "",
    cmc: 0,
    colors: [],
    types: [],
    typeLineZh: null,
    rarity: "common",
    orderMythic: 0,
    orderColor: 0,
    enText: "",
    zhText: "",
    isDfc: false,
    backZhName: null,
    backZhText: null,
    localArtCropPath: null,
    localFrontImgPath: null,
    localBackImgPath: null,
    frontImgLang: "zh",
  };
}

function resolveCard(cardCache: CardCache, arenaId: number): CardMeta {
  return cardCache[arenaId] ?? createPlaceholderCard(arenaId);
}

function isLand(card: CardMeta): boolean {
  return card.types.some((type) => type.toLowerCase() === "land");
}

function colorRank(card: CardMeta): number {
  if (card.colors.length === 0) {
    return 9;
  }
  return Math.min(...card.colors.map((color) => COLOR_RANK[color] ?? 9));
}

function displayName(card: CardMeta): string {
  return (card.nameZh || card.nameEn).toLowerCase();
}

function compareEntries(
  left: DeckCardEntry,
  right: DeckCardEntry,
  sortKey: DeckSortKey,
  landsLast: boolean
): number {
  if (landsLast) {
    const landDelta = Number(isLand(left.card)) - Number(isLand(right.card));
    if (landDelta !== 0) {
      return landDelta;
    }
  }
  if (sortKey === "type") {
    const typeDelta = (left.card.types[0] ?? "").localeCompare(
      right.card.types[0] ?? ""
    );
    if (typeDelta !== 0) {
      return typeDelta;
    }
  } else if (sortKey === "color") {
    const colorDelta = colorRank(left.card) - colorRank(right.card);
    if (colorDelta !== 0) {
      return colorDelta;
    }
  }
  if (sortKey !== "name") {
    const cmcDelta = left.card.cmc - right.card.cmc;
    if (cmcDelta !== 0) {
      return cmcDelta;
    }
  }
  return displayName(left.card).localeCompare(displayName(right.card));
}

function toDeckCardEntries(
  counts: MatchLiveCardCount[],
  cardCache: CardCache,
  useInitialAsRemaining = false
): DeckCardEntry[] {
  return counts.map((count) => ({
    card: resolveCard(cardCache, count.arenaId),
    initialCount: count.initialCount,
    // 对手已出牌没有「剩余」概念：用已见张数渲染 ×N（Phase 3b F2）。
    remainingCount: useInitialAsRemaining
      ? count.initialCount
      : count.remainingCount,
    drawProbability: count.drawProbability,
    ...(count.justChanged ? { justChanged: count.justChanged } : {}),
  }));
}

/** 同名不同印制在展示层聚合累加（ruling D3）。 */
function aggregateByName(entries: DeckCardEntry[]): DeckCardEntry[] {
  const grouped = new Map<string, DeckCardEntry>();
  for (const entry of entries) {
    const key = entry.card.nameEn.trim().toLowerCase();
    const existing = grouped.get(key);
    if (!existing) {
      grouped.set(key, { ...entry });
      continue;
    }
    existing.initialCount += entry.initialCount;
    existing.remainingCount += entry.remainingCount;
    existing.drawProbability = Math.max(
      existing.drawProbability,
      entry.drawProbability
    );
    existing.justChanged = entry.justChanged ?? existing.justChanged;
  }
  return [...grouped.values()];
}

function buildPlayerDeck(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache,
  deckView: MatchDeckViewPrefs
): DeckCardEntry[] {
  return aggregateByName(
    toDeckCardEntries(snapshot.playerDeck, cardCache)
  ).sort((left, right) =>
    compareEntries(left, right, deckView.sortKey, deckView.landsLast)
  );
}

function buildOpponentPlayed(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache
): DeckCardEntry[] {
  return toDeckCardEntries(snapshot.opponentPlayed, cardCache, true).sort(
    (left, right) => compareEntries(left, right, "cmc", false)
  );
}

function buildZoneEntries(
  counts: MatchLiveCardCount[],
  cardCache: CardCache
): DeckCardEntry[] {
  return toDeckCardEntries(counts, cardCache).sort((left, right) =>
    compareEntries(left, right, "cmc", false)
  );
}

/**
 * 明牌优先（负数 instanceId 与真实实例 id 不冲突），再补齐隐藏手牌槽位。
 * 3c-2 起隐藏手牌不再逐张渲染 `T0`，面板改用 `手牌 ×N` 徽标，这里只保留数据形状。
 */
function buildOpponentHandSlots(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache
): MatchOverlayState["opponentHandSlots"] {
  const revealedIds = snapshot.opponentRevealedHandGrpIds;
  const slots: MatchOverlayState["opponentHandSlots"] = [];

  revealedIds.forEach((arenaId, index) => {
    const revealedCard: CardMeta | undefined = cardCache[arenaId];
    slots.push({
      instanceId: -(index + 1),
      drawnTurn: 0,
      isOpeningHand: false,
      zone: "hand",
      ...(revealedCard ? { revealedCard } : {}),
    });
  });

  const hiddenCount = Math.max(
    0,
    snapshot.opponentHandCount - revealedIds.length
  );
  for (let index = 0; index < hiddenCount; index += 1) {
    slots.push({
      instanceId: -(revealedIds.length + index + 1),
      drawnTurn: 0,
      isOpeningHand: false,
      zone: "hand",
    });
  }

  return slots;
}

function createEmptyManaColors(): Record<ManaColor, number> {
  return { W: 0, U: 0, B: 0, R: 0, G: 0, C: 0 };
}

function translateReasons(
  reasons: ThreatPredictionReason[],
  t: MatchAdapterTranslate
): string[] {
  return reasons.map((reason) =>
    t(reason.key, {
      defaultValue: reason.key,
      ...(typeof reason.value === "number" ? { value: reason.value } : {}),
    })
  );
}

function ptTextOf(power?: number, toughness?: number): string {
  if (typeof power !== "number" || typeof toughness !== "number") {
    return "";
  }
  return `${power}/${toughness}`;
}

/** Phase 4A-2：Rust 轻量预测信封 → 既有 `ThreatItem`（仅 threat 类）。 */
function buildPredictionThreats(
  prediction: ThreatPredictionSnapshot | undefined,
  cardCache: CardCache,
  t: MatchAdapterTranslate
): ThreatItem[] {
  if (!prediction) {
    return [];
  }
  const threats: ThreatItem[] = [];
  for (const item of prediction.items) {
    if (item.kind !== "threat") {
      continue;
    }
    const card = cardCache[item.arenaId];
    if (!card) {
      continue;
    }
    const zone =
      item.zone === "stack" || item.zone === "revealed_hand"
        ? item.zone
        : "battlefield";
    threats.push({
      instanceId: item.instanceId ?? item.arenaId,
      card,
      zone,
      tier: item.tier,
      threatScore: item.score,
      ptText: ptTextOf(item.power, item.toughness),
      isTapped: item.isTapped ?? false,
      isToken: false,
      count: Math.max(1, item.count ?? 1),
      reasons: translateReasons(item.reasons, t),
      isSideboard: item.isSideboard,
      inclusionRate: item.inclusionRate,
      sourceKind: item.sourceKind,
    });
  }
  return threats;
}

/** Phase 4A-2：开放费用互动候选（`kind === "trick"`）。 */
function buildPredictionTricks(
  prediction: ThreatPredictionSnapshot | undefined,
  cardCache: CardCache,
  t: MatchAdapterTranslate
): CombatTrickCandidate[] {
  if (!prediction) {
    return [];
  }
  const tricks: CombatTrickCandidate[] = [];
  for (const item of prediction.items) {
    if (item.kind !== "trick") {
      continue;
    }
    const card = cardCache[item.arenaId];
    if (!card) {
      continue;
    }
    tricks.push({
      card,
      tags: translateReasons(item.reasons, t),
      tagKeys: item.reasons.map((reason) => reason.key),
      isSideboard: item.isSideboard,
      inclusionRate: item.inclusionRate,
      sourceKind: item.sourceKind,
    });
  }
  // 4A-3 实机反馈：互动牌按常规列表规则（CMC 升序 → 名称）展示，不按评分排序。
  tricks.sort(
    (left, right) =>
      left.card.cmc - right.card.cmc ||
      (left.card.nameZh ?? left.card.nameEn).localeCompare(
        right.card.nameZh ?? right.card.nameEn
      )
  );
  return tricks;
}

/** Phase 4A-2：后端权威 `bombAlert`（窗口期内保留，避免每帧重复提示）。 */
function buildPredictionBombAlert(
  prediction: ThreatPredictionSnapshot | undefined,
  cardCache: CardCache,
  t: MatchAdapterTranslate
): ThreatItem | null {
  const bomb = prediction?.bombAlert;
  if (!bomb || (prediction?.bombAlertUntilMs ?? 0) <= Date.now()) {
    return null;
  }
  const card = cardCache[bomb.arenaId];
  if (!card) {
    return null;
  }
  return {
    instanceId: bomb.instanceId ?? bomb.arenaId,
    card,
    zone: "battlefield",
    tier: bomb.tier,
    threatScore: bomb.score,
    ptText: ptTextOf(bomb.power, bomb.toughness),
    isTapped: bomb.isTapped ?? false,
    isToken: false,
    count: Math.max(1, bomb.count ?? 1),
    reasons: translateReasons(bomb.reasons, t),
  };
}

function buildAutoOpenMana(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache
): MatchOverlayState["opponentOpenMana"] {
  const availableColors = createEmptyManaColors();
  const rustColors = snapshot.opponentOpenManaColors;
  if (rustColors && Object.keys(rustColors).length > 0) {
    // 3c-3：Rust 已用基本地名 + 产费文本算出权威色值，前端不再自行查 card.colors
    // （基本地在卡库里的 colors 是空数组，过去会全判 0）。
    for (const color of MANUAL_MANA_COLORS) {
      availableColors[color] = rustColors[color] ?? 0;
    }
  } else {
    for (const arenaId of snapshot.opponentOpenManaLandGrpIds) {
      const card: CardMeta | undefined = cardCache[arenaId];
      if (!card) {
        continue;
      }
      for (const color of card.colors) {
        availableColors[color] += 1;
      }
    }
  }
  return {
    isAutoMode: true,
    totalOpenMana: snapshot.opponentOpenManaTotal,
    availableColors,
  };
}

export function adaptLiveSnapshotToOverlayState(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache,
  t: MatchAdapterTranslate,
  deckView: MatchDeckViewPrefs = DEFAULT_DECK_VIEW
): MatchOverlayState {
  // 双保险：Rust 侧已统一无前缀 key，这里仍防御历史 `format.` 前缀与空白。
  const formatKey =
    (snapshot.formatKey || "").replace(/^format\./, "").trim() || "unknown";
  const formatLabel = t(`format.${formatKey}`, { defaultValue: formatKey });

  return {
    inMatch: snapshot.inMatch,
    matchId: snapshot.matchId,
    formatCategory: snapshot.formatCategory,
    formatLabel,
    setCode: snapshot.setCode,
    gameNumber: snapshot.gameNumber,
    turnNumber: snapshot.turnNumber,
    onPlay: snapshot.onPlay,
    playerLibraryCount: snapshot.playerLibraryCount,
    playerLandsRemaining: snapshot.playerLandsRemaining,
    playerDeck: buildPlayerDeck(snapshot, cardCache, deckView),
    opponentPlayed: buildOpponentPlayed(snapshot, cardCache),
    playerGraveyard: buildZoneEntries(snapshot.playerGraveyard, cardCache),
    playerExile: buildZoneEntries(snapshot.playerExile, cardCache),
    opponentGraveyard: buildZoneEntries(snapshot.opponentGraveyard, cardCache),
    opponentExile: buildZoneEntries(snapshot.opponentExile, cardCache),
    opponentHandSlots: buildOpponentHandSlots(snapshot, cardCache),
    opponentThreats: buildPredictionThreats(snapshot.threatPrediction, cardCache, t),
    opponentOpenMana: buildAutoOpenMana(snapshot, cardCache),
    limitedTricks: buildPredictionTricks(snapshot.threatPrediction, cardCache, t),
    recentBombAlert: buildPredictionBombAlert(
      snapshot.threatPrediction,
      cardCache,
      t
    ),
    archetypeCandidates: snapshot.threatPrediction?.archetypeCandidates ?? [],
    selectedArchetypeId: snapshot.threatPrediction?.selectedArchetypeId,
    archetypeLocked: snapshot.threatPrediction?.selectedArchetypeLocked,
    metaFormatKey: snapshot.threatPrediction?.metaFormatKey,
    threatRatingsSource: snapshot.threatPrediction?.ratingsSource,
  };
}
