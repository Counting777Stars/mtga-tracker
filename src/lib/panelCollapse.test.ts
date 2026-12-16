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

const ALL_EXPANDED = {
  playerDeck: false,
  playerHand: false,
  playerBattlefield: false,
  playerGraveyard: false,
  playerExile: false,
  opponentThreat: false,
  opponentDeck: false,
  opponentHand: false,
  opponentBattlefield: false,
  opponentGraveyard: false,
  opponentExile: false,
};

describe("panel collapse persistence", () => {
  it("defaults hand/deck/battlefield expanded and graveyard/exile collapsed", () => {
    expect(loadPanelCollapseState(memoryStorage())).toEqual({
      ...ALL_EXPANDED,
      playerGraveyard: true,
      playerExile: true,
      opponentGraveyard: true,
      opponentExile: true,
    });
  });

  it("persists sections independently", () => {
    const storage = memoryStorage();
    savePanelCollapseState("opponentThreat", true, storage);
    savePanelCollapseState("opponentDeck", true, storage);
    savePanelCollapseState("playerHand", true, storage);
    expect(loadPanelCollapseState(storage)).toEqual({
      ...ALL_EXPANDED,
      playerHand: true,
      playerGraveyard: true,
      playerExile: true,
      opponentThreat: true,
      opponentDeck: true,
      opponentGraveyard: true,
      opponentExile: true,
    });
  });

  it("keeps default collapse for never-persisted graveyard keys", () => {
    const storage = memoryStorage(JSON.stringify({ playerDeck: true }));
    const state = loadPanelCollapseState(storage);
    expect(state.playerDeck).toBe(true);
    expect(state.playerGraveyard).toBe(true);
    expect(state.playerHand).toBe(false);
  });

  it("ignores the legacy opponent key and malformed storage", () => {
    const legacy = memoryStorage(JSON.stringify({ playerDeck: true, opponent: true }));
    expect(loadPanelCollapseState(legacy)).toEqual({
      ...ALL_EXPANDED,
      playerDeck: true,
      playerGraveyard: true,
      playerExile: true,
      opponentGraveyard: true,
      opponentExile: true,
    });
    expect(loadPanelCollapseState(memoryStorage("not-json"))).toEqual({
      ...ALL_EXPANDED,
      playerGraveyard: true,
      playerExile: true,
      opponentGraveyard: true,
      opponentExile: true,
    });
  });

  it("only the known section keys are collapsible", () => {
    expect(isCollapsiblePanel("playerDeck")).toBe(true);
    expect(isCollapsiblePanel("playerHand")).toBe(true);
    expect(isCollapsiblePanel("opponentExile")).toBe(true);
    expect(isCollapsiblePanel("opponent")).toBe(false);
    expect(isCollapsiblePanel("draftBrief")).toBe(false);
  });
});
