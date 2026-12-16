import { describe, expect, it } from "vitest";
import { moveDeckEntry } from "./limitedDeck";
import type { LimitedDeckEntry } from "@/types/tracker";

const main: LimitedDeckEntry[] = [{ arenaId: 1, nameEn: "A", count: 2 }];
const side: LimitedDeckEntry[] = [{ arenaId: 2, nameEn: "B", count: 1 }];

describe("limited deck main/sideboard moves (#107 5A-3b)", () => {
  it("moves exactly one copy to sideboard", () => {
    const result = moveDeckEntry(main, side, 1, true);
    expect(result.main).toEqual([{ arenaId: 1, nameEn: "A", count: 1 }]);
    expect(result.sideboard).toContainEqual({ arenaId: 1, nameEn: "A", count: 1 });
  });

  it("moves the last copy and removes the empty row", () => {
    const result = moveDeckEntry([{ arenaId: 1, nameEn: "A", count: 1 }], [], 1, true);
    expect(result.main).toEqual([]);
    expect(result.sideboard).toEqual([{ arenaId: 1, nameEn: "A", count: 1 }]);
  });

  it("moves one copy back and aggregates duplicates", () => {
    const result = moveDeckEntry(
      [{ arenaId: 1, nameEn: "A", count: 2 }],
      [{ arenaId: 1, nameEn: "A", count: 1 }],
      1,
      false
    );
    expect(result.main).toEqual([{ arenaId: 1, nameEn: "A", count: 3 }]);
    expect(result.sideboard).toEqual([]);
  });
});
