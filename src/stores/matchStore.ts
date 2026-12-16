import { create } from "zustand";
import i18n from "@/i18n";
import {
  adaptLiveSnapshotToOverlayState,
  DEFAULT_DECK_VIEW,
} from "@/lib/matchAdapter";
import {
  getMatchDeckView,
  isTauriRuntime,
  lookupCardsBatch,
  setManualOpenMana,
  setMatchDeckView,
} from "@/lib/tauri";
import {
  createMockMatchState,
  filterTricksByOpenMana,
  mergeHydratedCard,
  MOCK_BOMB_THREATS,
  MOCK_LIMITED_TRICKS_POOL,
} from "@/mock/mockData";
import { recordDevtoolsEvent } from "@/lib/devtoolsTelemetry";
import { applyBombDismissal, liveBombKey } from "@/lib/bombAlert";
import {
  cardHasLocalImage,
  dueImageRetryIds,
  imageRetryDelayMs,
  missingImageArenaIds,
} from "@/lib/cardImages";
import { scenarioArenaIds } from "@/mock/matchScenarios";
import { useSettingsStore } from "@/stores/settingsStore";
import type {
  CardLookupItem,
  CardMeta,
  CombatTrickCandidate,
  DeckSortKey,
  ManaColor,
  MatchDeckViewPrefs,
  MatchLiveSnapshot,
  MatchOverlayState,
} from "@/types/tracker";

export type MatchDataMode = "live" | "mock";

const CARD_LOOKUP_BATCH_LIMIT = 250;
const pendingCardIds = new Set<number>();
let cardRequestToken = 0;

// Issue #64：当前对局赛制键 → 17Lands 多赛制优先级提示；切换 Premier/Sealed 时刷新缓存评分。
let currentFormatKey: string | null = null;
let currentCardRatingKind: "premier" | "sealed" | null = null;

function ratingFormatKind(formatKey: string | null | undefined): "premier" | "sealed" | null {
  if (!formatKey || !formatKey.toLowerCase().startsWith("limited")) {
    return null;
  }
  return formatKey.toLowerCase().includes("sealed") ? "sealed" : "premier";
}

// Issue #57：图片已随 CardMeta 缓存但本地图缺失时，按退避重新入队（新对局/手动重试重置）。
// P2 优化：所有到期 arenaId 合并为一次批量 lookup，而不是每张卡各发一次 IPC。
const imageRetryAttempts = new Map<number, number>();
const imageRetryDueAt = new Map<number, number>();
let imageRetryTimer: number | null = null;
let lastImageMatchId: string | null = null;

function clearImageRetryState(arenaId: number) {
  imageRetryDueAt.delete(arenaId);
  imageRetryAttempts.delete(arenaId);
}

function clearAllImageRetries() {
  if (imageRetryTimer !== null && typeof window !== "undefined") {
    window.clearTimeout(imageRetryTimer);
  }
  imageRetryTimer = null;
  imageRetryDueAt.clear();
  imageRetryAttempts.clear();
}

function armImageRetryTimer() {
  if (typeof window === "undefined") {
    return;
  }
  if (imageRetryTimer !== null) {
    window.clearTimeout(imageRetryTimer);
    imageRetryTimer = null;
  }
  if (imageRetryDueAt.size === 0) {
    return;
  }
  let earliest = Number.POSITIVE_INFINITY;
  for (const dueAt of imageRetryDueAt.values()) {
    earliest = Math.min(earliest, dueAt);
  }
  imageRetryTimer = window.setTimeout(() => {
    imageRetryTimer = null;
    void flushImageRetries();
  }, Math.max(0, earliest - Date.now()));
}

async function flushImageRetries() {
  const dueIds = dueImageRetryIds(imageRetryDueAt, Date.now());
  for (const arenaId of dueIds) {
    imageRetryDueAt.delete(arenaId);
  }
  if (dueIds.length > 0) {
    await requestImageRetry(dueIds, false);
  }
  armImageRetryTimer();
}

