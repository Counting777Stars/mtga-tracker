import { sortPackCardsMtgaOrder, type VisualSlotMatch } from "@/lib/draftPackOrder";
import { hasPackScores } from "@/lib/draftScore";
import { create } from "zustand";
import { patchDraftCards } from "@/lib/cardImages";
import { isTauriRuntime, lookupCardsBatch } from "@/lib/tauri";
import { createMockDraftState, mergeHydratedCard } from "@/mock/mockData";
import type {
  CardLookupItem,
  CardMeta,
  DeckCardEntry,
  DraftLiveSnapshot,
  DraftOverlayState,
  ManaColor,
} from "@/types/tracker";

let draftHydrationSeq = 0;
let liveHydrationSeq = 0;
const WUBRG: ManaColor[] = ["W", "U", "B", "R", "G"];

interface DraftStoreState {
  draftState: DraftOverlayState;
  dataMode: "mock" | "live";
  liveSnapshot: DraftLiveSnapshot | null;
  visualSlotMatches: VisualSlotMatch[];
  visualMatchMissingTemplates: boolean;
  setVisualSlotMatches: (
    matches: VisualSlotMatch[],
    hasMissingTemplates?: boolean
  ) => void;
  hydrateMockCards: (preferredArtLang: "zh" | "en") => Promise<void>;
  hydrateCards: (items: CardLookupItem[]) => void;
  refreshCardsForLang: (preferredArtLang: "zh" | "en", retryMissing?: boolean) => Promise<void>;
  applyLiveSnapshot: (
    snapshot: DraftLiveSnapshot,
    preferredArtLang: "zh" | "en"
  ) => Promise<void>;
  clearLiveDraft: () => void;
  resetMockDraft: () => void;
}

function emptyColorCounts(): Record<ManaColor, number> {
  return { W: 0, U: 0, B: 0, R: 0, G: 0, C: 0 };
}

export function draftTypeToFormatKey(draftType: string): string {
  const key = draftType.toLowerCase().replace(/[^a-z0-9]/g, "");
  if (key.includes("tradsealed") || key.includes("traditionalsealed")) {
    return "limited.trad_sealed";
  }
  if (key.includes("sealed")) {
    return "limited.sealed";
  }
  if (key.includes("quick") || key.includes("botdraft")) {
    return "limited.quick_draft";
  }
  if (key.includes("picktwo")) {
    return "limited.pick_two_draft";
  }
  if (key.includes("trad")) {
    return "limited.trad_draft";
  }
  return "limited.premier_draft";
}

function placeholderCard(arenaId: number, setCode: string): CardMeta {
  return {
    arenaId,
    setCode,
    nameEn: `#${arenaId}`,
    nameZh: null,
    manaCost: "",
    cmc: 0,
    colors: [],
    types: [],
    typeLineZh: null,
    rarity: "common",
    orderMythic: 4,
    orderColor: 0,
    enText: "",
    zhText: "",
    isDfc: false,
    backZhName: null,
    backZhText: null,
    localArtCropPath: null,
    localFrontImgPath: null,
    localBackImgPath: null,
    frontImgLang: "en",
  };
}

