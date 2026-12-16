import type { BuiltLimitedDeck, CardMeta, ManaColor } from "@/types/tracker";
import { sortDeckEntries } from "./deckSort";

const BASICS: { name: string; zh: string; color: ManaColor }[] = [
  { name: "Plains", zh: "平原", color: "W" },
  { name: "Island", zh: "海岛", color: "U" },
  { name: "Swamp", zh: "沼泽", color: "B" },
  { name: "Mountain", zh: "山脉", color: "R" },
  { name: "Forest", zh: "树林", color: "G" },
];

export interface LimitedDeckRow {
  key: string;
  count: number;
  card?: CardMeta;
  name: string;
  colors: ManaColor[];
}

export function limitedDeckRows(
  deck: Pick<BuiltLimitedDeck, "main" | "basics">,
  cache: Record<number, CardMeta>,
  lang: "zh" | "en"
): LimitedDeckRow[] {
  const ready: (LimitedDeckRow & { card: CardMeta })[] = [];
  const missing: LimitedDeckRow[] = [];
  for (const entry of deck.main) {
    const card = cache[entry.arenaId];
    const row = { key: `main-${entry.arenaId}`, count: entry.count, name: entry.nameEn, colors: [] };
    if (card) ready.push({ ...row, card });
    else missing.push(row);
  }

  // 基本地快照没有 ID。只复用缓存中的真实印次，优先已有卡图者。
  const cached = Object.values(cache);
  const basics = deck.basics.map((land): LimitedDeckRow => {
    const info = BASICS.find((b) => b.name === land.nameEn);
    const hits = cached.filter((c) => c.nameEn === land.nameEn && c.arenaId > 0);
    const card = hits.find((c) => c.localArtCropPath) ?? hits[0];
    const name = lang === "zh" && info ? info.zh : land.nameEn;
    const colors = info ? [info.color] : [];
    return {
      key: `basic-${land.color}`, count: land.count, colors, name,
      card: card && {
        ...card,
        nameZh: card.nameZh || info?.zh || null,
        colors: card.colors.length ? card.colors : colors,
      },
    };
  });
  const rank = (row: LimitedDeckRow) => BASICS.findIndex((b) => b.color === row.colors[0]);
  return [...sortDeckEntries(ready), ...missing, ...basics.sort((a, b) => rank(a) - rank(b))];
}