function scheduleImageRetry(arenaId: number) {
  if (!isTauriRuntime() || typeof window === "undefined") {
    return;
  }
  if (imageRetryDueAt.has(arenaId)) {
    return;
  }
  const attempt = imageRetryAttempts.get(arenaId) ?? 0;
  const delay = imageRetryDelayMs(attempt);
  if (delay === null) {
    return;
  }
  imageRetryAttempts.set(arenaId, attempt + 1);
  imageRetryDueAt.set(arenaId, Date.now() + delay);
  armImageRetryTimer();
}

function scheduleMissingImageRetries(cardCache: Record<number, CardMeta>) {
  for (const arenaId of missingImageArenaIds(cardCache)) {
    scheduleImageRetry(arenaId);
  }
}

async function requestImageRetry(
  arenaIds: number[],
  manual: boolean
): Promise<number> {
  if (!isTauriRuntime() || arenaIds.length === 0) {
    return 0;
  }
  const lang = useSettingsStore.getState().preferredArtLang;
  try {
    const items = await lookupCardsBatch(
      arenaIds,
      lang,
      true,
      manual,
      currentFormatKey ?? undefined
    );
    if (items.length > 0) {
      useMatchStore.getState().hydrateCards(items);
    }
    return items.filter((item) => item.card !== null).length;
  } catch {
    return 0;
  }
}

interface MatchStoreState {
  /** 派生只读字段：4 个既有面板组件只读它（零 Props 改动）。 */
  matchState: MatchOverlayState;
  dataMode: MatchDataMode;
  deckView: MatchDeckViewPrefs;
  liveSnapshot: MatchLiveSnapshot | null;
  /** Phase A2：Mock 共享场景快照（与 liveSnapshot 隔离，「切回实时」不受污染）。 */
  mockSnapshot: MatchLiveSnapshot | null;
  mockState: MatchOverlayState;
  cardCache: Record<number, CardMeta>;
  /** 推荐牌组在大厅也需要参与卡牌语言刷新。 */
  limitedDeckCardIds: number[];
  tricksPool: CombatTrickCandidate[];
  applyMatchUpdate: (snapshot: MatchLiveSnapshot) => void;
  /** Phase A2：把标准 MatchLiveSnapshot（共享场景）走真实 adapt 链路渲染为 mock 状态。 */
  applyMockSnapshot: (snapshot: MatchLiveSnapshot) => void;
  hydrateCards: (items: CardLookupItem[]) => void;
  setDataMode: (mode: MatchDataMode) => void;
  setDeckSortKey: (sortKey: DeckSortKey) => void;
  toggleLandsLast: () => void;
  loadDeckView: () => Promise<void>;
  ensureCards: (arenaIds: number[]) => void;
  /** Issue #64：17Lands 评分同步 / 赛制切换后，按 set 重新回填 cardCache 评分。 */
  refreshRatingsForSet: (setCode: string) => Promise<void>;
  /** Issue #57：手动重试所有「已缓存但无本地图」的卡。返回成功拿到元数据的数量。 */
  retryMissingImages: () => Promise<number>;
  refreshCardsForLang: (preferredArtLang: "zh" | "en") => Promise<void>;
  hydrateMockCards: (preferredArtLang: "zh" | "en") => Promise<void>;
  resetMockMatch: () => void;
  simulateDraw: () => void;
  triggerBombAlert: () => void;
  dismissBombAlert: () => void;
  toggleManualColor: (color: ManaColor) => void;
  stepManualTotal: (delta: number) => void;
  resetAutoMana: () => void;
}

const translate = (
  key: string,
  options?: { defaultValue?: string; value?: number }
): string =>
  i18n.t(key, { defaultValue: options?.defaultValue, value: options?.value });

/** 当前牌库视图偏好；派生函数在所有 set 回调外读取，避免逐个调用点加参数。 */
let currentDeckView: MatchDeckViewPrefs = { ...DEFAULT_DECK_VIEW };