export const useDraftStore = create<DraftStoreState>((set, get) => ({
  draftState: createMockDraftState(),
  dataMode: "mock",
  liveSnapshot: null,
  visualSlotMatches: [],
  visualMatchMissingTemplates: false,
  setVisualSlotMatches: (visualSlotMatches, hasMissingTemplates = false) =>
    set({ visualSlotMatches, visualMatchMissingTemplates: hasMissingTemplates }),

  hydrateMockCards: async (preferredArtLang) => {
    if (!isTauriRuntime() || get().dataMode !== "mock") {
      return;
    }
    const seq = ++draftHydrationSeq;
    const cur = get().draftState;
    const idSet = new Set<number>();
    for (const c of cur.packCandidates) idSet.add(c.card.arenaId);
    for (const p of cur.pickedCards) idSet.add(p.card.arenaId);

    const ids = Array.from(idSet).filter((id) => id > 0);
    const batchSize = 4;
    for (let i = 0; i < ids.length; i += batchSize) {
      if (seq !== draftHydrationSeq) {
        return;
      }
      const batch = ids.slice(i, i + batchSize);
      const results = await Promise.allSettled(
        batch.map((id) => lookupCardsBatch([id], preferredArtLang, true))
      );
      if (seq !== draftHydrationSeq) {
        return;
      }
      const fetchedMap = new Map<number, CardMeta>();
      for (const res of results) {
        if (res.status === "fulfilled") {
          for (const item of res.value) {
            if (item.card) fetchedMap.set(item.arenaId, item.card);
          }
        }
      }
      if (fetchedMap.size > 0) {
        set((state) => {
          const patchCard = (card: CardMeta): CardMeta => {
            const fetched = fetchedMap.get(card.arenaId);
            return fetched ? mergeHydratedCard(card, fetched) : card;
          };
          return {
            draftState: {
              ...state.draftState,
              packCandidates: state.draftState.packCandidates.map((cand) => ({
                ...cand,
                card: patchCard(cand.card),
              })),
              pickedCards: state.draftState.pickedCards.map((entry) => ({
                ...entry,
                card: patchCard(entry.card),
              })),
            },
          };
        });
      }
    }
  },

  hydrateCards: (items) =>
    set((state) => {
      const next = patchDraftCards(state.draftState, items, mergeHydratedCard);
      return next ? { draftState: next } : state;
    }),

  refreshCardsForLang: async (preferredArtLang, retryMissing = false) => {
    const { dataMode, draftState, liveSnapshot, hydrateCards } = get();
    if (!isTauriRuntime() || dataMode !== "live" || !draftState.inDraft) return;
    const cards = [...draftState.packCandidates.map((c) => c.card), ...draftState.pickedCards.map((e) => e.card)];
    const ids = Array.from(new Set(cards.filter((c) => c.arenaId > 0 && (!retryMissing || !c.localFrontImgPath || !c.localArtCropPath || (c.isDfc && !c.localBackImgPath))).map((c) => c.arenaId)));
    if (ids.length === 0) return;
    const seq = liveHydrationSeq;
    try {
      const formatKey = liveSnapshot ? draftTypeToFormatKey(liveSnapshot.draftType) : undefined;
      const items = await lookupCardsBatch(ids, preferredArtLang, true, retryMissing, formatKey);
      if (seq === liveHydrationSeq) hydrateCards(items);
    } catch { /* keep existing cards */ }
  },

  applyLiveSnapshot: async (snapshot, preferredArtLang) => {
    const seq = ++liveHydrationSeq;
    const arenaIds = new Set<number>();
    for (const candidate of snapshot.packCandidates) arenaIds.add(candidate.arenaId);
    for (const entry of snapshot.pickedPool) arenaIds.add(entry.arenaId);
    const ids = Array.from(arenaIds).filter((id) => id > 0);

    const cards = new Map<number, CardMeta>();
    const formatKey = draftTypeToFormatKey(snapshot.draftType);
    const candidateSource: "cloud" | "local" = hasPackScores(snapshot) ? "cloud" : "local";
    if (isTauriRuntime() && ids.length > 0) {
      try {
        const items = await lookupCardsBatch(ids, preferredArtLang, true, false, formatKey);
        if (seq !== liveHydrationSeq) return;
        for (const item of items) {
          if (item.card) cards.set(item.arenaId, item.card);
        }
      } catch {
        // Keep placeholders; the overlay must still preserve 1:1 pack slots.
      }
    }
    if (seq !== liveHydrationSeq) return;

    const cardFor = (arenaId: number): CardMeta =>
      cards.get(arenaId) ?? placeholderCard(arenaId, snapshot.setCode);

    const packCandidates = snapshot.packCandidates.map((candidate) => ({
      card: cardFor(candidate.arenaId),
      gridIndex: candidate.rank - 1,
      rank: candidate.rank,
      score: candidate.score,
      synergyDelta: 0,
      source: candidateSource,
      reasons: candidate.reasons.map((reason) => reason.key),
      reasonDetails: candidate.reasons,
    }));

    const pickedCards: DeckCardEntry[] = [];
    for (const entry of snapshot.pickedPool) {
      const card = cardFor(entry.arenaId);
      for (let i = 0; i < entry.count; i += 1) {
        pickedCards.push({
          card,
          initialCount: 1,
          remainingCount: 1,
          drawProbability: 0,
        });
      }
    }
    const colorCounts = emptyColorCounts();
    for (const entry of pickedCards) {
      for (const color of entry.card.colors) {
        if (color === "C") colorCounts.C += 1;
        else if (WUBRG.includes(color)) colorCounts[color] += 1;
      }
    }

    const prev = get();
    const nextDraftId = snapshot.draftId ?? null;
    const prevOrderedIds = sortPackCardsMtgaOrder(prev.draftState.packCandidates).map((c) => c.card.arenaId);
    const nextOrderedIds = sortPackCardsMtgaOrder(packCandidates).map((c) => c.card.arenaId);
    const sameOrderedPack =
      prev.dataMode === "live" &&
      prev.draftState.draftId === nextDraftId &&
      prev.draftState.packNumber === snapshot.packNumber &&
      prev.draftState.pickNumber === snapshot.pickNumber &&
      prevOrderedIds.length === nextOrderedIds.length &&
      prevOrderedIds.every((id, idx) => id === nextOrderedIds[idx]);

    set({
      dataMode: "live",
      liveSnapshot: snapshot,
      visualSlotMatches: sameOrderedPack ? prev.visualSlotMatches : [],
      visualMatchMissingTemplates: sameOrderedPack
        ? prev.visualMatchMissingTemplates
        : false,
      draftState: {
        inDraft: snapshot.active || snapshot.completed,
        draftId: nextDraftId,
        setCode: snapshot.setCode,
        packNumber: snapshot.packNumber,
        pickNumber: snapshot.pickNumber,
        packCandidates,
        pickedCards,
        colorCounts,
      },
    });
  },

  clearLiveDraft: () => {
    liveHydrationSeq += 1;
    set({
      dataMode: "mock",
      liveSnapshot: null,
      visualSlotMatches: [],
      visualMatchMissingTemplates: false,
      draftState: createMockDraftState(),
    });
  },

  resetMockDraft: () =>
    set({
      dataMode: "mock",
      liveSnapshot: null,
      visualSlotMatches: [],
      visualMatchMissingTemplates: false,
      draftState: createMockDraftState(),
    }),
}));
