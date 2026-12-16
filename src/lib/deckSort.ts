import type { CardMeta } from "@/types/tracker";

/** 牌种类（用于分类计数，不做筛选 chip）。 */
export type DeckCategory = "creature" | "sorcery" | "instant" | "other" | "land";

/** UX-1：筛选分类，双方牌库共用；`地` 改为 `非地` 并放在 `全部` 之后。 */
export type DeckFilterCategory =
  | "all"
  | "nonland"
  | "creature"
  | "sorcery"
  | "instant"
  | "other";

export const DECK_FILTER_OPTIONS: { key: DeckFilterCategory; labelKey: string }[] = [
  { key: "all", labelKey: "overlay.deckFilterAll" },
  { key: "nonland", labelKey: "overlay.deckFilterNonland" },
  { key: "creature", labelKey: "overlay.deckFilterCreature" },
  { key: "sorcery", labelKey: "overlay.deckFilterSorcery" },
  { key: "instant", labelKey: "overlay.deckFilterInstant" },
  { key: "other", labelKey: "overlay.deckFilterOther" },
];

const COLOR_ORDER: Record<string, number> = { W: 0, U: 1, B: 2, R: 3, G: 4 };

/** 基本地固定顺序：平原 → 海岛 → 沼泽 → 山脉 → 树林 → 荒野（中英名都认）。 */
const BASIC_LAND_ORDER: Record<string, number> = {
  plains: 0,
  island: 1,
  swamp: 2,
  mountain: 3,
  forest: 4,
  wastes: 5,
  平原: 0,
  海岛: 1,
  沼泽: 2,
  山脉: 3,
  树林: 4,
  荒地: 5,
  荒野: 5,
};

/** 雪境/覆雪前缀：同色雪境基本地排在普通基本地之后。 */
const SNOW_PREFIXES = ["snow-covered ", "snow covered ", "覆雪", "雪境"];

function hasType(card: CardMeta, type: string): boolean {
  return card.types.some((value) => value.toLowerCase() === type);
}

export function isLandCard(card: CardMeta): boolean {
  return hasType(card, "land");
}

/** `matchAdapter.createPlaceholderCard` 生成的未水合占位卡（无 types、名称 `Card #id`）。 */
export function isPlaceholderCard(card: CardMeta): boolean {
  return card.types.length === 0 && card.nameEn.startsWith("Card #");
}

/**
 * 多类型复合卡按 MTG 习惯归主类：生物 > 地 > 瞬间 > 法术 > 其他。
 * （神器生物→生物；结界生物→生物；地生物→生物；瞬间/法术双面按前者优先）
 */
