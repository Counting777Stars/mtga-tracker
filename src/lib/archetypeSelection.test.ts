import { describe, expect, it } from "vitest";
import {
  nextArchetypeSelection,
  resolveArchetypeSelection,
} from "./archetypeSelection";

describe("4B-3 archetype selection state", () => {
  it("locks the auto top-1 candidate on first click", () => {
    expect(nextArchetypeSelection("azorius", "azorius", false)).toBe("azorius");
  });

  it("unlocks only when the locked candidate is clicked again", () => {
    expect(nextArchetypeSelection("azorius", "azorius", true)).toBeNull();
    expect(nextArchetypeSelection("dimir", "azorius", true)).toBe("dimir");
  });

  it("keeps the backend top-1 highlighted while unlock is optimistic", () => {
    expect(resolveArchetypeSelection(null, "azorius", true)).toEqual({
      id: "azorius",
      locked: false,
    });
  });

  it("uses the backend state when no optimistic override exists", () => {
    expect(resolveArchetypeSelection(undefined, "dimir", true)).toEqual({
      id: "dimir",
      locked: true,
    });
    expect(resolveArchetypeSelection(undefined, "azorius", false)).toEqual({
      id: "azorius",
      locked: false,
    });
  });

  it("shows an optimistic locked candidate immediately", () => {
    expect(resolveArchetypeSelection("dimir", "azorius", true)).toEqual({
      id: "dimir",
      locked: true,
    });
  });
});
