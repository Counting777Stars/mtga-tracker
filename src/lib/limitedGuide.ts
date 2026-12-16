import { isLandCard } from "./deckSort";
import type { BuiltLimitedDeck, CardMeta, LimitedDeckEntry } from "@/types/tracker";

export type GuideCard = { card: CardMeta; count: number };

// Rebuild from the displayed list. Generated colors, pips and spell/land totals
// can all be stale after an edit. No inference, network or delayed state.
export function limitedGuide(
  deck: Pick<BuiltLimitedDeck, "main" | "sideboard" | "basics">,
  cache: Record<number, CardMeta>
) {
  const count = (rows: { count: number }[]) => rows.reduce((n, row) => n + row.count, 0);
  const total = count(deck.main) + count(deck.basics);
  if (total !== 40) return { state: "adjust" as const, total };
  const read = (entry: LimitedDeckEntry): GuideCard[] => {
    const card = cache[entry.arenaId];
    if (!card?.types.length || !Number.isFinite(card.cmc) || card.cmc < 0) return [];
    return [{ card, count: entry.count }];
  };
  const main = deck.main.flatMap(read);
  if (main.length !== deck.main.length) return { state: "missing" as const };
  const spells = main.filter(({ card }) => !isLandCard(card));
  const creature = ({ card }: GuideCard) => card.types.some(t => t.toLowerCase() === "creature");
  const creatures = spells.filter(creature);
  const early = ({ card }: GuideCard) => card.cmc <= 3;
  const late = ({ card }: GuideCard) => card.cmc >= 5;
  const cheap = creatures.filter(early).sort((a,b) => a.card.cmc - b.card.cmc || b.count - a.count);
  const top = creatures.filter(late).sort((a,b) => b.card.cmc - a.card.cmc || b.count - a.count);
  const curve = [0,0,0,0,0,0];
  for (const { card, count: copies } of spells) {
    curve[Math.min(5, Math.max(0, Math.ceil(card.cmc) - 1))] += copies;
  }
  const colors = (["W","U","B","R","G"] as const)
    .filter(color => spells.some(({ card }) => card.colors.includes(color)));
  // Only suggest on-color creatures with known, simple printed costs.
  // Matching colors is not proof that a particular hand can cast them.
  const options = deck.sideboard.flatMap(read).filter(row => {
    const { card } = row;
    return creature(row) && !isLandCard(card) && !card.isDfc &&
      /^(?:\{(?:\d+|[WUBRG])\})+$/.test(card.manaCost) &&
      card.colors.every(c => c !== "C" && colors.includes(c)) &&
      [...card.manaCost.matchAll(/[WUBRG]/g)].every(([c]) => colors.some(color => color === c));
  }).sort((a,b) => a.card.cmc - b.card.cmc);
  return {
    state: "ready" as const, colors, curve, lands: total - count(spells),
    spells: count(spells), creatures: count(creatures), earlyCount: count(cheap),
    lateCount: count(top), earlyCard: cheap[0], lateCard: top[0],
    faster: top.length ? options.find(early) : undefined,
    slower: cheap.length ? options.filter(late).pop() : undefined,
  };
}