/** Phase 4A-2：live 炸弹提示被用户关闭后的 key（`arenaId:untilMs`）；新炸弹 key 不同会重新显示。 */
let dismissedBombKey: string | null = null;

/**
 * live 模式尚未收到任何快照时的空态（不回落 Mock，否则开机首帧会误显 30 张假牌）。
 * `inMatch: false` 会让 Overlay 只渲染「等待 MTGA 对局开始…」胶囊。
 */
const EMPTY_LIVE_SNAPSHOT: MatchLiveSnapshot = {
  inMatch: false,
  matchId: null,
  formatCategory: "unknown",
  formatKey: "unknown",
  setCode: null,
  gameNumber: 0,
  turnNumber: 0,
  onPlay: null,
  opponentName: "",
  playerLibraryCount: 0,
  playerLandsRemaining: 0,
  playerDeck: [],
  opponentPlayed: [],
  playerGraveyard: [],
  playerExile: [],
  opponentGraveyard: [],
  opponentExile: [],
  opponentHandCount: 0,
  opponentRevealedHandGrpIds: [],
  opponentOpenManaTotal: 0,
  opponentOpenManaLandGrpIds: [],
  opponentOpenManaColors: {},
  manualOpenMana: { enabled: false, total: 0, colors: {} },
  lastResult: "",
};

/** 唯一派生入口：live 一律走适配层（无快照时用空态），mock 模式直接用 mockState。 */
function deriveMatchState(
  dataMode: MatchDataMode,
  liveSnapshot: MatchLiveSnapshot | null,
  mockState: MatchOverlayState,
  cardCache: Record<number, CardMeta>
): MatchOverlayState {
  if (dataMode === "live") {
    const adapted = adaptLiveSnapshotToOverlayState(
      liveSnapshot ?? EMPTY_LIVE_SNAPSHOT,
      cardCache,
      translate,
      currentDeckView
    );
    return applyBombDismissal(
      adapted,
      "live",
      liveSnapshot,
      dismissedBombKey
    );
  }
  return mockState;
}

/**
 * 派生助手（Phase A2 / P1-1）：mock 模式下若存在共享场景快照 `mockSnapshot`，
 * 必须重新走真实 adapt 链路，而不是回落到 `mockState`（排序/卡图水合等偏好变化时）。
 */
function deriveWithMockSnapshot(state: {
  dataMode: MatchDataMode;
  liveSnapshot: MatchLiveSnapshot | null;
  mockSnapshot: MatchLiveSnapshot | null;
  mockState: MatchOverlayState;
  cardCache: Record<number, CardMeta>;
}): MatchOverlayState {
  if (state.dataMode === "mock" && state.mockSnapshot) {
    return adaptLiveSnapshotToOverlayState(
      state.mockSnapshot,
      state.cardCache,
      translate,
      currentDeckView
    );
  }
  return deriveMatchState(
    state.dataMode,
    state.liveSnapshot,
    state.mockState,
    state.cardCache
  );
}

function syncManualOpenManaToBackend(
  state: MatchOverlayState["opponentOpenMana"]
) {
  void setManualOpenMana({
    enabled: !state.isAutoMode,
    total: state.totalOpenMana,
    colors: state.availableColors,
  });
}

/** 用 cardCache 中已水合的卡牌刷新 mock 状态（保留 mock 的 limitedRating 等假数据）。 */
function patchMockStateWithCardCache(
  state: MatchOverlayState,
  pool: CombatTrickCandidate[],
  cardCache: Record<number, CardMeta>
): { mockState: MatchOverlayState; tricksPool: CombatTrickCandidate[] } {
  const patchCard = (card: CardMeta): CardMeta => {
    const cached = cardCache[card.arenaId];
    return cached ? mergeHydratedCard(card, cached) : card;
  };

  return {
    tricksPool: pool.map((trick) => ({ ...trick, card: patchCard(trick.card) })),
    mockState: {
      ...state,
      playerDeck: state.playerDeck.map((entry) => ({
        ...entry,
        card: patchCard(entry.card),
      })),
      opponentPlayed: state.opponentPlayed.map((entry) => ({
        ...entry,
        card: patchCard(entry.card),
      })),
      opponentHandSlots: state.opponentHandSlots.map((slot) =>
        slot.revealedCard
          ? { ...slot, revealedCard: patchCard(slot.revealedCard) }
          : slot
      ),
      opponentThreats: state.opponentThreats.map((threat) => ({
        ...threat,
        card: patchCard(threat.card),
      })),
      limitedTricks: state.limitedTricks.map((trick) => ({
        ...trick,
        card: patchCard(trick.card),
      })),
      recentBombAlert: state.recentBombAlert
        ? { ...state.recentBombAlert, card: patchCard(state.recentBombAlert.card) }
        : null,
    },
  };
}

