import type { DraftLayoutMode, LogicalRect } from "../types/tracker";

export interface ClientNormalizedGrid {
  cols: number;
  x0: number;
  y0: number;
  cardW: number;
  cardH: number;
  dx: number;
  dy: number;
}

export function toClientNormalizedGrid(
  layout: ClientNormalizedGrid,
  frameRect: LogicalRect,
  gameSize: { width: number; height: number }
): ClientNormalizedGrid {
  if (
    frameRect.width <= 0 ||
    frameRect.height <= 0 ||
    gameSize.width <= 0 ||
    gameSize.height <= 0
  ) {
    return layout;
  }
  const scaleX = frameRect.width / gameSize.width;
  const scaleY = frameRect.height / gameSize.height;
  return {
    cols: Math.max(1, layout.cols),
    x0: frameRect.x / gameSize.width + layout.x0 * scaleX,
    y0: frameRect.y / gameSize.height + layout.y0 * scaleY,
    cardW: layout.cardW * scaleX,
    cardH: layout.cardH * scaleY,
    dx: layout.dx * scaleX,
    dy: layout.dy * scaleY,
  };
}

export function buildDraftMatchPackKey(params: {
  draftId: string | null;
  setCode: string;
  packNumber: number;
  pickNumber: number;
  arenaIds: number[];
  layoutMode: DraftLayoutMode;
  physW: number;
  physH: number;
  grid: ClientNormalizedGrid;
}): string {
  // Keep ordered arenaIds because VisualSlotMatch.packIndex indexes into
  // sortPackCardsMtgaOrder(...); a score refresh that swaps tied cards must invalidate.
  const orderedIds = params.arenaIds.join(",");
  const q = (v: number) => v.toFixed(4);
  return [
    params.draftId ?? "",
    params.setCode.toUpperCase(),
    params.packNumber,
    params.pickNumber,
    orderedIds,
    params.layoutMode,
    `${params.physW}x${params.physH}`,
    `${params.grid.cols}:${q(params.grid.x0)}:${q(params.grid.y0)}:${q(params.grid.cardW)}:${q(params.grid.cardH)}:${q(params.grid.dx)}:${q(params.grid.dy)}`,
  ].join("|");
}

export function shouldAcceptVisualMatchResult(params: {
  expectedSeq: number;
  currentSeq: number;
  expectedDraftId: string | null;
  expectedPack: number;
  expectedPick: number;
  result: {
    stale: boolean;
    requestSeq: number;
    draftId?: string | null;
    packNumber: number;
    pickNumber: number;
  };
}): boolean {
  const { result } = params;
  if (result.stale) return false;
  if (params.expectedSeq !== params.currentSeq) return false;
  if (result.requestSeq !== params.expectedSeq) return false;
  if ((result.draftId ?? null) !== params.expectedDraftId) return false;
  return result.packNumber === params.expectedPack && result.pickNumber === params.expectedPick;
}

/**
 * Waits until grid detection finishes before consuming a manual refresh nonce,
 * preventing clicks while `detectingDraftGrid === true` from dropping visual re-match.
 */
export function consumeManualRefreshNonce(
  currentNonce: number,
  lastConsumedNonce: number,
  detectingDraftGrid: boolean
): { shouldTrigger: boolean; nextConsumedNonce: number } {
  if (currentNonce === lastConsumedNonce || detectingDraftGrid) {
    return { shouldTrigger: false, nextConsumedNonce: lastConsumedNonce };
  }
  return { shouldTrigger: true, nextConsumedNonce: currentNonce };
}

/**
 * Triggers a one-shot recovery visual match when focus/visibility returns and
 * initial matching ended empty (`matchesCount === 0`) for an unresolved tie group.
 */
export function consumeFocusRecoveryNonce(params: {
  currentNonce: number;
  lastConsumedNonce: number;
  detectingDraftGrid: boolean;
  matchesCount: number;
  tieGroupCount: number;
}): { shouldTrigger: boolean; nextConsumedNonce: number } {
  const {
    currentNonce,
    lastConsumedNonce,
    detectingDraftGrid,
    matchesCount,
    tieGroupCount,
  } = params;
  if (currentNonce === lastConsumedNonce || detectingDraftGrid) {
    return { shouldTrigger: false, nextConsumedNonce: lastConsumedNonce };
  }
  return {
    shouldTrigger: matchesCount === 0 && tieGroupCount > 0,
    nextConsumedNonce: currentNonce,
  };
}
