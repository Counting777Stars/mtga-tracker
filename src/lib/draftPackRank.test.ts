import { describe, expect, it } from "vitest";
import { MOCK_CARDS, sortPackCardsMtgaOrder } from "../mock/mockData";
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
});