function collectValidIds(arenaIds: number[]): number[] {
  const seen = new Set<number>();
  const result: number[] = [];
  for (const arenaId of arenaIds) {
    if (!Number.isFinite(arenaId) || arenaId <= 0 || seen.has(arenaId)) {
      continue;
    }
    seen.add(arenaId);
    result.push(arenaId);
  }
  return result;
}

function collectMockArenaIds(
  mockState: MatchOverlayState,
  tricksPool: CombatTrickCandidate[]
): number[] {
  const ids: number[] = [];
  for (const entry of mockState.playerDeck) ids.push(entry.card.arenaId);
  for (const entry of mockState.opponentPlayed) ids.push(entry.card.arenaId);
  for (const slot of mockState.opponentHandSlots) {
    if (slot.revealedCard) ids.push(slot.revealedCard.arenaId);
  }
  for (const threat of mockState.opponentThreats) ids.push(threat.card.arenaId);
  for (const trick of mockState.limitedTricks) ids.push(trick.card.arenaId);
  if (mockState.recentBombAlert) ids.push(mockState.recentBombAlert.card.arenaId);
  for (const trick of tricksPool) ids.push(trick.card.arenaId);
  return collectValidIds(ids);
}

/** 单帧快照里需要水合的 arenaId（含 Phase 4A-2 预测的威胁/互动/炸弹卡）。 */
export function collectSnapshotArenaIds(snapshot: MatchLiveSnapshot): number[] {
  const ids: number[] = [];
  for (const count of snapshot.playerDeck) ids.push(count.arenaId);
  // Issue #82 PR 82-2：回放面板需要己方手牌卡面；live 快照也可能携带该字段。
  for (const count of snapshot.playerHand ?? []) ids.push(count.arenaId);
  // Issue #87：回放信息区需要双方战场卡面。
  for (const count of snapshot.playerBattlefield ?? []) ids.push(count.arenaId);
  for (const count of snapshot.opponentBattlefield ?? []) ids.push(count.arenaId);
  for (const count of snapshot.opponentPlayed) ids.push(count.arenaId);
  for (const entry of snapshot.playerGraveyard) ids.push(entry.arenaId);
  for (const entry of snapshot.playerExile) ids.push(entry.arenaId);
  for (const entry of snapshot.opponentGraveyard) ids.push(entry.arenaId);
  for (const entry of snapshot.opponentExile) ids.push(entry.arenaId);
  ids.push(...snapshot.opponentRevealedHandGrpIds);
  ids.push(...snapshot.opponentOpenManaLandGrpIds);
  const prediction = snapshot.threatPrediction;
  if (prediction) {
    for (const item of prediction.items) ids.push(item.arenaId);
    if (prediction.bombAlert) ids.push(prediction.bombAlert.arenaId);
  }
  return collectValidIds(ids);
}

/** 当前对局「已见」的 arenaId：live 优先用最新快照，否则回退到 mock 数据。 */
function collectSeenArenaIds(state: MatchStoreState): number[] {
  const snapshot = state.dataMode === "live" ? state.liveSnapshot : null;
  if (snapshot) {
    return collectSnapshotArenaIds(snapshot);
  }
  return collectMockArenaIds(state.mockState, state.tricksPool);
}

