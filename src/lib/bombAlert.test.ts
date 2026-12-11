import { describe, expect, it } from "vitest";
import { applyBombDismissal, liveBombKey } from "./bombAlert";
import type { MatchLiveSnapshot, MatchOverlayState } from "../types/tracker";

function snapshotWithBomb(untilMs: number): MatchLiveSnapshot {
  return {
    inMatch: true,
    matchId: "m",
    formatCategory: "limited",
    formatKey: "limited.premier_draft",
    setCode: "ECL",
    gameNumber: 1,
    turnNumber: 3,
    onPlay: true,
    opponentName: "Opp",
    playerLibraryCount: 30,
    playerLandsRemaining: 10,
    playerDeck: [],
    opponentPlayed: [],
    playerGraveyard: [],
    playerExile: [],
    opponentGraveyard: [],
    opponentExile: [],
    opponentHandCount: 3,
    opponentRevealedHandGrpIds: [],
    opponentOpenManaTotal: 0,
    opponentOpenManaLandGrpIds: [],
    opponentOpenManaColors: {},
    manualOpenMana: { enabled: false, total: 0, colors: {} },
    lastResult: "",
    threatPrediction: {
      schemaVersion: 1,
      generatedAtMs: 1,
      ratingsSource: "local_heuristic",
      items: [],
      archetypeCandidates: [],
      bombAlert: {
        kind: "threat",
        arenaId: 701,
        score: 90,
        tier: "S",
        timing: "now",
        sourceKind: "limited_set",
        reasons: [],
      },
      bombAlertUntilMs: untilMs,
    },
  };
}

function overlayStateWithBomb(): MatchOverlayState {
  return {
    inMatch: true,
    matchId: "m",
    formatCategory: "limited",
    formatLabel: "Premier Draft",
    setCode: "ECL",
    turnNumber: 3,
    onPlay: true,
    playerLibraryCount: 30,
    playerLandsRemaining: 10,
    playerDeck: [],
    opponentPlayed: [],
    playerGraveyard: [],
    playerExile: [],
    opponentGraveyard: [],
    opponentExile: [],
    opponentHandSlots: [],
    opponentThreats: [],
    opponentOpenMana: {
      isAutoMode: true,
      totalOpenMana: 0,
      availableColors: { W: 0, U: 0, B: 0, R: 0, G: 0, C: 0 },
    },
    limitedTricks: [],
    recentBombAlert: {
      instanceId: 701,
      card: {
        arenaId: 701,
        setCode: "ECL",
        nameEn: "Bomb",
        nameZh: null,
        manaCost: "",
        cmc: 0,
        colors: [],
        types: [],
        typeLineZh: null,
        rarity: "rare",
        orderMythic: 0,
        orderColor: 0,
        enText: "",
        zhText: "",
        isDfc: false,
        backZhName: null,
        backZhText: null,
        localArtCropPath: null,
        localFrontImgPath: null,
        localBackImgPath: null,
        frontImgLang: "zh",
      },
      zone: "battlefield",
      tier: "S",
      threatScore: 90,
      ptText: "",
      isTapped: false,
      isToken: false,
      count: 1,
      reasons: [],
    },
  };
}

describe("bomb alert live dismissal", () => {
  it("builds a stable key from arena id + window", () => {
    expect(liveBombKey(snapshotWithBomb(1234))).toBe("701:1234");
    expect(liveBombKey(null)).toBeNull();
    const noBomb = snapshotWithBomb(1234);
    noBomb.threatPrediction = {
      ...noBomb.threatPrediction!,
      bombAlert: undefined,
    };
    expect(liveBombKey(noBomb)).toBeNull();
  });

  it("hides only the matching live bomb and never touches mock", () => {
    const snapshot = snapshotWithBomb(1234);
    const state = overlayStateWithBomb();
    const dismissed = applyBombDismissal(state, "live", snapshot, "701:1234");
    expect(dismissed.recentBombAlert).toBeNull();

    const otherWindow = applyBombDismissal(state, "live", snapshot, "701:9999");
    expect(otherWindow.recentBombAlert).not.toBeNull();

    const mockMode = applyBombDismissal(state, "mock", snapshot, "701:1234");
    expect(mockMode.recentBombAlert).not.toBeNull();

    const noDismiss = applyBombDismissal(state, "live", snapshot, null);
    expect(noDismiss.recentBombAlert).not.toBeNull();
  });
});
