import { describe, expect, it } from "vitest";
import type { CardMeta, LimitedDeckEntry } from "@/types/tracker";
import { limitedGuide } from "./limitedGuide";
import { moveDeckEntry } from "./limitedDeck";

function entry(arenaId: number, count = 1): LimitedDeckEntry {
  return { arenaId, count, nameEn: "Example" };
}

function card(arenaId: number, cmc: number, fields: Partial<CardMeta> = {}): CardMeta {
  return {
    arenaId, cmc, types: ["Creature"], colors: ["G"], manaCost: `{${cmc - 1}}{G}`,
    ...fields,
  } as CardMeta;
}

const deck = {
  main: [entry(1, 10), entry(2, 3), entry(3, 9), entry(4, 2)],
  basics: [{ color: "G", count: 16, nameEn: "Forest" }],
  sideboard: [entry(5), entry(6), entry(7)],
};
const cache = {
  1: card(1, 3), 2: card(2, 5), 3: card(3, 1, { types: ["Instant"] }),
  4: card(4, 0, { types: ["Land"] }), 5: card(5, 2), 6: card(6, 7),
  7: card(7, 1, { manaCost: "{B}", colors: ["B"] }),
};

describe("current limited deck guide", () => {
  it("counts all copies including nonbasic lands but omits lands from the curve", () => {
    expect(limitedGuide(deck, cache)).toMatchObject({
      state: "ready", lands: 18, creatures: 13, earlyCount: 10, lateCount: 3,
      spells: 22, curve: [9, 0, 10, 0, 3, 0], colors: ["G"],
      faster: { card: { arenaId: 5 } }, slower: { card: { arenaId: 6 } },
    });
  });

  it("withdraws advice between edits and recalculates from changed quantities", () => {
    const removed = moveDeckEntry(deck.main, deck.sideboard, 2, true);
    expect(limitedGuide({ ...deck, ...removed }, cache)).toEqual({ state: "adjust", total: 39 });
    const added = moveDeckEntry(removed.main, removed.sideboard, 5, false);
    expect(limitedGuide({ ...deck, ...added }, cache)).toMatchObject({
      state: "ready", earlyCount: 11, lateCount: 2, faster: undefined,
    });
    const extra = moveDeckEntry(deck.main, deck.sideboard, 6, false);
    expect(limitedGuide({ ...deck, ...extra }, cache)).toEqual({ state: "adjust", total: 41 });
  });

  it("withholds incomplete main deck analysis until metadata arrives", () => {
    expect(limitedGuide(deck, {})).toEqual({ state: "missing" });
    for (const invalid of [card(1, NaN), card(1, 3, { types: [] })]) {
      expect(limitedGuide(deck, { ...cache, 1: invalid })).toEqual({ state: "missing" });
    }
    expect(limitedGuide(deck, cache).state).toBe("ready");
  });

  it("does not guess sideboard options from missing, complex or off-color cards", () => {
    const sideboard = [entry(7), entry(8), entry(9), entry(10)];
    expect(limitedGuide({ ...deck, sideboard }, {
      ...cache, 8: card(8, 1, { manaCost: "{G/B}" }), 9: card(9, 5, { isDfc: true }),
    })).toMatchObject({ state: "ready", faster: undefined, slower: undefined });
  });
});
