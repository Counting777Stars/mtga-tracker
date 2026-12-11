import { describe, expect, it } from "vitest";
import {
  loadPanelCollapseState,
  savePanelCollapseState,
  isCollapsiblePanel,
} from "./panelCollapse";

function memoryStorage(initial?: string) {
  let value = initial ?? null;
  return {
    getItem: () => value,
    setItem: (_key: string, next: string) => {
      value = next;
    },
    current: () => value,
  };
}

describe("panel collapse persistence", () => {
  it("defaults both panels to expanded", () => {
    expect(loadPanelCollapseState(memoryStorage())).toEqual({
      playerDeck: false,
      opponent: false,
    });
  });

  it("persists independent panel states under the versioned key", () => {
    const storage = memoryStorage();
    const next = savePanelCollapseState("opponent", true, storage);
    expect(next).toEqual({ playerDeck: false, opponent: true });
    expect(storage.current()).toContain('"opponent":true');
    expect(loadPanelCollapseState(storage)).toEqual({
      playerDeck: false,
      opponent: true,
    });
    expect(savePanelCollapseState("playerDeck", true, storage)).toEqual({
      playerDeck: true,
      opponent: true,
    });
  });

  it("falls back to expanded on malformed storage", () => {
    expect(loadPanelCollapseState(memoryStorage("not-json"))).toEqual({
      playerDeck: false,
      opponent: false,
    });
    expect(
      loadPanelCollapseState(memoryStorage(JSON.stringify({ opponent: 1 })))
    ).toEqual({ playerDeck: false, opponent: false });
  });

  it("only the two main panels are collapsible", () => {
    expect(isCollapsiblePanel("playerDeck")).toBe(true);
    expect(isCollapsiblePanel("opponent")).toBe(true);
    expect(isCollapsiblePanel("draftBrief")).toBe(false);
    expect(isCollapsiblePanel("waitingStatus")).toBe(false);
  });
});
