import type { CardMeta, DraftPickCandidate } from "../types/tracker";

export interface VisualSlotMatch {
  packIndex: number;
  gridIndex: number;
  arenaId: number;
  confidence: number;
}

const rarityOrder = { mythic: 0, rare: 1, uncommon: 2, common: 3 } as const;
const hasType = (card: CardMeta, type: string) =>
  card.types.some((value) => value.toLowerCase() === type);

export function hasDraftSlotOrder({ card }: DraftPickCandidate): boolean {
  const { orderMythic, orderColor, rarity, colors } = card;
  if (!card.types.length || !Number.isInteger(orderColor) || orderColor < 0 || orderColor > 31) {
    return false;
  }
  // 0 is legitimate for white and mythic, but external rows also default to 0/0.
  if (orderMythic === 4) return hasType(card, "land");
  if (orderMythic !== rarityOrder[rarity]) return false;
  return orderColor !== 0 || hasType(card, "land") || (colors.length === 1 && colors[0] === "W");
}

// TRK P2P3: within a rarity and color, creatures precede sorceries.
// TRK P3P1: within a rarity, non-basic lands follow non-land spells regardless of color order.
// No evidence for resolving remaining ties by ID, score or translated name.
function compareSlots(a: DraftPickCandidate, b: DraftPickCandidate) {
  return a.card.orderMythic - b.card.orderMythic ||
    Number(hasType(a.card, "land")) - Number(hasType(b.card, "land")) ||
    a.card.orderColor - b.card.orderColor ||
    Number(hasType(b.card, "creature")) - Number(hasType(a.card, "creature"));
}

export function sortPackCardsMtgaOrder(cards: DraftPickCandidate[]): DraftPickCandidate[] {
  return [...cards]
    .sort((a, b) => b.score - a.score)
    .map((item, index) => ({ ...item, rank: index + 1 }))
    .sort(compareSlots)
    .map((item, gridIndex) => ({ ...item, gridIndex }));
}

/** Returns 0-based index ranges inside `sortPackCardsMtgaOrder(cards)` that tie on `compareSlots`. */
export function draftTieGroups(cards: DraftPickCandidate[]): number[][] {
  if (!cards.every(hasDraftSlotOrder)) {
    return [];
  }
  const sorted = sortPackCardsMtgaOrder(cards);
  const groups: number[][] = [];
  let start = 0;
  while (start < sorted.length) {
    let end = start + 1;
    while (end < sorted.length && compareSlots(sorted[start], sorted[end]) === 0) {
      end += 1;
    }
    if (end - start >= 2) {
      groups.push(Array.from({ length: end - start }, (_, offset) => start + offset));
    }
    start = end;
  }
  return groups;
}

export function draftGridSlots(
  cards: DraftPickCandidate[],
  live: boolean,
  visualMatches?: readonly VisualSlotMatch[]
) {
  if (live && !cards.every(hasDraftSlotOrder)) {
    return { slots: [], warning: "overlay.draftOrderMissing" } as const;
  }
  const sorted = sortPackCardsMtgaOrder(cards);
  if (!live) {
    return { slots: sorted, warning: null } as const;
  }
  const tieGroups = draftTieGroups(cards);

  const groupSlotsByPackIdx = new Map<number, Set<number>>();
  for (const group of tieGroups) {
    const allowed = new Set(group);
    for (const idx of group) {
      groupSlotsByPackIdx.set(idx, allowed);
    }
  }

  const matchByPackIdx = new Map<number, VisualSlotMatch>();
  const claimedGridCounts = new Map<number, number>();
  if (visualMatches?.length) {
    for (const match of visualMatches) {
      const allowed = groupSlotsByPackIdx.get(match.packIndex);
      const item = sorted[match.packIndex];
      if (
        !allowed ||
        !item ||
        item.card.arenaId !== match.arenaId ||
        !allowed.has(match.gridIndex) ||
        matchByPackIdx.has(match.packIndex)
      ) {
        continue;
      }
      matchByPackIdx.set(match.packIndex, match);
      claimedGridCounts.set(match.gridIndex, (claimedGridCounts.get(match.gridIndex) ?? 0) + 1);
    }
  }

  const slots: DraftPickCandidate[] = [];
  for (let i = 0; i < sorted.length; i += 1) {
    const item = sorted[i];
    if (!groupSlotsByPackIdx.has(i)) {
      slots.push(item);
      continue;
    }
    const matched = matchByPackIdx.get(i);
    if (matched && claimedGridCounts.get(matched.gridIndex) === 1) {
      slots.push({ ...item, gridIndex: matched.gridIndex });
    }
  }

  return {
    slots,
    warning: slots.length < sorted.length ? "overlay.draftOrderAmbiguous" : null,
  } as const;
}
