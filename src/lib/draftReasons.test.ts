import { describe, expect, it } from "vitest";
import { formatDraftReason } from "./draftReasons";

describe("formatDraftReason (#107 5A-2a)", () => {
  it("passes the rating value into the i18n placeholder", () => {
    const t = (key: string, options?: Record<string, unknown>) =>
      `${key}:${String(options?.value ?? "")}`;
    expect(
      formatDraftReason(
        { key: "overlay.draftReasons.rating", value: 62.4 },
        t
      )
    ).toBe("overlay.draftReasons.rating:62.4");
  });

  it("falls back to an empty value for non-numeric reasons", () => {
    const t = (key: string, options?: Record<string, unknown>) =>
      `${key}:${String(options?.value ?? "")}`;
    expect(formatDraftReason({ key: "overlay.draftReasons.removal" }, t)).toBe(
      "overlay.draftReasons.removal:"
    );
  });
});
