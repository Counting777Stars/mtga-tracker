import { describe, expect, it } from "vitest";
import { adaptLiveSnapshotToOverlayState } from "./matchAdapter";
import type { CardMeta, MatchLiveSnapshot } from "../types/tracker";

function card(arenaId: number, nameEn: string): CardMeta {
  return {
    arenaId,
    setCode: "ECL",
    nameEn,
    nameZh: null,
    manaCost: "{1}{U}",
    cmc: 2,
    colors: ["U"],
    types: ["Creature"],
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
  };
}

function snapshot(
  threatPrediction: MatchLiveSnapshot["threatPrediction"]
): MatchLiveSnapshot {
  return {
    inMatch: true,
    matchId: "mock",
    formatCategory: "limited",
    formatKey: "limited.premier_draft",
    setCode: "ECL",
    gameNumber: 1,
    turnNumber: 4,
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
    opponentOpenManaTotal: 2,
    opponentOpenManaLandGrpIds: [],
    opponentOpenManaColors: { W: 0, U: 2, B: 0, R: 0, G: 0 },
    manualOpenMana: { enabled: false, total: 0, colors: {} },
    lastResult: "",
    threatPrediction,
  };
}

const translate = (key: string, options?: { defaultValue?: string; value?: number }) =>
  typeof options?.value === "number" ? `${key}:${options.value}` : key;

