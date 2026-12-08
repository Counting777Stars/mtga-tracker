import type { CardMeta } from "@/types/tracker";

/** 牌库分类筛选（Phase 3g H4）。 */
export type DeckCategory =
  | "all"
  | "creature"
  | "sorcery"
  | "instant"
  | "other"
  | "land";

export const DECK_FILTER_OPTIONS: { key: DeckCategory; labelKey: string }[] = [
  { key: "all", labelKey: "overlay.deckFilterAll" },
  { key: "creature", labelKey: "overlay.deckFilterCreature" },
  { key: "sorcery", labelKey: "overlay.deckFilterSorcery" },
  { key: "instant", labelKey: "overlay.deckFilterInstant" },
  { key: "other", labelKey: "overlay.deckFilterOther" },
  { key: "land", labelKey: "overlay.deckFilterLand" },
];

const COLOR_ORDER: Record<string, number> = { W: 0, U: 1, B: 2, R: 3, G: 4 };

function hasType(card: CardMeta, type: string): boolean {
  return card.types.some((value) => value.toLowerCase() === type);
}

export function isLandCard(card: CardMeta): boolean {
  return hasType(card, "land");
}

/**
 * 多类型复合卡按 MTG 习惯归主类：生物 > 地 > 瞬间 > 法术 > 其他。
 * （神器生物→生物；结界生物→生物；地生物→生物；瞬间/法术双面等按前者优先）
 */
export function deckCategory(card: CardMeta): Exclude<DeckCategory, "all"> {
  if (hasType(card, "creature")) {
    return "creature";
  }
  if (hasType(card, "land")) {
    return "land";
  }
  if (hasType(card, "instant")) {
    return "instant";
  }
  if (hasType(card, "sorcery")) {
    return "sorcery";
  }
  return "other";
}

/** MTG 颜色序：W → U → B → R → G → 多色 → 无色。 */
function colorRank(card: CardMeta): number {
  if (card.colors.length === 0) {
    return 5;
  }
  if (card.colors.length > 1) {
    return 4;
  }
  return COLOR_ORDER[card.colors[0]] ?? 5;
}

function displayName(card: CardMeta): string {
  return (card.nameZh || card.nameEn).toLowerCase();
}

/**
 * 统一默认排序（Phase 3g H4）：CMC 升序 → 同费按颜色序 → 同名按牌名字典序。
 * `landsLast` 用于「全部」视图把地牌固定置底（避免 0 费地混进 0 费咒语）。
 */
export function compareDeckCards(
  left: CardMeta,
  right: CardMeta,
  landsLast: boolean
): number {
  if (landsLast) {
    const landDelta = Number(isLandCard(left)) - Number(isLandCard(right));
    if (landDelta !== 0) {
      return landDelta;
    }
  }
  const cmcDelta = left.cmc - right.cmc;
  if (cmcDelta !== 0) {
    return cmcDelta;
  }
  const colorDelta = colorRank(left) - colorRank(right);
  if (colorDelta !== 0) {
    return colorDelta;
  }
  return displayName(left).localeCompare(displayName(right));
}

/** 对任意带 `card` 的牌库条目做稳定排序（牌库与对方牌库共用）。 */
export function sortDeckEntries<T extends { card: CardMeta }>(
  entries: T[],
  landsLast = true
): T[] {
  return [...entries].sort((left, right) =>
    compareDeckCards(left.card, right.card, landsLast)
  );
}
