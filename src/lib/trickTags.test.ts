import { describe, expect, it } from "vitest";
import {
  TRICK_FUNCTIONAL_TAG_ORDER,
  primaryTrickTag,
} from "./trickTags";

describe("trick functional tags (Issue #72)", () => {
  it("picks the first functional key by tactical priority", () => {
    expect(
      primaryTrickTag([
        "overlay.threatReasons.removal",
        "overlay.threatReasons.cardDraw",
      ])
    ).toEqual({
      key: "removal",
      className: expect.stringContaining("rose"),
    });
    expect(
      primaryTrickTag([
        "overlay.threatReasons.rating",
        "overlay.threatReasons.protection",
        "overlay.threatReasons.combatTrick",
      ])
    ).toEqual({
      key: "protection",
      className: expect.stringContaining("amber"),
    });
  });

  it("ignores rating-only reasons and empty input", () => {
    expect(primaryTrickTag(["overlay.threatReasons.rating"])).toBeNull();
    expect(primaryTrickTag([])).toBeNull();
    expect(primaryTrickTag(undefined)).toBeNull();
  });

  it("covers all eight taxonomy keys", () => {
    expect(TRICK_FUNCTIONAL_TAG_ORDER).toHaveLength(8);
    for (const key of TRICK_FUNCTIONAL_TAG_ORDER) {
      expect(primaryTrickTag([`overlay.threatReasons.${key}`])?.key).toBe(key);
    }
  });
});
