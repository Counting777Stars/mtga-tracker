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
  it("defaults all sections to expanded", () => {
    expect(loadPanelCollapseState(memoryStorage())).toEqual({
      playerDeck: false,
      opponentThreat: false,
      opponentDeck: false,
    });
  });

  it("persists the three sections independently", () => {
    const storage = memoryStorage();
    expect(savePanelCollapseState("opponentThreat", true, storage)).toEqual({
      playerDeck: false,
      opponentThreat: true,
      opponentDeck: false,
    });
    expect(savePanelCollapseState("opponentDeck", true, storage)).toEqual({
      playerDeck: false,
      opponentThreat: true,
      opponentDeck: true,
    });
    expect(loadPanelCollapseState(storage)).toEqual({
      playerDeck: false,
      opponentThreat: true,
      opponentDeck: true,
    });
  });

  it("ignores the legacy opponent key and malformed storage", () => {
    const legacy = memoryStorage(JSON.stringify({ playerDeck: true, opponent: true }));
    expect(loadPanelCollapseState(legacy)).toEqual({
      playerDeck: true,
      opponentThreat: false,
      opponentDeck: false,
    });
    expect(loadPanelCollapseState(memoryStorage("not-json"))).toEqual({
      playerDeck: false,
      opponentThreat: false,
      opponentDeck: false,
    });
  });

  it("only the three known section keys are collapsible", () => {
    expect(isCollapsiblePanel("playerDeck")).toBe(true);
    expect(isCollapsiblePanel("opponentThreat")).toBe(true);
    expect(isCollapsiblePanel("opponentDeck")).toBe(true);
    expect(isCollapsiblePanel("opponent")).toBe(false);
    expect(isCollapsiblePanel("draftBrief")).toBe(false);
  });
});