export function deckCategory(card: CardMeta): DeckCategory {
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

/** UX-1：筛选匹配（`nonland` = 非地牌；其余按主类）。 */
export function matchesDeckFilter(
  card: CardMeta,
  filter: DeckFilterCategory
): boolean {
  if (filter === "all") {
    return true;
  }
  if (filter === "nonland") {
    return !isLandCard(card);
  }
  return deckCategory(card) === filter;
}

/** MTG 颜色序：W → U → B → R → G → 多色 → 无色。 */
function colorRank(card: CardMeta): number {
  if (card.colors.length === 0) {
    return 6;
  }
  if (card.colors.length > 1) {
    return 5;
  }
  return COLOR_ORDER[card.colors[0]] ?? 6;
}

/** 多色牌颜色签名（WUBRG 索引升序），用于多色组内细分（WU / WB / UB …）。 */
function colorSignature(card: CardMeta): number[] {
  return card.colors
    .map((color) => COLOR_ORDER[color] ?? 5)
    .sort((left, right) => left - right);
}

function compareColorSignature(left: number[], right: number[]): number {
  const length = Math.min(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    if (left[index] !== right[index]) {
      return left[index] - right[index];
    }
  }
  return left.length - right.length;
}

function displayName(card: CardMeta): string {
  return (card.nameZh || card.nameEn).toLowerCase();
}

interface BasicLandInfo {
  isBasic: boolean;
  /** 基本地固定色序（未知基本地排最后）。 */
  rank: number;
  snow: boolean;
}

function basicLandInfo(card: CardMeta): BasicLandInfo {
  const candidates = [card.nameEn.trim().toLowerCase(), (card.nameZh ?? "").trim()].filter(
    (name) => name.length > 0
  );
  let snow = false;
  let rank: number | null = null;
  for (const candidate of candidates) {
    let name = candidate;
    for (const prefix of SNOW_PREFIXES) {
      if (name.startsWith(prefix)) {
        snow = true;
        name = name.slice(prefix.length).trim();
        break;
      }
    }
    if (name in BASIC_LAND_ORDER) {
      rank = BASIC_LAND_ORDER[name];
      break;
    }
  }
  if (rank !== null) {
    return { isBasic: true, rank, snow };
  }
  // 中文类型行兜底（「基本地 — 平原」），离线/其它语言源也能识别基本地。
  if ((card.typeLineZh ?? "").includes("基本地")) {
    return { isBasic: true, rank: 99, snow };
  }
  return { isBasic: false, rank: -1, snow: false };
}

/** 排序分组：非地(0) → 地(1, `landsLast`) → 未水合占位卡(2)。 */
function cardGroup(card: CardMeta, landsLast: boolean): number {
  if (isPlaceholderCard(card)) {
    return 2;
  }
  if (landsLast && isLandCard(card)) {
    return 1;
  }
  return 0;
}

/** 地牌组内：非基本地在前 → 基本地按 平原/海岛/沼泽/山脉/树林/荒野 → 雪境殿后 → 名称。 */
function compareLands(left: CardMeta, right: CardMeta): number {
  const leftInfo = basicLandInfo(left);
  const rightInfo = basicLandInfo(right);
  const basicDelta = Number(leftInfo.isBasic) - Number(rightInfo.isBasic);
  if (basicDelta !== 0) {
    return basicDelta;
  }
  if (leftInfo.isBasic) {
    if (leftInfo.rank !== rightInfo.rank) {
      return leftInfo.rank - rightInfo.rank;
    }
    const snowDelta = Number(leftInfo.snow) - Number(rightInfo.snow);
    if (snowDelta !== 0) {
      return snowDelta;
    }
  }
  return displayName(left).localeCompare(displayName(right));
}

/**
 * UX-1 统一排序（双方牌库 100% 共用）：
 * 非地组 CMC 升序 → 颜色序（W/U/B/R/G → 多色按色组 → 无色）→ 名称；
 * 地牌置底（`landsLast`），地组内非基本地在前、基本地按 平原→海岛→沼泽→山脉→树林→荒野、雪境殿后。
 */
export function compareDeckCards(
  left: CardMeta,
  right: CardMeta,
  landsLast: boolean
): number {
  const groupDelta = cardGroup(left, landsLast) - cardGroup(right, landsLast);
  if (groupDelta !== 0) {
    return groupDelta;
  }
  const group = cardGroup(left, landsLast);
  if (group === 2) {
    return displayName(left).localeCompare(displayName(right));
  }
  if (group === 1) {
    return compareLands(left, right);
  }
  const cmcDelta = left.cmc - right.cmc;
  if (cmcDelta !== 0) {
    return cmcDelta;
  }
  const colorDelta = colorRank(left) - colorRank(right);
  if (colorDelta !== 0) {
    return colorDelta;
  }
  if (colorRank(left) === 5) {
    const signatureDelta = compareColorSignature(
      colorSignature(left),
      colorSignature(right)
    );
    if (signatureDelta !== 0) {
      return signatureDelta;
    }
  }
  return displayName(left).localeCompare(displayName(right));
}

/** 对任意带 `card` 的牌库条目做稳定排序（己方牌库与对方牌库共用）。 */
export function sortDeckEntries<T extends { card: CardMeta }>(
  entries: T[],
  landsLast = true
): T[] {
  return [...entries].sort((left, right) =>
    compareDeckCards(left.card, right.card, landsLast)
  );
}

/** 按记牌器规则对 `{ arenaId }` 条目与本地卡表排序；未水合条目保持原相对顺序置底。 */
export function sortEntriesWithCards<T extends { arenaId: number }>(
  entries: T[],
  cards: Record<number, CardMeta>,
  landsLast = true
): Array<T & { card?: CardMeta }> {
  const hydrated: Array<T & { card: CardMeta }> = [];
  const missing: Array<T & { card?: CardMeta }> = [];
  for (const entry of entries) {
    const card = cards[entry.arenaId];
    if (card) {
      hydrated.push({ ...entry, card });
    } else {
      missing.push(entry);
    }
  }
  return [...sortDeckEntries(hydrated, landsLast), ...missing];
}