describe("matchAdapter threat prediction mapping", () => {
  it("maps threat/trick items and translates reason keys", () => {
    const cardCache = {
      101: card(101, "Bomb"),
      102: card(102, "Counter"),
    };
    const state = adaptLiveSnapshotToOverlayState(
      snapshot({
        schemaVersion: 1,
        generatedAtMs: Date.now(),
        ratingsSource: "17lands",
        items: [
          {
            kind: "threat",
            arenaId: 101,
            score: 91,
            tier: "S",
            timing: "now",
            sourceKind: "limited_set",
            zone: "battlefield",
            instanceId: 501,
            isTapped: true,
            count: 2,
            power: 5,
            toughness: 5,
            reasons: [{ key: "overlay.threatReasons.rating", value: 63.2 }],
          },
          {
            kind: "trick",
            arenaId: 102,
            score: 61,
            tier: "B",
            timing: "open_mana",
            sourceKind: "limited_set",
            reasons: [{ key: "overlay.threatReasons.counter" }],
          },
        ],
        archetypeCandidates: [],
        bombAlert: {
          kind: "threat",
          arenaId: 101,
          score: 91,
          tier: "S",
          timing: "now",
          sourceKind: "limited_set",
          zone: "battlefield",
          instanceId: 501,
          count: 1,
          power: 5,
          toughness: 5,
          reasons: [{ key: "overlay.threatReasons.bomb" }],
        },
        bombAlertUntilMs: Date.now() + 60_000,
      }),
      cardCache,
      translate
    );

    expect(state.opponentThreats).toHaveLength(1);
    expect(state.opponentThreats[0].card.nameEn).toBe("Bomb");
    expect(state.opponentThreats[0].tier).toBe("S");
    expect(state.opponentThreats[0].ptText).toBe("5/5");
    expect(state.opponentThreats[0].isTapped).toBe(true);
    expect(state.opponentThreats[0].count).toBe(2);
    expect(state.opponentThreats[0].reasons[0]).toContain("63.2");

    expect(state.limitedTricks).toHaveLength(1);
    expect(state.limitedTricks[0].card.nameEn).toBe("Counter");
    expect(state.limitedTricks[0].tags[0]).toBe("overlay.threatReasons.counter");
    expect(state.limitedTricks[0].tagKeys).toEqual([
      "overlay.threatReasons.counter",
    ]);

    expect(state.recentBombAlert?.card.arenaId).toBe(101);
  });

  it("drops items whose cards are not hydrated yet and expired bomb alerts", () => {
    const state = adaptLiveSnapshotToOverlayState(
      snapshot({
        schemaVersion: 1,
        generatedAtMs: Date.now(),
        ratingsSource: "local_heuristic",
        items: [
          {
            kind: "threat",
            arenaId: 999,
            score: 80,
            tier: "A",
            timing: "now",
            sourceKind: "limited_set",
            reasons: [],
          },
        ],
        archetypeCandidates: [],
        bombAlert: {
          kind: "threat",
          arenaId: 999,
          score: 80,
          tier: "A",
          timing: "now",
          sourceKind: "limited_set",
          reasons: [],
        },
        bombAlertUntilMs: Date.now() - 10,
      }),
      {},
      translate
    );
    expect(state.opponentThreats).toHaveLength(0);
    expect(state.limitedTricks).toHaveLength(0);
    expect(state.recentBombAlert).toBeNull();
  });

  it("keeps empty outputs when the snapshot predates 4A-2", () => {
    const state = adaptLiveSnapshotToOverlayState(snapshot(undefined), {}, translate);
    expect(state.opponentThreats).toHaveLength(0);
    expect(state.limitedTricks).toHaveLength(0);
    expect(state.recentBombAlert).toBeNull();
  });

  it("sorts tricks by CMC then name (not by score)", () => {
    const cheap = { ...card(201, "Zeta Cheap"), cmc: 1 };
    const expensive = { ...card(202, "Alpha Expensive"), cmc: 4 };
    const state = adaptLiveSnapshotToOverlayState(
      snapshot({
        schemaVersion: 1,
        generatedAtMs: Date.now(),
        ratingsSource: "local_heuristic",
        items: [
          {
            kind: "trick",
            arenaId: 202,
            score: 90,
            tier: "S",
            timing: "open_mana",
            sourceKind: "limited_set",
            reasons: [],
          },
          {
            kind: "trick",
            arenaId: 201,
            score: 40,
            tier: "C",
            timing: "open_mana",
            sourceKind: "limited_set",
            reasons: [],
          },
        ],
        archetypeCandidates: [],
      }),
      { 201: cheap, 202: expensive },
      translate
    );
    expect(state.limitedTricks.map((trick) => trick.card.arenaId)).toEqual([
      201, 202,
    ]);
  });

  it("exposes 4B-3 archetype candidates, meta key and sideboard metadata", () => {
    const cardCache = {
      301: card(301, "Constructed Threat"),
      302: card(302, "Sideboard Trick"),
    };
    const state = adaptLiveSnapshotToOverlayState(
      snapshot({
        schemaVersion: 1,
        generatedAtMs: Date.now(),
        ratingsSource: "meta_snapshot",
        metaFormatKey: "standard",
        selectedArchetypeId: "azorius",
        selectedArchetypeLocked: true,
        archetypeCandidates: [
          { id: "azorius", name: "Azorius Aggro", metaShare: 0.22, confidence: 0.62 },
          { id: "dimir", name: "Dimir Control", metaShare: 0.18, confidence: 0.24 },
        ],
        items: [
          {
            kind: "threat",
            arenaId: 301,
            score: 72,
            tier: "A",
            timing: "now",
            sourceKind: "constructed_meta",
            zone: "battlefield",
            instanceId: 301,
            count: 1,
            inclusionRate: 0.72,
            isSideboard: true,
            reasons: [{ key: "overlay.threatReasons.metaInclusion", value: 72 }],
          },
          {
            kind: "trick",
            arenaId: 302,
            score: 55,
            tier: "B",
            timing: "open_mana",
            sourceKind: "constructed_meta",
            inclusionRate: 0.31,
            isSideboard: true,
            reasons: [{ key: "overlay.threatReasons.metaInclusion", value: 31 }],
          },
        ],
      }),
      cardCache,
      translate
    );
    expect(state.metaFormatKey).toBe("standard");
    expect(state.threatRatingsSource).toBe("meta_snapshot");
    expect(state.selectedArchetypeId).toBe("azorius");
    expect(state.archetypeLocked).toBe(true);
    expect(state.archetypeCandidates).toHaveLength(2);
    expect(state.opponentThreats[0].isSideboard).toBe(true);
    expect(state.opponentThreats[0].inclusionRate).toBe(0.72);
    expect(state.limitedTricks[0].isSideboard).toBe(true);
    expect(state.limitedTricks[0].sourceKind).toBe("constructed_meta");
  });
});
