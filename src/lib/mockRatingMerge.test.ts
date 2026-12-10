import { describe, expect, it } from "vitest";
import { mergeHydratedCard, MOCK_CARDS } from "../mock/mockData";

describe("mergeHydratedCard limitedRating (#9)", () => {
  it("prefers fetched real rating over mock placeholder", () => {
    const base = MOCK_CARDS.brigid;
    expect(base.limitedRating?.grade).toBeTruthy();
    const fetched = {
      ...base,
      limitedRating: { gihWr: 0.55, iwd: 0.02, alsa: 3.2, grade: "B" },
    };
    const merged = mergeHydratedCard(base, fetched);
    expect(merged.limitedRating?.grade).toBe("B");
    expect(merged.limitedRating?.alsa).toBe(3.2);
  });

  it("falls back to base rating only when fetched has none", () => {
    const base = MOCK_CARDS.brigid;
    const fetched = { ...base, limitedRating: undefined };
    const merged = mergeHydratedCard(base, fetched);
    expect(merged.limitedRating).toEqual(base.limitedRating);
  });
});
