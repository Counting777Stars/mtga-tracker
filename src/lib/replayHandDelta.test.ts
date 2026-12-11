import { describe, expect, it } from "vitest";

import { computeHandDelta } from "./replayHandDelta";
import type { MatchLiveSnapshot } from "../types/tracker";

function snapshot(playerHand: number[], opponentHandCount = 0): MatchLiveSnapshot {
  return {
    playerHand: playerHand.map((arenaId) => ({
      arenaId,
      initialCount: 1,
      remainingCount: 1,
      drawProbability: 0,
    })),
    opponentHandCount,
  } as MatchLiveSnapshot;
}

describe("computeHandDelta", () => {
  it("marks newly drawn cards and removed cards per frame", () => {
    const delta = computeHandDelta(snapshot([1, 2], 3), snapshot([2, 3], 4));
    expect(delta.addedPlayer).toEqual([3]);
    expect(delta.removedPlayer).toEqual([1]);
    expect(delta.opponentDelta).toBe(1);
  });

  it("handles duplicate copies of the same arena id", () => {
    const delta = computeHandDelta(snapshot([1, 1], 0), snapshot([1, 1, 1], 0));
    expect(delta.addedPlayer).toEqual([1]);
    expect(delta.removedPlayer).toEqual([]);
  });

  it("is empty when the hand did not change", () => {
    const delta = computeHandDelta(snapshot([7], 5), snapshot([7], 5));
    expect(delta.addedPlayer).toEqual([]);
    expect(delta.removedPlayer).toEqual([]);
    expect(delta.opponentDelta).toBe(0);
  });

  it("treats missing previous frame as empty hand", () => {
    const delta = computeHandDelta(null, snapshot([1, 2], 2));
    expect(delta.addedPlayer).toEqual([1, 2]);
    expect(delta.removedPlayer).toEqual([]);
  });
});
