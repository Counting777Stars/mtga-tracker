import { describe, expect, it } from "vitest";
import {
  buildDraftMatchPackKey,
  consumeFocusRecoveryNonce,
  consumeManualRefreshNonce,
  shouldAcceptVisualMatchResult,
  toClientNormalizedGrid,
} from "./draftSlotMatchPure";

describe("draftSlotMatchPure (#221)", () => {
  it("converts safeViewport-relative fallback layout into client-normalized coordinates", () => {
    const client = toClientNormalizedGrid(
      { cols: 8, x0: 0.17, y0: 0.16, cardW: 0.07, cardH: 0.176, dx: 0.083, dy: 0.188 },
      { x: 120, y: 0, width: 1680, height: 1050 },
      { width: 1920, height: 1050 }
    );
    expect(client.x0).toBeCloseTo((120 + 0.17 * 1680) / 1920, 5);
    expect(client.cardW).toBeCloseTo((0.07 * 1680) / 1920, 5);
    expect(client.cardH).toBeCloseTo(0.176, 5);
  });

  it("preserves multiplicity in pack fingerprint and rejects stale or wrong-pick responses", () => {
    const grid = { cols: 8, x0: 0.17, y0: 0.16, cardW: 0.07, cardH: 0.176, dx: 0.083, dy: 0.188 };
    const k1 = buildDraftMatchPackKey({
      draftId: "d1",
      setCode: "TRK",
      packNumber: 2,
      pickNumber: 6,
      arenaIds: [101, 101, 102],
      layoutMode: "bottom_deck",
      physW: 1920,
      physH: 1080,
      grid,
    });
    const k2 = buildDraftMatchPackKey({
      draftId: "d1",
      setCode: "TRK",
      packNumber: 2,
      pickNumber: 6,
      arenaIds: [101, 102],
      layoutMode: "bottom_deck",
      physW: 1920,
      physH: 1080,
      grid,
    });
    expect(k1).not.toBe(k2);

    const kSwappedOrder = buildDraftMatchPackKey({
      draftId: "d1",
      setCode: "TRK",
      packNumber: 2,
      pickNumber: 6,
      arenaIds: [102, 101, 101],
      layoutMode: "bottom_deck",
      physW: 1920,
      physH: 1080,
      grid,
    });
    expect(kSwappedOrder).not.toBe(k1);

    expect(
      shouldAcceptVisualMatchResult({
        expectedSeq: 4,
        currentSeq: 4,
        expectedDraftId: "d1",
        expectedPack: 2,
        expectedPick: 6,
        result: { stale: false, requestSeq: 4, draftId: "d1", packNumber: 2, pickNumber: 6 },
      })
    ).toBe(true);

    expect(
      shouldAcceptVisualMatchResult({
        expectedSeq: 4,
        currentSeq: 5,
        expectedDraftId: "d1",
        expectedPack: 2,
        expectedPick: 6,
        result: { stale: false, requestSeq: 4, draftId: "d1", packNumber: 2, pickNumber: 6 },
      })
    ).toBe(false);

    expect(
      shouldAcceptVisualMatchResult({
        expectedSeq: 4,
        currentSeq: 4,
        expectedDraftId: "d1",
        expectedPack: 2,
        expectedPick: 6,
        result: { stale: true, requestSeq: 4, draftId: "d1", packNumber: 2, pickNumber: 6 },
      })
    ).toBe(false);
  });

  it("defers consuming manualRefreshNonce while detectingDraftGrid is true and fires once it finishes", () => {
    let lastConsumed = 0;
    const whileDetecting = consumeManualRefreshNonce(1, lastConsumed, true);
    expect(whileDetecting).toEqual({ shouldTrigger: false, nextConsumedNonce: 0 });
    lastConsumed = whileDetecting.nextConsumedNonce;

    const afterDetecting = consumeManualRefreshNonce(1, lastConsumed, false);
    expect(afterDetecting).toEqual({ shouldTrigger: true, nextConsumedNonce: 1 });
    lastConsumed = afterDetecting.nextConsumedNonce;

    const repeated = consumeManualRefreshNonce(1, lastConsumed, false);
    expect(repeated).toEqual({ shouldTrigger: false, nextConsumedNonce: 1 });
  });

  it("recovers once on focus transition only when unresolved tie groups remain empty", () => {
    expect(
      consumeFocusRecoveryNonce({
        currentNonce: 1,
        lastConsumedNonce: 0,
        detectingDraftGrid: true,
        matchesCount: 0,
        tieGroupCount: 1,
      })
    ).toEqual({ shouldTrigger: false, nextConsumedNonce: 0 });

    expect(
      consumeFocusRecoveryNonce({
        currentNonce: 1,
        lastConsumedNonce: 0,
        detectingDraftGrid: false,
        matchesCount: 0,
        tieGroupCount: 1,
      })
    ).toEqual({ shouldTrigger: true, nextConsumedNonce: 1 });

    expect(
      consumeFocusRecoveryNonce({
        currentNonce: 2,
        lastConsumedNonce: 1,
        detectingDraftGrid: false,
        matchesCount: 2,
        tieGroupCount: 1,
      })
    ).toEqual({ shouldTrigger: false, nextConsumedNonce: 2 });
  });
});
