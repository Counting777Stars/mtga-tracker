import { describe, expect, it } from "vitest";
import {
  formatLifeDelta,
  formatTurnLifeRange,
  summarizeTurnLife,
  type Play,
} from "./matchTimeline";

function play(overrides: Partial<Play>): Play {
  return {
    turn: 1,
    mine: true,
    activeMine: true,
    arenaId: 123,
    kind: "cast",
    token: false,
    destination: null,
    ...overrides,
  };
}

describe("matchTimeline life summary (#243)", () => {
  it("computes start and end life totals across multiple life changes in one turn", () => {
    const plays: Play[] = [
      play({ turn: 4, kind: "cast", myLife: 20, oppLife: 18 }),
      play({
        turn: 4,
        mine: false,
        arenaId: 0,
        kind: "life",
        lifeDelta: -4,
        lifeTotal: 14,
        myLife: 20,
        oppLife: 14,
      }),
      play({
        turn: 4,
        mine: true,
        arenaId: 0,
        kind: "life",
        lifeDelta: 2,
        lifeTotal: 22,
        myLife: 22,
        oppLife: 14,
      }),
    ];

    const summary = summarizeTurnLife(plays);
    expect(summary).toEqual({
      myStart: 20,
      myEnd: 22,
      oppStart: 18,
      oppEnd: 14,
    });
    expect(formatTurnLifeRange(summary.myStart, summary.myEnd)).toBe("20 → 22");
    expect(formatTurnLifeRange(summary.oppStart, summary.oppEnd)).toBe("18 → 14");
  });

  it("handles negative lethal life totals and unchanged turns", () => {
    const unchanged = summarizeTurnLife([
      play({ turn: 1, kind: "land", myLife: 20, oppLife: 20 }),
    ]);
    expect(unchanged).toEqual({
      myStart: 20,
      myEnd: 20,
      oppStart: 20,
      oppEnd: 20,
    });
    expect(formatTurnLifeRange(unchanged.myStart, unchanged.myEnd)).toBe("20");

    const lethal = summarizeTurnLife([
      play({
        turn: 8,
        mine: false,
        arenaId: 0,
        kind: "life",
        lifeDelta: -22,
        lifeTotal: -2,
        myLife: 15,
        oppLife: -2,
      }),
    ]);
    expect(lethal).toEqual({
      myStart: 15,
      myEnd: 15,
      oppStart: 20,
      oppEnd: -2,
    });
    expect(formatLifeDelta(-22)).toBe("-22");
    expect(formatLifeDelta(7)).toBe("+7");
  });

  it("returns nulls cleanly when legacy plays lack life fields", () => {
    const legacy = summarizeTurnLife([play({ turn: 1, kind: "land" })]);
    expect(legacy).toEqual({
      myStart: null,
      myEnd: null,
      oppStart: null,
      oppEnd: null,
    });
    expect(formatTurnLifeRange(legacy.myStart, legacy.myEnd)).toBeNull();
  });
});
