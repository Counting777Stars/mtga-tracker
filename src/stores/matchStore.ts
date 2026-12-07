import { create } from "zustand";
import { isTauriRuntime, lookupCard, setManualOpenMana } from "@/lib/tauri";
import {
  createMockMatchState,
  filterTricksByOpenMana,
  mergeHydratedCard,
  MOCK_BOMB_THREATS,
  MOCK_LIMITED_TRICKS_POOL,
} from "@/mock/mockData";
import type {
  CardMeta,
  CombatTrickCandidate,
  ManaColor,
  MatchOverlayState,
} from "@/types/tracker";

let matchHydrationSeq = 0;

interface MatchStoreState {
  matchState: MatchOverlayState;
  tricksPool: CombatTrickCandidate[];
  hydrateMockCards: (preferredArtLang: "zh" | "en") => Promise<void>;
  resetMockMatch: () => void;
  simulateDraw: () => void;
  triggerBombAlert: () => void;
  dismissBombAlert: () => void;
  toggleManualColor: (color: ManaColor) => void;
  stepManualTotal: (delta: number) => void;
  resetAutoMana: () => void;
}

function syncManualOpenManaToBackend(state: MatchOverlayState["opponentOpenMana"]) {
  void setManualOpenMana({
    enabled: !state.isAutoMode,
    total: state.totalOpenMana,
    colors: state.availableColors,
  });
}

function applyFetchedCardsToMatch(
  cur: MatchOverlayState,
  pool: CombatTrickCandidate[],
  fetchedMap: Map<number, CardMeta>
): { matchState: MatchOverlayState; tricksPool: CombatTrickCandidate[] } {
  const patchCard = (card: CardMeta): CardMeta => {
    const fetched = fetchedMap.get(card.arenaId);
    return fetched ? mergeHydratedCard(card, fetched) : card;
  };

  const nextPool = pool.map((t) => ({ ...t, card: patchCard(t.card) }));

  return {
    tricksPool: nextPool,
    matchState: {
      ...cur,
      playerDeck: cur.playerDeck.map((e) => ({ ...e, card: patchCard(e.card) })),
      opponentPlayed: cur.opponentPlayed.map((e) => ({ ...e, card: patchCard(e.card) })),
      opponentHandSlots: cur.opponentHandSlots.map((slot) =>
        slot.revealedCard
          ? { ...slot, revealedCard: patchCard(slot.revealedCard) }
          : slot
      ),
      opponentThreats: cur.opponentThreats.map((th) => ({
        ...th,
        card: patchCard(th.card),
      })),
      limitedTricks: cur.limitedTricks.map((tr) => ({
        ...tr,
        card: patchCard(tr.card),
      })),
      recentBombAlert: cur.recentBombAlert
        ? {
            ...cur.recentBombAlert,
            card: patchCard(cur.recentBombAlert.card),
          }
        : null,
    },
  };
}

