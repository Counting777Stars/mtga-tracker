import { create } from "zustand";
import { isTauriRuntime, lookupCard } from "@/lib/tauri";
import { createMockDraftState, mergeHydratedCard } from "@/mock/mockData";
import type { CardMeta, DraftOverlayState } from "@/types/tracker";

let draftHydrationSeq = 0;

interface DraftStoreState {
  draftState: DraftOverlayState;
  hydrateMockCards: (preferredArtLang: "zh" | "en") => Promise<void>;
  resetMockDraft: () => void;
}

export const useDraftStore = create<DraftStoreState>((set, get) => ({
  draftState: createMockDraftState(),

  hydrateMockCards: async (preferredArtLang) => {
    if (!isTauriRuntime()) {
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
        batch.map((id) => lookupCard(id, preferredArtLang, true))
      );
      if (seq !== draftHydrationSeq) {
        return;
      }
      const fetchedMap = new Map<number, CardMeta>();
      for (const res of results) {
        if (res.status === "fulfilled") {
          fetchedMap.set(res.value.arenaId, res.value);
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

  resetMockDraft: () => set({ draftState: createMockDraftState() }),
}));
