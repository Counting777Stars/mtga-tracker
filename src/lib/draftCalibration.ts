import type {
  DetectedDraftGrid,
  DraftGridCalibration,
  DraftLayoutMode,
} from "@/types/tracker";

type DraftGridLayout = DraftGridCalibration["layouts"]["bottom_deck"];

export const DRAFT_CALIBRATION_SCHEMA_VERSION = 4;

/** v1 defaults shipped before the 16:9 re-calibration (Issue #107 5A-2). */
const V1_BOTTOM_DECK: DraftGridLayout = {
  cols: 8,
  x0: 0.171,
  y0: 0.163,
  cardW: 0.071,
  cardH: 0.1753,
  dx: 0.0835,
  dy: 0.1875,
};

/** v2 defaults shipped in Issue #107 5A-2. */
const V2_BOTTOM_DECK: DraftGridLayout = {
  cols: 8,
  x0: 0.1747,
  y0: 0.1725,
  cardW: 0.0725,
  cardH: 0.181,
  dx: 0.0832,
  dy: 0.1927,
};

/** v3 defaults shipped in Issue #129. */
const V3_BOTTOM_DECK: DraftGridLayout = {
  cols: 8,
  x0: 0.1689,
  y0: 0.1649,
  cardW: 0.0703,
  cardH: 0.1736,
  dx: 0.0847,
  dy: 0.1823,
};

/** Legacy v1/v2 defaults for 5-col right-deck mode before Issue #129. */
const LEGACY_RIGHT_DECK: DraftGridLayout = {
  cols: 5,
  x0: 0.1426,
  y0: 0.1665,
  cardW: 0.0967,
  cardH: 0.2363,
  dx: 0.1028,
  dy: 0.2485,
};

/** v4 16:9 fallback defaults verified against real 16:9 MTGA screenshots (Issue #131). */
const V4_BOTTOM_DECK: DraftGridLayout = {
  cols: 8,
  x0: 0.1700,
  y0: 0.1615,
  cardW: 0.0703,
  cardH: 0.1762,
  dx: 0.0834,
  dy: 0.1875,
};

const V4_RIGHT_DECK: DraftGridLayout = {
  cols: 5,
  x0: 0.1426,
  y0: 0.1632,
  cardW: 0.0947,
  cardH: 0.2344,
  dx: 0.1013,
  dy: 0.2535,
};

export function createDefaultDraftCalibration(): DraftGridCalibration {
  return {
    schemaVersion: DRAFT_CALIBRATION_SCHEMA_VERSION,
    activeMode: "bottom_deck",
    frameHighlightMode: "top3",
    layouts: {
      bottom_deck: { ...V4_BOTTOM_DECK },
      right_deck: { ...V4_RIGHT_DECK },
    },
  };
}

function sameGrid(a: DraftGridLayout, b: DraftGridLayout): boolean {
  return (
    a.cols === b.cols &&
    a.x0 === b.x0 &&
    a.y0 === b.y0 &&
    a.cardW === b.cardW &&
    a.cardH === b.cardH &&
    a.dx === b.dx &&
    a.dy === b.dy
  );
}

/**
 * Migrate a persisted calibration:
 * - untouched v1/v2/v3 defaults move silently to v4 for each layout independently;
 * - user-adjusted values are preserved, stamped with schemaVersion 4.
 */
export function migrateDraftCalibration(
  calibration: DraftGridCalibration | null | undefined
): { calibration: DraftGridCalibration | null; changed: boolean } {
  if (!calibration) {
    return { calibration: null, changed: false };
  }
  if ((calibration.schemaVersion ?? 1) >= DRAFT_CALIBRATION_SCHEMA_VERSION) {
    return { calibration, changed: false };
  }
  const next = structuredClone(calibration);
  if (
    sameGrid(next.layouts.bottom_deck, V1_BOTTOM_DECK) ||
    sameGrid(next.layouts.bottom_deck, V2_BOTTOM_DECK) ||
    sameGrid(next.layouts.bottom_deck, V3_BOTTOM_DECK)
  ) {
    next.layouts.bottom_deck = { ...V4_BOTTOM_DECK };
  }
  if (sameGrid(next.layouts.right_deck, LEGACY_RIGHT_DECK)) {
    next.layouts.right_deck = { ...V4_RIGHT_DECK };
  }
  next.schemaVersion = DRAFT_CALIBRATION_SCHEMA_VERSION;
  return { calibration: next, changed: true };
}

export function detectedGridCacheKey(
  clientWidthPx: number,
  clientHeightPx: number,
  mode: DraftLayoutMode
): string {
  return `${Math.round(clientWidthPx)}x${Math.round(clientHeightPx)}:${mode}`;
}

/** Find a cached detected grid matching the physical client size within 4px rounding tolerance. */
export function findDetectedDraftGrid(
  grids: Record<string, DetectedDraftGrid>,
  physW: number,
  physH: number,
  mode: DraftLayoutMode
): DetectedDraftGrid | null {
  const exact = grids[detectedGridCacheKey(physW, physH, mode)];
  if (exact) {
    return exact;
  }
  for (const grid of Object.values(grids)) {
    if (
      grid.mode === mode &&
      Math.abs(grid.clientWidthPx - physW) <= 4 &&
      Math.abs(grid.clientHeightPx - physH) <= 4
    ) {
      return grid;
    }
  }
  return null;
}

export function hasDetectedGridForResolution(
  grids: Record<string, DetectedDraftGrid>,
  physW: number,
  physH: number,
  activeMode?: DraftLayoutMode
): boolean {
  if (activeMode) {
    return findDetectedDraftGrid(grids, physW, physH, activeMode) !== null;
  }
  return (
    findDetectedDraftGrid(grids, physW, physH, "bottom_deck") !== null ||
    findDetectedDraftGrid(grids, physW, physH, "right_deck") !== null
  );
}

/** Decide whether live draft auto-detection should run without overriding user manual edits. */
export function shouldAutoDetectDraftGrid(params: {
  isTauri: boolean;
  isEditMode?: boolean;
  detecting?: boolean;
  force?: boolean;
  recheckOnPick?: boolean;
  useDetectedGrid: boolean;
  packCount?: number;
  physW: number;
  physH: number;
  detectedDraftGrids: Record<string, DetectedDraftGrid>;
  activeMode?: DraftLayoutMode;
  detectedSingleRowOnly?: boolean;
}): boolean {
  const {
    isTauri,
    isEditMode = false,
    detecting = false,
    force = false,
    recheckOnPick = false,
    useDetectedGrid,
    packCount,
    physW,
    physH,
    detectedDraftGrids,
    activeMode,
    detectedSingleRowOnly = false,
  } = params;
  if (!isTauri || isEditMode || detecting) {
    return false;
  }
  if (physW < 320 || physH < 180) {
    return false;
  }
  if (force) {
    return packCount === undefined || packCount >= 1;
  }
  if (packCount !== undefined && packCount < 1) {
    return false;
  }
  if (!useDetectedGrid) {
    return false;
  }
  if (recheckOnPick) {
    return true;
  }
  const hasModeGrid = hasDetectedGridForResolution(
    detectedDraftGrids,
    physW,
    physH,
    activeMode
  );
  const modeCols = activeMode === "right_deck" ? 5 : 8;
  const shouldRefineSingleRow =
    detectedSingleRowOnly &&
    packCount !== undefined &&
    packCount > modeCols;
  if (hasModeGrid && !shouldRefineSingleRow) {
    return false;
  }
  return true;
}
