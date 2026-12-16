import { describe, expect, it } from "vitest";
import {
  IMAGE_RETRY_DELAYS_MS,
  cardHasLocalImage,
  dueImageRetryIds,
  imageRetryDelayMs,
  missingImageArenaIds,
  patchDraftCards,
} from "./cardImages";
import type { CardMeta, DraftOverlayState } from "../types/tracker";

function card(arenaId: number, artCrop: string | null, front: string | null): CardMeta {
  return {
    arenaId,
    setCode: "TRK",
    nameEn: `Card ${arenaId}`,
    nameZh: null,
    manaCost: "",
    cmc: 0,
    colors: [],
    types: [],
    typeLineZh: null,
    rarity: "common",
    orderMythic: 0,
    orderColor: 0,
    enText: "",
    zhText: "",
    isDfc: false,
    backZhName: null,
    backZhText: null,
    localArtCropPath: artCrop,
    localFrontImgPath: front,
    localBackImgPath: null,
    frontImgLang: "zh",
  };
}

describe("card image retry helpers", () => {
  it("treats a card with any local image as resolved", () => {
    expect(cardHasLocalImage(card(1, "/a.webp", null))).toBe(true);
    expect(cardHasLocalImage(card(2, null, "/b.webp"))).toBe(true);
    expect(cardHasLocalImage(card(3, null, null))).toBe(false);
    expect(cardHasLocalImage(null)).toBe(false);
  });

  it("collects only cached cards without images, sorted by arenaId", () => {
    const cache = {
      30: card(30, null, null),
      10: card(10, "/a.webp", null),
      20: card(20, null, null),
    };
    expect(missingImageArenaIds(cache)).toEqual([20, 30]);
  });

  it("backs off 15s -> 45s -> 120s then stops", () => {
    expect(IMAGE_RETRY_DELAYS_MS).toEqual([15_000, 45_000, 120_000]);
    expect(imageRetryDelayMs(0)).toBe(15_000);
    expect(imageRetryDelayMs(1)).toBe(45_000);
    expect(imageRetryDelayMs(2)).toBe(120_000);
    expect(imageRetryDelayMs(3)).toBeNull();
  });

  it("merges all due cards into one batch (P2)", () => {
    const due = new Map<number, number>([
      [30, 1_000],
      [10, 1_000],
      [20, 5_000],
    ]);
    expect(dueImageRetryIds(due, 1_500)).toEqual([10, 30]);
    expect(dueImageRetryIds(due, 5_000)).toEqual([10, 20, 30]);
    expect(dueImageRetryIds(due, 0)).toEqual([]);
  });

  it("patches newly hydrated draft pack & picked images while ignoring unrelated batches", () => {
    const baseState: DraftOverlayState = {
      inDraft: true,
      draftId: "d1",
      setCode: "TRK",
      packNumber: 1,
      pickNumber: 3,
      packCandidates: [
        {
          card: { ...card(106749, null, null), limitedRating: { gihWr: 0.56, iwd: null, alsa: 3.5, grade: "C+" } },
          gridIndex: 0,
          rank: 1,
          score: 27.5,
          synergyDelta: 0,
          source: "cloud",
          reasons: [],
        },
      ],
      pickedCards: [
        {
          card: card(106652, "/crop/106652.webp", "/zhs/106652.webp"),
          initialCount: 1,
          remainingCount: 1,
          drawProbability: 0,
        },
      ],
      colorCounts: { W: 0, U: 1, B: 0, R: 0, G: 0, C: 0 },
    };
    const mergeKeepRating = (base: CardMeta, fetched: CardMeta): CardMeta => ({
      ...fetched,
      limitedRating: fetched.limitedRating ?? base.limitedRating,
    });

    expect(patchDraftCards(baseState, [{ arenaId: 999999, card: card(999999, "/c.webp", "/f.webp") }], mergeKeepRating)).toBeNull();

    const patched = patchDraftCards(
      baseState,
      [{ arenaId: 106749, card: card(106749, "/crop/106749.webp", "/zhs/106749.webp") }],
      mergeKeepRating
    );
    expect(patched).not.toBeNull();
    expect(patched?.packCandidates[0].card.localFrontImgPath).toBe("/zhs/106749.webp");
    expect(patched?.packCandidates[0].card.localArtCropPath).toBe("/crop/106749.webp");
    expect(patched?.packCandidates[0].card.limitedRating?.gihWr).toBe(0.56);
    expect(patched?.pickedCards[0].card.localFrontImgPath).toBe("/zhs/106652.webp");
  });
});
