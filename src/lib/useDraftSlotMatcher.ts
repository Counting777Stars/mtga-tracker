import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  draftTieGroups,
  hasDraftSlotOrder,
  sortPackCardsMtgaOrder,
  type VisualSlotMatch,
} from "./draftPackOrder";
import {
  buildDraftMatchPackKey,
  consumeFocusRecoveryNonce,
  consumeManualRefreshNonce,
  shouldAcceptVisualMatchResult,
  type ClientNormalizedGrid,
} from "./draftSlotMatchPure";
import { matchDraftPackSlots, onCardsImagesHydrated } from "./tauri";
import type { DraftLayoutMode, DraftPickCandidate } from "@/types/tracker";

export { toClientNormalizedGrid, type ClientNormalizedGrid } from "./draftSlotMatchPure";

export function useDraftSlotMatcher(params: {
  enabled: boolean;
  draftId: string | null;
  setCode: string;
  packNumber: number;
  pickNumber: number;
  packCandidates: DraftPickCandidate[];
  layoutMode: DraftLayoutMode;
  clientGrid: ClientNormalizedGrid;
  physW: number;
  physH: number;
  preferredArtLang: "zh" | "en";
  detectingDraftGrid: boolean;
  manualRefreshNonce?: number;
  focusRecoveryNonce?: number;
}): { matches: VisualSlotMatch[]; hasMissingTemplates: boolean } {
  const {
    enabled,
    draftId,
    setCode,
    packNumber,
    pickNumber,
    packCandidates,
    layoutMode,
    clientGrid,
    physW,
    physH,
    preferredArtLang,
    detectingDraftGrid,
    manualRefreshNonce = 0,
    focusRecoveryNonce = 0,
  } = params;

  const [matches, setMatches] = useState<VisualSlotMatch[]>([]);
  const [hasMissingTemplates, setHasMissingTemplates] = useState(false);
  const matchSeqRef = useRef(0);
  const attemptedKeyRef = useRef<string | null>(null);
  const retryUsedKeyRef = useRef<string | null>(null);
  const hasMissingRef = useRef(false);
  const lastManualNonceRef = useRef(manualRefreshNonce);
  const lastFocusNonceRef = useRef(focusRecoveryNonce);

  const allMetadataValid = useMemo(
    () => packCandidates.length > 0 && packCandidates.every(hasDraftSlotOrder),
    [packCandidates]
  );
  const sorted = useMemo(() => sortPackCardsMtgaOrder(packCandidates), [packCandidates]);
  const tieGroups = useMemo(
    () => (enabled && allMetadataValid ? draftTieGroups(packCandidates) : []),
    [enabled, allMetadataValid, packCandidates]
  );
  const arenaIds = useMemo(() => sorted.map((c) => c.card.arenaId), [sorted]);

  const packKey = useMemo(
    () =>
      buildDraftMatchPackKey({
        draftId,
        setCode,
        packNumber,
        pickNumber,
        arenaIds,
        layoutMode,
        physW,
        physH,
        grid: clientGrid,
      }),
    [draftId, setCode, packNumber, pickNumber, arenaIds, layoutMode, physW, physH, clientGrid]
  );

  // Clear stale visual matches immediately whenever the pack/pick/grid key changes.
  useEffect(() => {
    matchSeqRef.current += 1;
    hasMissingRef.current = false;
    setHasMissingTemplates(false);
    setMatches([]);
  }, [packKey]);

  const runMatch = useCallback(async () => {
    if (
      !enabled ||
      !allMetadataValid ||
      tieGroups.length === 0 ||
      detectingDraftGrid ||
      physW < 320 ||
      physH < 180
    ) {
      return;
    }
    const seq = ++matchSeqRef.current;
    try {
      const result = await matchDraftPackSlots({
        draftId,
        setCode,
        packNumber,
        pickNumber,
        requestSeq: seq,
        packArenaIds: arenaIds,
        tieGroups,
        layoutMode,
        grid: clientGrid,
        clientWidthPx: physW,
        clientHeightPx: physH,
        preferredArtLang,
      });
      if (!result) return;
      if (
        !shouldAcceptVisualMatchResult({
          expectedSeq: seq,
          currentSeq: matchSeqRef.current,
          expectedDraftId: draftId,
          expectedPack: packNumber,
          expectedPick: pickNumber,
          result,
        })
      ) {
        return;
      }
      hasMissingRef.current = result.hasMissingTemplates;
      setHasMissingTemplates(result.hasMissingTemplates);
      setMatches(result.matched);
    } catch {
      // Visual matching is best-effort enhancement over #218; never throw into render.
    }
  }, [
    enabled,
    allMetadataValid,
    tieGroups,
    detectingDraftGrid,
    physW,
    physH,
    draftId,
    setCode,
    packNumber,
    pickNumber,
    arenaIds,
    layoutMode,
    clientGrid,
    preferredArtLang,
  ]);

  // Attempt 1: single on-demand capture 350ms after pack settles.
  useEffect(() => {
    if (
      !enabled ||
      !allMetadataValid ||
      tieGroups.length === 0 ||
      detectingDraftGrid ||
      physW < 320 ||
      physH < 180
    ) {
      return;
    }
    if (attemptedKeyRef.current === packKey) {
      return;
    }
    const timer = window.setTimeout(() => {
      if (attemptedKeyRef.current === packKey) return;
      attemptedKeyRef.current = packKey;
      void runMatch();
    }, 350);
    return () => window.clearTimeout(timer);
  }, [enabled, allMetadataValid, tieGroups.length, detectingDraftGrid, physW, physH, packKey, runMatch]);

  // Attempt 2: at most one coalesced 200ms retry after images hydrate if attempt 1 lacked templates.
  useEffect(() => {
    if (!enabled || tieGroups.length === 0) return;
    let retryTimer: number | null = null;
    const unlistenPromise = onCardsImagesHydrated(() => {
      if (!hasMissingRef.current || retryUsedKeyRef.current === packKey) {
        return;
      }
      if (retryTimer !== null) {
        window.clearTimeout(retryTimer);
      }
      retryTimer = window.setTimeout(() => {
        retryUsedKeyRef.current = packKey;
        void runMatch();
      }, 200);
    });
    return () => {
      if (retryTimer !== null) {
        window.clearTimeout(retryTimer);
      }
      void unlistenPromise.then((fn) => fn()).catch(() => undefined);
    };
  }, [enabled, tieGroups.length, packKey, runMatch]);

  // Manual trigger via header Auto/Refresh button (non-polling).
  useEffect(() => {
    const { shouldTrigger, nextConsumedNonce } = consumeManualRefreshNonce(
      manualRefreshNonce,
      lastManualNonceRef.current,
      detectingDraftGrid
    );
    if (!shouldTrigger) return;
    lastManualNonceRef.current = nextConsumedNonce;
    if (enabled && allMetadataValid && tieGroups.length > 0) {
      attemptedKeyRef.current = packKey;
      const timer = window.setTimeout(() => {
        void runMatch();
      }, 150);
      return () => window.clearTimeout(timer);
    }
  }, [manualRefreshNonce, enabled, allMetadataValid, tieGroups.length, detectingDraftGrid, packKey, runMatch]);

  // One-shot recovery if initial startup attempt ran before MTGA gained focus/visibility.
  useEffect(() => {
    const { shouldTrigger, nextConsumedNonce } = consumeFocusRecoveryNonce({
      currentNonce: focusRecoveryNonce,
      lastConsumedNonce: lastFocusNonceRef.current,
      detectingDraftGrid,
      matchesCount: matches.length,
      tieGroupCount: tieGroups.length,
    });
    lastFocusNonceRef.current = nextConsumedNonce;
    if (!shouldTrigger || !enabled || !allMetadataValid) return;
    attemptedKeyRef.current = packKey;
    const timer = window.setTimeout(() => {
      void runMatch();
    }, 180);
    return () => window.clearTimeout(timer);
  }, [
    focusRecoveryNonce,
    detectingDraftGrid,
    matches.length,
    tieGroups.length,
    enabled,
    allMetadataValid,
    packKey,
    runMatch,
  ]);

  return { matches, hasMissingTemplates };
}
