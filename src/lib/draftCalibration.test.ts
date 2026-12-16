import { describe, expect, it } from "vitest";
import {
  createDefaultDraftCalibration,
  detectedGridCacheKey,
  DRAFT_CALIBRATION_SCHEMA_VERSION,
  findDetectedDraftGrid,
  hasDetectedGridForResolution,
  migrateDraftCalibration,
  shouldAutoDetectDraftGrid,
} from "./draftCalibration";

const V1 = {
  activeMode: "bottom_deck" as const,
  frameHighlightMode: "top3" as const,
  layouts: {
    bottom_deck: {
      cols: 8,
      x0: 0.171,
      y0: 0.163,
      cardW: 0.071,
      cardH: 0.1753,
      dx: 0.0835,
      dy: 0.1875,
    },
    right_deck: {
      cols: 5,
      x0: 0.1426,
      y0: 0.1665,
      cardW: 0.0967,
      cardH: 0.2363,
      dx: 0.1028,
      dy: 0.2485,
    },
  },
};

const V2 = {
  schemaVersion: 2,
  activeMode: "bottom_deck" as const,
  frameHighlightMode: "top3" as const,
  layouts: {
    bottom_deck: {
      cols: 8,
      x0: 0.1747,
      y0: 0.1725,
      cardW: 0.0725,
      cardH: 0.181,
      dx: 0.0832,
      dy: 0.1927,
    },
    right_deck: { ...V1.layouts.right_deck },
  },
};

const V3 = {
  schemaVersion: 3,
  activeMode: "bottom_deck" as const,
  frameHighlightMode: "top3" as const,
  layouts: {
    bottom_deck: {
      cols: 8,
      x0: 0.1689,
      y0: 0.1649,
      cardW: 0.0703,
      cardH: 0.1736,
      dx: 0.0847,
      dy: 0.1823,
    },
    right_deck: {
      cols: 5,
      x0: 0.1426,
      y0: 0.1632,
      cardW: 0.0947,
      cardH: 0.2344,
      dx: 0.1013,
      dy: 0.2535,
    },
  },
};

