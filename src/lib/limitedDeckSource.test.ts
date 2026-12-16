import { describe, expect, it } from "vitest";
import {
  limitedDeckOverlaySourceKey,
  limitedDeckWorkbenchSourceKey,
} from "./limitedDeckSource";

describe("limitedDeckSource", () => {
  it("maps workbench engineSource values accurately", () => {
    expect(limitedDeckWorkbenchSourceKey(null)).toBe("work.waiting");
    expect(limitedDeckWorkbenchSourceKey("ai_deckbuilder")).toBe("work.model");
    expect(limitedDeckWorkbenchSourceKey("cloud_synergy_deck")).toBe("work.synergy");
    expect(limitedDeckWorkbenchSourceKey("local")).toBe("work.local");
    expect(limitedDeckWorkbenchSourceKey("other")).toBe("playerHub.unknown");
  });

  it("maps overlay badge engineSource values accurately", () => {
    expect(limitedDeckOverlaySourceKey("ai_deckbuilder")).toBe("overlay.limitedDeckSourceAi");
    expect(limitedDeckOverlaySourceKey("cloud_synergy_deck")).toBe("overlay.limitedDeckSourceSynergy");
    expect(limitedDeckOverlaySourceKey("local")).toBe("overlay.limitedDeckSourceLocal");
  });
});