async function loadCardsIntoStore(
  arenaIds: number[],
  preferredArtLang: "zh" | "en",
  token: number
): Promise<void> {
  for (
    let offset = 0;
    offset < arenaIds.length;
    offset += CARD_LOOKUP_BATCH_LIMIT
  ) {
    const batch = arenaIds.slice(offset, offset + CARD_LOOKUP_BATCH_LIMIT);
    for (const arenaId of batch) pendingCardIds.add(arenaId);
    try {
      const items = await lookupCardsBatch(
        batch,
        preferredArtLang,
        true,
        undefined,
        currentFormatKey ?? undefined
      );
      if (token !== cardRequestToken) {
        return;
      }
      useMatchStore.getState().hydrateCards(items);
    } catch {
      // 卡牌水合是装饰性增强：失败保持占位，下一次对局更新会自动重试。
    } finally {
      for (const arenaId of batch) pendingCardIds.delete(arenaId);
    }
  }
}

const initialMockState = createMockMatchState();

export const useMatchStore = create<MatchStoreState>((set, get) => ({
  matchState: deriveMatchState("live", null, initialMockState, {}),
  dataMode: "live",
  deckView: { ...DEFAULT_DECK_VIEW },
  liveSnapshot: null,
  mockSnapshot: null,
  mockState: initialMockState,
  cardCache: {},
  limitedDeckCardIds: [],
  tricksPool: MOCK_LIMITED_TRICKS_POOL.map((trick) => ({ ...trick })),

  applyMatchUpdate: (snapshot) => {
    // Issue #64：记录当前赛制键；Premier↔Sealed 切换时用新优先级重查已缓存卡评分。
    currentFormatKey = snapshot.formatKey || null;
    const nextKind = ratingFormatKind(snapshot.formatKey);
    if (
      snapshot.inMatch &&
      snapshot.setCode &&
      nextKind &&
      nextKind !== currentCardRatingKind
    ) {
      currentCardRatingKind = nextKind;
      const setCode = snapshot.setCode;
      queueMicrotask(() => {
        void get().refreshRatingsForSet(setCode);
      });
    }
    if (snapshot.inMatch && snapshot.matchId !== lastImageMatchId) {
      // 新对局：重置图片退避计数，并给仍缺图的已缓存卡一轮新机会（Issue #57）。
      lastImageMatchId = snapshot.matchId;
      clearAllImageRetries();
      scheduleMissingImageRetries(get().cardCache);
    }
    set((state) => {
      // 真实对局开始后自动回到 live，避免 Mock 控制台的模拟操作永久盖住真数据。
      const dataMode: MatchDataMode =
        state.dataMode === "mock" && snapshot.inMatch ? "live" : state.dataMode;
      return {
        dataMode,
        liveSnapshot: snapshot,
        matchState: deriveMatchState(
          dataMode,
          snapshot,
          state.mockState,
          state.cardCache
        ),
      };
    });
    recordDevtoolsEvent(
      "match",
      "apply_match_update",
      `turn=${snapshot.turnNumber} inMatch=${snapshot.inMatch}`
    );
  },

  applyMockSnapshot: (snapshot) => {
    set((state) => {
      const adapted = adaptLiveSnapshotToOverlayState(
        snapshot,
        state.cardCache,
        translate,
        currentDeckView
      );
      return {
        dataMode: "mock",
        mockSnapshot: snapshot,
        mockState: adapted,
        matchState: adapted,
      };
    });
    get().ensureCards(scenarioArenaIds(snapshot));
    recordDevtoolsEvent(
      "match",
      "apply_mock_snapshot",
      `turn=${snapshot.turnNumber} opponentPlayed=${snapshot.opponentPlayed.length}`
    );
  },

  hydrateCards: (items) => {
    if (!items.some((item) => item.card !== null)) {
      return;
    }
    set((state) => {
      const cardCache: Record<number, CardMeta> = { ...state.cardCache };
      for (const item of items) {
        if (item.card === null) {
          continue;
        }
        const previous = state.cardCache[item.arenaId];
        cardCache[item.arenaId] = {
          ...item.card,
          // 后端补图批次可能不带 limitedRating，保留已缓存评分，避免被冲掉。
          limitedRating: item.card.limitedRating ?? previous?.limitedRating,
        };
      }
      const patched = patchMockStateWithCardCache(
        state.mockState,
        state.tricksPool,
        cardCache
      );
      const matchState =
        state.dataMode === "mock" && state.mockSnapshot
          ? adaptLiveSnapshotToOverlayState(
              state.mockSnapshot,
              cardCache,
              translate,
              currentDeckView
            )
          : deriveMatchState(
              state.dataMode,
              state.liveSnapshot,
              patched.mockState,
              cardCache
            );
      return {
        cardCache,
        mockState: patched.mockState,
        tricksPool: patched.tricksPool,
        matchState,
      };
    });
    for (const item of items) {
      if (!item.card) {
        continue;
      }
      if (cardHasLocalImage(item.card)) {
        clearImageRetryState(item.arenaId);
      } else if (get().dataMode !== "mock") {
        scheduleImageRetry(item.arenaId);
      }
    }
  },

  setDataMode: (mode) => {
    set((state) => ({
      dataMode: mode,
      // 切回 live 时立即用最新 liveSnapshot 重算，真实数据不清空。
      matchState: deriveMatchState(
        mode,
        state.liveSnapshot,
        state.mockState,
        state.cardCache
      ),
    }));
  },

  setDeckSortKey: (sortKey) => {
    const deckView: MatchDeckViewPrefs = { ...get().deckView, sortKey };
    currentDeckView = deckView;
    set((state) => ({
      deckView,
      matchState: deriveWithMockSnapshot(state),
    }));
    if (isTauriRuntime()) {
      void setMatchDeckView(deckView);
    }
  },

  toggleLandsLast: () => {
    const deckView: MatchDeckViewPrefs = {
      ...get().deckView,
      landsLast: !get().deckView.landsLast,
    };
    currentDeckView = deckView;
    set((state) => ({
      deckView,
      matchState: deriveWithMockSnapshot(state),
    }));
    if (isTauriRuntime()) {
      void setMatchDeckView(deckView);
    }
  },

  loadDeckView: async () => {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      const deckView = await getMatchDeckView();
      currentDeckView = deckView;
      set((state) => ({
        deckView,
        matchState: deriveWithMockSnapshot(state),
      }));
    } catch {
      // 非 Tauri 或后端暂不可用时保持默认排序。
    }
  },

  ensureCards: (arenaIds) => {
    if (!isTauriRuntime()) {
      return;
    }
    const { cardCache } = get();
    const missing = collectValidIds(arenaIds).filter(
      (arenaId) =>
        cardCache[arenaId] === undefined && !pendingCardIds.has(arenaId)
    );
    if (missing.length === 0) {
      return;
    }
    void loadCardsIntoStore(
      missing,
      useSettingsStore.getState().preferredArtLang,
      cardRequestToken
    );
  },

  retryMissingImages: async () => {
    const ids = missingImageArenaIds(get().cardCache);
    if (ids.length === 0 || !isTauriRuntime()) {
      return 0;
    }
    // 手动重试：清空退避计数/定时器，Rust 侧同时清理短 TTL 负缓存。
    clearAllImageRetries();
    let hydrated = 0;
    for (
      let offset = 0;
      offset < ids.length;
      offset += CARD_LOOKUP_BATCH_LIMIT
    ) {
      hydrated += await requestImageRetry(
        ids.slice(offset, offset + CARD_LOOKUP_BATCH_LIMIT),
        true
      );
    }
    recordDevtoolsEvent(
      "ipc",
      "retry_missing_images",
      `requested=${ids.length} hydrated=${hydrated}`
    );
    return hydrated;
  },

  refreshRatingsForSet: async (setCode) => {
    const normalized = setCode.trim().toUpperCase();
    if (!normalized || !isTauriRuntime()) {
      return;
    }
    const ids = Object.values(get().cardCache)
      .filter((card) => card.setCode.trim().toUpperCase() === normalized)
      .map((card) => card.arenaId);
    if (ids.length === 0) {
      return;
    }
    const lang = useSettingsStore.getState().preferredArtLang;
    for (
      let offset = 0;
      offset < ids.length;
      offset += CARD_LOOKUP_BATCH_LIMIT
    ) {
      const batch = ids.slice(offset, offset + CARD_LOOKUP_BATCH_LIMIT);
      try {
        const items = await lookupCardsBatch(
          batch,
          lang,
          false,
          false,
          currentFormatKey ?? undefined
        );
        if (items.length > 0) {
          get().hydrateCards(items);
        }
      } catch {
        // 评分刷新是装饰性增强：失败保留旧评分，下次同步/对局再试。
      }
    }
    recordDevtoolsEvent("ipc", "refresh_ratings_for_set", `${normalized} ids=${ids.length}`);
  },

  refreshCardsForLang: async (preferredArtLang) => {
    if (!isTauriRuntime()) {
      return;
    }
    const state = get();
    const arenaIds = collectValidIds([...collectSeenArenaIds(state), ...state.limitedDeckCardIds]);
    if (arenaIds.length === 0) {
      return;
    }
    // 令牌递增：切语言后旧语言批次的返回结果直接丢弃。
    cardRequestToken += 1;
    await loadCardsIntoStore(
      arenaIds,
      preferredArtLang,
      cardRequestToken
    );
  },

  hydrateMockCards: async (_preferredArtLang) => {
    // 保留原入口，内部统一走 ensureCards（实际语言取 settingsStore）。
    get().ensureCards(
      collectMockArenaIds(get().mockState, get().tricksPool)
    );
  },

  resetMockMatch: () => {
    const fresh = createMockMatchState();
    const patched = patchMockStateWithCardCache(
      fresh,
      MOCK_LIMITED_TRICKS_POOL.map((trick) => ({ ...trick })),
      get().cardCache
    );
    set((state) => ({
      dataMode: "mock",
      mockSnapshot: null,
      mockState: patched.mockState,
      tricksPool: patched.tricksPool,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        patched.mockState,
        state.cardCache
      ),
    }));
    syncManualOpenManaToBackend(patched.mockState.opponentOpenMana);
  },

  simulateDraw: () => {
    const current = get().mockState;
    const candidates = current.playerDeck.filter(
      (entry) => entry.remainingCount > 0
    );
    if (candidates.length === 0) {
      return;
    }
    const picked =
      candidates[Math.floor(Math.random() * candidates.length)];
    const nextLibrary = Math.max(0, current.playerLibraryCount - 1);
    let nextLands = 0;
    const nextDeck = current.playerDeck.map((entry) => {
      const nextRemaining =
        entry.card.arenaId === picked.card.arenaId
          ? Math.max(0, entry.remainingCount - 1)
          : entry.remainingCount;
      if (entry.card.types.includes("land")) {
        nextLands += nextRemaining;
      }
      return {
        ...entry,
        remainingCount: nextRemaining,
        drawProbability:
          nextLibrary > 0
            ? Number((nextRemaining / nextLibrary).toFixed(3))
            : 0,
        justChanged:
          entry.card.arenaId === picked.card.arenaId
            ? ("drawn" as const)
            : undefined,
      };
    });
    const nextMockState: MatchOverlayState = {
      ...current,
      playerLibraryCount: nextLibrary,
      playerLandsRemaining: nextLands,
      playerDeck: nextDeck,
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
  },

  triggerBombAlert: () => {
    const current = get().mockState;
    const baseNext =
      current.recentBombAlert?.instanceId === MOCK_BOMB_THREATS[0].instanceId
        ? MOCK_BOMB_THREATS[1]
        : MOCK_BOMB_THREATS[0];
    const hydratedThreat = current.opponentThreats.find(
      (threat) => threat.instanceId === baseNext.instanceId
    );
    const nextMockState: MatchOverlayState = {
      ...current,
      recentBombAlert: hydratedThreat
        ? { ...hydratedThreat }
        : { ...baseNext },
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
  },

  dismissBombAlert: () => {
    // Phase 4A-2：live 模式的炸弹提示由后端 `bombAlert` 窗口期控制；这里只记录
    // 「本窗口已关闭」并重算派生态，绝不能切换 dataMode（否则会把实时悬浮窗打回 Mock）。
    if (get().dataMode === "live") {
      dismissedBombKey = liveBombKey(get().liveSnapshot);
      set((state) => ({
        matchState: deriveMatchState(
          "live",
          state.liveSnapshot,
          state.mockState,
          state.cardCache
        ),
      }));
      return;
    }
    const current = get().mockState;
    const nextMockState: MatchOverlayState = {
      ...current,
      recentBombAlert: null,
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
  },

  toggleManualColor: (color) => {
    const current = get().mockState;
    const pool = get().tricksPool;
    const previousMana = current.opponentOpenMana;
    const currentCount = previousMana.availableColors[color] ?? 0;
    const nextColors: Record<ManaColor, number> = {
      ...previousMana.availableColors,
      [color]: currentCount > 0 ? 0 : 1,
    };
    const activeSum = (Object.values(nextColors) as number[]).reduce(
      (sum, value) => sum + value,
      0
    );
    const nextTotal =
      currentCount === 0
        ? Math.max(previousMana.totalOpenMana, activeSum)
        : previousMana.totalOpenMana;
    const nextOpenMana: MatchOverlayState["opponentOpenMana"] = {
      isAutoMode: false,
      totalOpenMana: nextTotal,
      availableColors: nextColors,
    };
    const nextMockState: MatchOverlayState = {
      ...current,
      opponentOpenMana: nextOpenMana,
      limitedTricks: filterTricksByOpenMana(
        pool,
        nextOpenMana.totalOpenMana,
        nextOpenMana.availableColors
      ),
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
    syncManualOpenManaToBackend(nextOpenMana);
  },

  stepManualTotal: (delta) => {
    const current = get().mockState;
    const pool = get().tricksPool;
    const previousMana = current.opponentOpenMana;
    const nextTotal = Math.max(
      0,
      Math.min(12, previousMana.totalOpenMana + delta)
    );
    const nextOpenMana: MatchOverlayState["opponentOpenMana"] = {
      isAutoMode: false,
      totalOpenMana: nextTotal,
      availableColors: previousMana.availableColors,
    };
    const nextMockState: MatchOverlayState = {
      ...current,
      opponentOpenMana: nextOpenMana,
      limitedTricks: filterTricksByOpenMana(
        pool,
        nextOpenMana.totalOpenMana,
        nextOpenMana.availableColors
      ),
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
    syncManualOpenManaToBackend(nextOpenMana);
  },

  resetAutoMana: () => {
    const fresh = createMockMatchState();
    const current = get().mockState;
    const pool = get().tricksPool;
    const nextMockState: MatchOverlayState = {
      ...current,
      opponentOpenMana: fresh.opponentOpenMana,
      limitedTricks: filterTricksByOpenMana(
        pool,
        fresh.opponentOpenMana.totalOpenMana,
        fresh.opponentOpenMana.availableColors
      ),
    };
    set((state) => ({
      dataMode: "mock",
      mockState: nextMockState,
      matchState: deriveMatchState(
        "mock",
        state.liveSnapshot,
        nextMockState,
        state.cardCache
      ),
    }));
    syncManualOpenManaToBackend(fresh.opponentOpenMana);
  },
}));

// 界面语言只影响 formatLabel 这类 UI 文案：语言切换后重算派生字段，但不触发任何卡图请求。
i18n.on("languageChanged", () => {
  const state = useMatchStore.getState();
  useMatchStore.setState({
    matchState: deriveMatchState(
      state.dataMode,
      state.liveSnapshot,
      state.mockState,
      state.cardCache
    ),
  });
});