describe("draft calibration v4 migration (#107 / #129 / #131)", () => {
  it("silently upgrades untouched v1, v2, and v3 defaults to v4", () => {
    const v4 = createDefaultDraftCalibration();
    for (const legacy of [V1, V2, V3]) {
      const result = migrateDraftCalibration(structuredClone(legacy));
      expect(result.changed).toBe(true);
      expect(result.calibration?.schemaVersion).toBe(
        DRAFT_CALIBRATION_SCHEMA_VERSION
      );
      expect(result.calibration?.layouts).toEqual(v4.layouts);
    }
  });

  it("preserves user-adjusted bottom_deck while upgrading untouched right_deck to v4", () => {
    const custom = structuredClone(V2);
    custom.layouts.bottom_deck.x0 = 0.19;
    const result = migrateDraftCalibration(custom);
    expect(result.changed).toBe(true);
    expect(result.calibration?.schemaVersion).toBe(4);
    expect(result.calibration?.layouts.bottom_deck.x0).toBe(0.19);
    expect(result.calibration?.layouts.right_deck).toEqual(
      createDefaultDraftCalibration().layouts.right_deck
    );
  });

  it("preserves user-adjusted right_deck while upgrading untouched bottom_deck to v4", () => {
    const custom = structuredClone(V3);
    custom.layouts.right_deck.y0 = 0.18;
    const result = migrateDraftCalibration(custom);
    expect(result.changed).toBe(true);
    expect(result.calibration?.schemaVersion).toBe(4);
    expect(result.calibration?.layouts.right_deck.y0).toBe(0.18);
    expect(result.calibration?.layouts.bottom_deck).toEqual(
      createDefaultDraftCalibration().layouts.bottom_deck
    );
  });

  it("does not touch a v4 calibration", () => {
    const v4 = createDefaultDraftCalibration();
    const result = migrateDraftCalibration(v4);
    expect(result.changed).toBe(false);
    expect(result.calibration).toEqual(v4);
  });

  it("matches cached detected grids within 4px DPI rounding tolerance", () => {
    const grid = {
      mode: "bottom_deck" as const,
      cols: 8,
      x0: 0.17,
      y0: 0.1615,
      cardW: 0.0703,
      cardH: 0.1762,
      dx: 0.0834,
      dy: 0.1875,
      coordSpace: "client" as const,
      confidence: 0.92,
      clientWidthPx: 3840,
      clientHeightPx: 2160,
    };
    const grids = { [detectedGridCacheKey(3840, 2160, "bottom_deck")]: grid };
    expect(findDetectedDraftGrid(grids, 3840, 2160, "bottom_deck")).toEqual(grid);
    expect(findDetectedDraftGrid(grids, 3838, 2159, "bottom_deck")).toEqual(grid);
    expect(findDetectedDraftGrid(grids, 3840, 2160, "right_deck")).toBeNull();
    expect(hasDetectedGridForResolution(grids, 3839, 2160)).toBe(true);
    expect(hasDetectedGridForResolution(grids, 1920, 1080)).toBe(false);
  });

  it("blocks non-forced auto-detect when useDetectedGrid=false and allows explicit force=true", () => {
    const grid = {
      mode: "bottom_deck" as const,
      cols: 8,
      x0: 0.17,
      y0: 0.1615,
      cardW: 0.0703,
      cardH: 0.1762,
      dx: 0.0834,
      dy: 0.1875,
      coordSpace: "client" as const,
      confidence: 0.92,
      clientWidthPx: 3840,
      clientHeightPx: 2160,
    };
    const grids = { [detectedGridCacheKey(3840, 2160, "bottom_deck")]: grid };

    // After manual edit/reset (useDetectedGrid=false), exiting edit mode or next pick must not re-detect.
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        isEditMode: false,
        useDetectedGrid: false,
        packCount: 14,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: {},
      })
    ).toBe(false);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        force: false,
        useDetectedGrid: false,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: grids,
      })
    ).toBe(false);

    // Explicit user click ("Auto" -> force=true) re-enables detection even when useDetectedGrid=false or cached.
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        force: true,
        useDetectedGrid: false,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: grids,
      })
    ).toBe(true);

    // Enabled auto-detect runs only when the current resolution is uncached.
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        isEditMode: false,
        useDetectedGrid: true,
        packCount: 14,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: grids,
      })
    ).toBe(false);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        isEditMode: false,
        useDetectedGrid: true,
        packCount: 14,
        physW: 2560,
        physH: 1440,
        detectedDraftGrids: grids,
      })
    ).toBe(true);
  });

  it("supports 5-col mode switch cache check and late-pick force refresh (#234)", () => {
    const grid8 = {
      mode: "bottom_deck" as const,
      cols: 8,
      x0: 0.17,
      y0: 0.1615,
      cardW: 0.0703,
      cardH: 0.1762,
      dx: 0.0834,
      dy: 0.1875,
      coordSpace: "client" as const,
      confidence: 0.92,
      clientWidthPx: 3840,
      clientHeightPx: 2160,
    };
    const grids = { [detectedGridCacheKey(3840, 2160, "bottom_deck")]: grid8 };

    // When 8-col is already cached, switching to 5-col still needs auto-detect for right_deck.
    expect(hasDetectedGridForResolution(grids, 3840, 2160, "bottom_deck")).toBe(true);
    expect(hasDetectedGridForResolution(grids, 3840, 2160, "right_deck")).toBe(false);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        isEditMode: false,
        useDetectedGrid: true,
        packCount: 4,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: grids,
        activeMode: "right_deck",
      })
    ).toBe(true);

    // Explicit Refresh (force=true) must work even when packCount < 8 (e.g. P3P11 with 4 cards).
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        force: true,
        useDetectedGrid: true,
        packCount: 4,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: grids,
        activeMode: "right_deck",
      })
    ).toBe(true);

    // Single-row cached 5-col grid refines once a multi-row pack (> 5 cards) arrives.
    const grid5 = {
      ...grid8,
      mode: "right_deck" as const,
      cols: 5,
      x0: 0.1436,
      cardW: 0.0957,
      cardH: 0.237,
      dx: 0.102,
      dy: 0.251,
    };
    const bothGrids = {
      ...grids,
      [detectedGridCacheKey(3840, 2160, "right_deck")]: grid5,
    };
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: true,
        packCount: 4,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
        detectedSingleRowOnly: true,
      })
    ).toBe(false);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: true,
        packCount: 14,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
        detectedSingleRowOnly: true,
      })
    ).toBe(true);

    // Pick-level mode recheck runs automatically when useDetectedGrid=true and packCount>=1 (#236 / #238).
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: true,
        recheckOnPick: true,
        packCount: 4,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
      })
    ).toBe(true);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: true,
        recheckOnPick: true,
        packCount: 1,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
      })
    ).toBe(true);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        force: true,
        useDetectedGrid: true,
        packCount: 1,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
      })
    ).toBe(true);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: false,
        recheckOnPick: true,
        packCount: 14,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
      })
    ).toBe(false);
    expect(
      shouldAutoDetectDraftGrid({
        isTauri: true,
        useDetectedGrid: true,
        recheckOnPick: true,
        packCount: 0,
        physW: 3840,
        physH: 2160,
        detectedDraftGrids: bothGrids,
        activeMode: "right_deck",
      })
    ).toBe(false);
  });
});