export const useMatchStore = create<MatchStoreState>((set, get) => ({
  matchState: createMockMatchState(),
  tricksPool: MOCK_LIMITED_TRICKS_POOL.map((t) => ({ ...t })),

  hydrateMockCards: async (preferredArtLang) => {
    if (!isTauriRuntime()) {
      return;
    }
    const seq = ++matchHydrationSeq;
    const { matchState, tricksPool } = get();
    const idSet = new Set<number>();
    for (const e of matchState.playerDeck) idSet.add(e.card.arenaId);
    for (const e of matchState.opponentPlayed) idSet.add(e.card.arenaId);
    for (const s of matchState.opponentHandSlots) {
      if (s.revealedCard) idSet.add(s.revealedCard.arenaId);
    }
    for (const th of matchState.opponentThreats) idSet.add(th.card.arenaId);
    for (const t of tricksPool) idSet.add(t.card.arenaId);
    if (matchState.recentBombAlert) {
      idSet.add(matchState.recentBombAlert.card.arenaId);
    }

    const ids = Array.from(idSet).filter((id) => id > 0);
    const batchSize = 4;
    for (let i = 0; i < ids.length; i += batchSize) {
      if (seq !== matchHydrationSeq) {
        return;
      }
      const batch = ids.slice(i, i + batchSize);
      const results = await Promise.allSettled(
        batch.map((id) => lookupCard(id, preferredArtLang, true))
      );
      if (seq !== matchHydrationSeq) {
        return;
      }
      const fetchedMap = new Map<number, CardMeta>();
      for (const res of results) {
        if (res.status === "fulfilled") {
          fetchedMap.set(res.value.arenaId, res.value);
        }
      }
      if (fetchedMap.size > 0) {
        set((state) => applyFetchedCardsToMatch(state.matchState, state.tricksPool, fetchedMap));
      }
    }
  },

  resetMockMatch: () => {
    const fresh = createMockMatchState();
    set({
      matchState: fresh,
      tricksPool: MOCK_LIMITED_TRICKS_POOL.map((t) => ({ ...t })),
    });
    syncManualOpenManaToBackend(fresh.opponentOpenMana);
  },

  simulateDraw: () => {
    const cur = get().matchState;
    const candidates = cur.playerDeck.filter((e) => e.remainingCount > 0);
    if (candidates.length === 0) {
      return;
    }
    const picked = candidates[Math.floor(Math.random() * candidates.length)];
    const nextLibrary = Math.max(0, cur.playerLibraryCount - 1);
    let nextLands = 0;
    const nextDeck = cur.playerDeck.map((entry) => {
      const nextRem =
        entry.card.arenaId === picked.card.arenaId
          ? Math.max(0, entry.remainingCount - 1)
          : entry.remainingCount;
      if (entry.card.types.includes("land")) {
        nextLands += nextRem;
      }
      return {
        ...entry,
        remainingCount: nextRem,
        drawProbability: nextLibrary > 0 ? Number((nextRem / nextLibrary).toFixed(3)) : 0,
        justChanged:
          entry.card.arenaId === picked.card.arenaId
            ? ("drawn" as const)
            : undefined,
      };
    });

    set({
      matchState: {
        ...cur,
        playerLibraryCount: nextLibrary,
        playerLandsRemaining: nextLands,
        playerDeck: nextDeck,
      },
    });
  },

  triggerBombAlert: () => {
    const cur = get().matchState;
    const baseNext =
      cur.recentBombAlert?.instanceId === MOCK_BOMB_THREATS[0].instanceId
        ? MOCK_BOMB_THREATS[1]
        : MOCK_BOMB_THREATS[0];
    const hydratedThreat = cur.opponentThreats.find(
      (th) => th.instanceId === baseNext.instanceId
    );
    set({
      matchState: {
        ...cur,
        recentBombAlert: hydratedThreat ? { ...hydratedThreat } : { ...baseNext },
      },
    });
  },

  dismissBombAlert: () => {
    set((s) => ({
      matchState: {
        ...s.matchState,
        recentBombAlert: null,
      },
    }));
  },

  toggleManualColor: (color) => {
    const cur = get().matchState;
    const pool = get().tricksPool;
    const prevMana = cur.opponentOpenMana;
    const currentCount = prevMana.availableColors[color] ?? 0;
    const nextColors: Record<ManaColor, number> = {
      ...prevMana.availableColors,
      [color]: currentCount > 0 ? 0 : 1,
    };
    const activeSum = (Object.values(nextColors) as number[]).reduce(
      (sum, v) => sum + v,
      0
    );
    const nextTotal =
      currentCount === 0
        ? Math.max(prevMana.totalOpenMana, activeSum)
        : prevMana.totalOpenMana;

    const nextOpenMana = {
      isAutoMode: false,
      totalOpenMana: nextTotal,
      availableColors: nextColors,
    };
    set({
      matchState: {
        ...cur,
        opponentOpenMana: nextOpenMana,
        limitedTricks: filterTricksByOpenMana(
          pool,
          nextOpenMana.totalOpenMana,
          nextOpenMana.availableColors
        ),
      },
    });
    syncManualOpenManaToBackend(nextOpenMana);
  },

  stepManualTotal: (delta) => {
    const cur = get().matchState;
    const pool = get().tricksPool;
    const prevMana = cur.opponentOpenMana;
    const nextTotal = Math.max(0, Math.min(12, prevMana.totalOpenMana + delta));
    const nextOpenMana = {
      isAutoMode: false,
      totalOpenMana: nextTotal,
      availableColors: prevMana.availableColors,
    };
    set({
      matchState: {
        ...cur,
        opponentOpenMana: nextOpenMana,
        limitedTricks: filterTricksByOpenMana(
          pool,
          nextOpenMana.totalOpenMana,
          nextOpenMana.availableColors
        ),
      },
    });
    syncManualOpenManaToBackend(nextOpenMana);
  },

  resetAutoMana: () => {
    const fresh = createMockMatchState();
    const pool = get().tricksPool;
    set((s) => ({
      matchState: {
        ...s.matchState,
        opponentOpenMana: fresh.opponentOpenMana,
        limitedTricks: filterTricksByOpenMana(
          pool,
          fresh.opponentOpenMana.totalOpenMana,
          fresh.opponentOpenMana.availableColors
        ),
      },
    }));
    syncManualOpenManaToBackend(fresh.opponentOpenMana);
  },
}));
