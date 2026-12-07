import type {
  CardMeta,
  DeckCardEntry,
  ManaColor,
  MatchLiveCardCount,
  MatchLiveSnapshot,
  MatchOverlayState,
} from "@/types/tracker";

/**
 * Phase 3b 前端纯适配层（v4 §4.2）。
 *
 * 只做 `MatchLiveSnapshot` → `MatchOverlayState` 的单向映射：
 * 不产生副作用、不发请求、不读全局 store，方便 4 个既有悬浮窗面板
 * （PlayerDeckPanel / OpponentPanel / BombAlertToast / LimitedTricksWidget）
 * 继续以 `s.matchState` 取数并保持 Props 零改动。
 */
export type MatchAdapterTranslate = (
  key: string,
  options?: { defaultValue?: string }
) => string;

type CardCache = Record<number, CardMeta>;

const MANUAL_MANA_COLORS: readonly ManaColor[] = ["W", "U", "B", "R", "G"];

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
  const cached: CardMeta | undefined = cardCache[arenaId];
  return cached ?? createPlaceholderCard(arenaId);
}

function toDeckCardEntries(
  counts: MatchLiveCardCount[],
  cardCache: CardCache,
  useInitialAsRemaining = false
): DeckCardEntry[] {
  return counts.map((count) => ({
    card: resolveCard(cardCache, count.arenaId),
    initialCount: count.initialCount,
    // 对手已出牌没有「剩余」概念：用已见张数渲染 ×N（Phase 3b F2，消灭 ×0）。
    remainingCount: useInitialAsRemaining
      ? count.initialCount
      : count.remainingCount,
    // 后端已按 0~1 给出（playerDeck: hypergeom(draws=1)；opponentPlayed: 0），原样透传。
    drawProbability: count.drawProbability,
  }));
}

/**
 * 明牌优先（负数 instanceId 与真实实例 id 不冲突），再按
 * `opponentHandCount - revealed.length` 补齐隐藏手牌槽位。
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

function buildManualOpenMana(
  manual: MatchLiveSnapshot["manualOpenMana"]
): MatchOverlayState["opponentOpenMana"] {
  const availableColors = createEmptyManaColors();
  for (const color of MANUAL_MANA_COLORS) {
    const value = manual.colors[color];
    availableColors[color] = typeof value === "number" ? value : 0;
  }
  return {
    isAutoMode: false,
    totalOpenMana: manual.total,
    availableColors,
  };
}

function buildAutoOpenMana(
  snapshot: MatchLiveSnapshot,
  cardCache: CardCache
): MatchOverlayState["opponentOpenMana"] {
  const availableColors = createEmptyManaColors();
  for (const arenaId of snapshot.opponentOpenManaLandGrpIds) {
    const card: CardMeta | undefined = cardCache[arenaId];
    if (!card) {
      continue;
    }
    for (const color of card.colors) {
      availableColors[color] += 1;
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
  t: MatchAdapterTranslate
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
    turnNumber: snapshot.turnNumber,
    onPlay: snapshot.onPlay,
    playerLibraryCount: snapshot.playerLibraryCount,
    playerLandsRemaining: snapshot.playerLandsRemaining,
    playerDeck: toDeckCardEntries(snapshot.playerDeck, cardCache),
    opponentPlayed: toDeckCardEntries(snapshot.opponentPlayed, cardCache, true),
    opponentHandSlots: buildOpponentHandSlots(snapshot, cardCache),
    // Phase 4 之前：威胁 / 诡计 / 炸弹预警由适配层统一取空。
    opponentThreats: [],
    opponentOpenMana: snapshot.manualOpenMana.enabled
      ? buildManualOpenMana(snapshot.manualOpenMana)
      : buildAutoOpenMana(snapshot, cardCache),
    limitedTricks: [],
    recentBombAlert: null,
  };
}
