import { describe, expect, it } from "vitest";
import { MOCK_CARDS } from "../mock/mockData";
import { draftGridSlots, draftTieGroups, sortPackCardsMtgaOrder } from "./draftPackOrder";
import type { DraftPickCandidate } from "../types/tracker";

function candidate(
  arenaId: number,
  score: number,
  gridIndex: number
): DraftPickCandidate {
  const card = {
    ...MOCK_CARDS.brigid,
    arenaId,
    orderMythic: 1,
    orderColor: gridIndex,
  };
  return {
    card,
    gridIndex,
    rank: 0,
    score,
    synergyDelta: 0,
    source: "local",
    reasons: [],
  };
}

describe("sortPackCardsMtgaOrder ranks (#10)", () => {
  it("assigns unique ranks when the same arenaId appears twice", () => {
    const pack = [candidate(98322, 0.9, 0), candidate(98322, 0.8, 1)];
    const sorted = sortPackCardsMtgaOrder(pack);
    expect(sorted).toHaveLength(2);
    expect(sorted[0].gridIndex).not.toBe(sorted[1].gridIndex);
    expect(sorted[0].rank).not.toBe(sorted[1].rank);
    expect(sorted.map((item) => item.rank).sort()).toEqual([1, 2]);
  });

  it("keeps ranks stable and unique for distinct cards", () => {
    const sorted = sortPackCardsMtgaOrder([
      candidate(98322, 0.4, 0),
      candidate(98329, 0.6, 1),
      candidate(98378, 0.5, 2),
    ]);
    expect(sorted.map((item) => item.rank).sort()).toEqual([1, 2, 3]);
    expect(sorted.map((item) => item.gridIndex).sort()).toEqual([0, 1, 2]);
  });

  it("keeps exactly 14 Play Booster slots (8 + 6, no ghost 15th)", () => {
    const pack = Array.from({ length: 14 }, (_, index) =>
      candidate(10000 + index, 0.9 - index * 0.01, index)
    );
    const sorted = sortPackCardsMtgaOrder(pack);
    expect(sorted).toHaveLength(14);
    expect(sorted.map((item) => item.gridIndex)).toEqual(
      Array.from({ length: 14 }, (_, index) => index)
    );
    expect(sorted.some((item) => item.gridIndex === 14)).toBe(false);
  });
});

describe("live pack placement", () => {
  function common(id: number, color: number, type: string) {
    const item = candidate(id, id / 100, color);
    Object.assign(item.card, {
      rarity: "common", orderMythic: type === "land" ? 4 : 3,
      colors: color === 0 ? ["W"] : [], types: [type],
    });
    return item;
  }

  it("places a synthetic TRK P2P3 equivalent independently of score and ID", () => {
    const pack = [
      common(11, 31, "artifact"), common(7, 2, "creature"), common(5, 0, "creature"),
      common(9, 3, "creature"), common(6, 1, "creature"), common(4, 0, "sorcery"),
      common(8, 2, "sorcery"), common(10, 4, "creature"), common(1, 1, "creature"),
      common(3, 12, "creature"), common(2, 4, "enchantment"), common(12, 13, "land"),
    ];
    for (const item of pack.slice(8, 11)) {
      Object.assign(item.card, { rarity: "uncommon", orderMythic: 2 });
    }
    const { slots, warning } = draftGridSlots(pack.reverse(), true);
    expect(warning).toBeNull();
    expect(slots.map(c => c.card.arenaId)).toEqual([1, 2, 3, 5, 4, 6, 7, 8, 9, 10, 11, 12]);
    expect(slots[11]).toMatchObject({ rank: 1, gridIndex: 11 });
  });

  it("places same-rarity non-basic lands after colored non-land spells (#232)", () => {
    const blackUnc = common(106713, 2, "enchantment");
    Object.assign(blackUnc.card, { rarity: "uncommon", orderMythic: 2, colors: ["B"] });
    const redUnc = common(106727, 3, "enchantment");
    Object.assign(redUnc.card, { rarity: "uncommon", orderMythic: 2, colors: ["R"] });
    const greenUnc = common(106800, 4, "enchantment");
    Object.assign(greenUnc.card, { rarity: "uncommon", orderMythic: 2, colors: ["G"] });
    const blueLandUnc = common(106861, 1, "land");
    Object.assign(blueLandUnc.card, { rarity: "uncommon", orderMythic: 2, colors: [] });

    const { slots, warning } = draftGridSlots([blueLandUnc, greenUnc, redUnc, blackUnc], true);
    expect(warning).toBeNull();
    expect(slots.map((c) => c.card.arenaId)).toEqual([106713, 106727, 106800, 106861]);
    expect(slots.find((c) => c.card.arenaId === 106861)?.gridIndex).toBe(3);
  });

  it("leaves holes for ties without shifting later frames or changing ranks", () => {
    const pack = [common(3, 1, "creature"), common(2, 1, "creature"), common(1, 2, "creature")];
    const { slots, warning } = draftGridSlots(pack, true);
    expect(warning).toBe("overlay.draftOrderAmbiguous");
    expect(slots).toMatchObject([{ gridIndex: 2, rank: 3 }]);
    expect(draftGridSlots(pack, false).slots).toHaveLength(3);
  });

  it("distinguishes white mythics from placeholders, absent keys and default zeroes", () => {
    const item = common(1, 0, "creature");
    item.card.orderMythic = 0;
    const check = () => draftGridSlots([item, common(2, 3, "creature")], true);
    expect(check().slots).toHaveLength(0);
    item.card.rarity = "mythic";
    expect(check().slots).toHaveLength(2);
    item.card.colors = ["B"];
    expect(check().slots).toHaveLength(0);
    item.card.orderColor = 99;
    expect(check().slots).toHaveLength(0);
    item.card.orderColor = 2;
    item.card.types = [];
    expect(check()).toEqual({ slots: [], warning: "overlay.draftOrderMissing" });
  });

  it("merges verified visual slot matches only within tie groups and ignores invalid ones", () => {
    const pack = [
      common(30, 1, "creature"), // index 0, rank 1
      common(20, 1, "creature"), // index 1, rank 2
      common(10, 2, "creature"), // index 2, rank 3 (non-tied)
    ];
    expect(draftTieGroups(pack)).toEqual([[0, 1]]);

    // Visually resolved swapped order inside tie group clears warning cleanly.
    const full = draftGridSlots(pack, true, [
      { packIndex: 0, gridIndex: 1, arenaId: 30, confidence: 0.88 },
      { packIndex: 1, gridIndex: 0, arenaId: 20, confidence: 0.84 },
    ]);
    expect(full.warning).toBeNull();
    expect(full.slots.map((s) => [s.card.arenaId, s.gridIndex, s.rank])).toEqual([
      [30, 1, 1],
      [20, 0, 2],
      [10, 2, 3],
    ]);

    // Partial match keeps warning; out-of-group gridIndex / arenaId mismatch / duplicate gridIndex are ignored.
    const partial = draftGridSlots(pack, true, [
      { packIndex: 0, gridIndex: 1, arenaId: 30, confidence: 0.88 },
      { packIndex: 1, gridIndex: 2, arenaId: 20, confidence: 0.90 }, // gridIndex 2 not in [0,1]!
    ]);
    expect(partial.warning).toBe("overlay.draftOrderAmbiguous");
    expect(partial.slots.map((s) => [s.card.arenaId, s.gridIndex])).toEqual([
      [30, 1],
      [10, 2],
    ]);
  });
});
