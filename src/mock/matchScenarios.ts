import type {
  MatchLiveCardCount,
  MatchLiveSnapshot,
  ThreatPredictionItem,
  ThreatPredictionSnapshot,
} from "@/types/tracker";

/**
 * Phase A2：调试台共享对局场景库（Dashboard 与 Overlay 双端 import 同一模块）。
 *
 * 约束（Issue #28 Mutual Go）：
 * - 产出**标准 `MatchLiveSnapshot`**（与 Rust 后端同构），通过真实
 *   `applyMatchUpdate` → `adaptLiveSnapshotToOverlayState` → `sortDeckEntries` /
 *   `mergeOpponentCards` 链路渲染，不直接伪造 `MatchOverlayState`；
 * - 卡牌 arenaId 使用真实 arena id（ANB 等），需由 `ensureCards` 从卡库水合；
 * - 仅开发者模式使用，纯内存、不落盘。
 */

export interface MatchScenario {
  id: string;
  labelKey: string;
}

/** 卡牌（真实 arena id）。 */
const CARD = {
  sanctuaryCat: 75458,
  loxodon: 75455,
  hallowedPriest: 75450,
  charmedStray: 75446,
  angelOfVitality: 75442,
  plains: 75556,
  mountain: 75555,
} as const;

function count(arenaId: number, initialCount: number, remainingCount?: number): MatchLiveCardCount {
  return {
    arenaId,
    initialCount,
    remainingCount: remainingCount ?? initialCount,
    drawProbability: 0,
  };
}

const BASE_PLAYER_DECK: MatchLiveCardCount[] = [
  count(CARD.sanctuaryCat, 2),
  count(CARD.angelOfVitality, 1),
  count(CARD.hallowedPriest, 2),
  count(CARD.charmedStray, 2),
  count(CARD.plains, 10),
  count(CARD.mountain, 7),
];

function buildSnapshot(overrides: Partial<MatchLiveSnapshot>): MatchLiveSnapshot {
  return {
    inMatch: true,
    matchId: "mock-devtools",
    formatCategory: "limited",
    formatKey: "limited.premier",
    setCode: "ANB",
    gameNumber: 1,
    turnNumber: 5,
    onPlay: true,
    opponentName: "Mock Opponent",
    playerLibraryCount: 24,
    playerLandsRemaining: 17,
    playerDeck: BASE_PLAYER_DECK.map((entry) => ({ ...entry })),
    opponentPlayed: [],
    playerGraveyard: [],
    playerExile: [],
    opponentGraveyard: [],
    opponentExile: [],
    opponentHandCount: 4,
    opponentRevealedHandGrpIds: [],
    opponentOpenManaTotal: 0,
    opponentOpenManaLandGrpIds: [],
    opponentOpenManaColors: {},
    manualOpenMana: { enabled: false, total: 0, colors: {} },
    lastResult: "",
    ...overrides,
  };
}

/** Phase 4A-2：调试台 Mock 预测信封（真实 arenaId + i18n key，无网络/无评分库）。 */
function mockPrediction(
  items: ThreatPredictionItem[],
  bomb?: ThreatPredictionItem
): ThreatPredictionSnapshot {
  const now = Date.now();
  return {
    schemaVersion: 1,
    generatedAtMs: now,
    ratingsSource: "local_heuristic",
    items,
    archetypeCandidates: [],
    ...(bomb ? { bombAlert: bomb, bombAlertUntilMs: now + 60_000 } : {}),
  };
}

function mockThreat(
  arenaId: number,
  zone: "battlefield" | "revealed_hand",
  score: number,
  tier: "S" | "A" | "B",
  power: number,
  toughness: number,
  count: number
): ThreatPredictionItem {
  return {
    kind: "threat",
    arenaId,
    score,
    tier,
    timing: "now",
    sourceKind: "limited_set",
    zone,
    instanceId: arenaId,
    isTapped: false,
    count,
    power,
    toughness,
    reasons: [
      { key: "overlay.threatReasons.bigStats", value: power + toughness },
      { key: "overlay.threatReasons.rarityRare" },
    ],
  };
}

/** Phase 4B-3：构筑/争锋 Mock 预测信封（原型候选 + 现有/未见威胁 + BO3 备牌）。 */
function mockConstructedPrediction(sideboard: boolean): ThreatPredictionSnapshot {
  const now = Date.now();
  return {
    schemaVersion: 1,
    generatedAtMs: now,
    ratingsSource: "meta_snapshot",
    metaFormatKey: "standard",
    selectedArchetypeId: "azorius_aggro",
    selectedArchetypeLocked: false,
    archetypeCandidates: [
      { id: "azorius_aggro", name: "Azorius Aggro", metaShare: 0.22, confidence: 0.62 },
      { id: "dimir_control", name: "Dimir Control", metaShare: 0.18, confidence: 0.24 },
      { id: "mono_red", name: "Mono-Red", metaShare: 0.15, confidence: 0.14 },
    ],
    items: [
      {
        ...mockThreat(CARD.charmedStray, "battlefield", 68, "B", 1, 1, 1),
        sourceKind: "constructed_meta",
        inclusionRate: 0.72,
        reasons: [{ key: "overlay.threatReasons.metaInclusion", value: 72 }],
      },
      {
        kind: "threat",
        arenaId: CARD.loxodon,
        score: 62,
        tier: "B",
        timing: "next_turn",
        sourceKind: "constructed_meta",
        power: 3,
        toughness: 3,
        inclusionRate: 0.48,
        reasons: [{ key: "overlay.threatReasons.metaInclusion", value: 48 }],
      },
      {
        kind: "trick",
        arenaId: CARD.hallowedPriest,
        score: 55,
        tier: "B",
        timing: "open_mana",
        sourceKind: "constructed_meta",
        inclusionRate: 0.31,
        isSideboard: sideboard,
        reasons: [
          { key: "overlay.threatReasons.metaInclusion", value: 31 },
          { key: "overlay.threatReasons.flash" },
        ],
      },
    ],
  };
}

const EMPTY_SNAPSHOT: MatchLiveSnapshot = {  ...buildSnapshot({}),
  inMatch: false,
  matchId: null,
  turnNumber: 0,
  onPlay: null,
  opponentName: "",
  playerLibraryCount: 0,
  playerLandsRemaining: 0,
  playerDeck: [],
  opponentHandCount: 0,
};

/** 场景定义顺序即「步进器」顺序。 */
export const MATCH_SCENARIOS: MatchScenario[] = [
  { id: "standard_start", labelKey: "devtools.scenarios.standardStart" },
  { id: "standard_draw", labelKey: "devtools.scenarios.standardDraw" },
  {
    id: "standard_opponent_play",
    labelKey: "devtools.scenarios.standardOpponentPlay",
  },
  { id: "standard_turn", labelKey: "devtools.scenarios.standardTurn" },
  {
    id: "sacred_cat_bounce",
    labelKey: "devtools.scenarios.sacredCatBounce",
  },
  {
    id: "sacred_cat_after_play",
    labelKey: "devtools.scenarios.sacredCatAfterPlay",
  },
  { id: "two_copies", labelKey: "devtools.scenarios.twoCopies" },
  { id: "empty_state", labelKey: "devtools.scenarios.emptyState" },
  {
    id: "constructed_meta",
    labelKey: "devtools.scenarios.constructedMeta",
  },
  {
    id: "constructed_sideboard",
    labelKey: "devtools.scenarios.constructedSideboard",
  },
  { id: "brawl_staples", labelKey: "devtools.scenarios.brawlStaples" },
];

const SCENARIO_INDEX = new Map(MATCH_SCENARIOS.map((item) => [item.id, item]));

export function isMatchScenario(id: string): boolean {
  return SCENARIO_INDEX.has(id);
}

export function scenarioLabelKey(id: string): string | null {
  return SCENARIO_INDEX.get(id)?.labelKey ?? null;
}

/** 按场景 ID 生成标准 `MatchLiveSnapshot`（未知 ID 返回 null）。 */
export function buildScenarioSnapshot(id: string): MatchLiveSnapshot | null {
  switch (id) {
    case "standard_start":
      return buildSnapshot({});
    case "standard_draw":
      return buildSnapshot({
        playerLibraryCount: 23,
        playerLandsRemaining: 16,
        playerDeck: BASE_PLAYER_DECK.map((entry) =>
          entry.arenaId === CARD.plains
            ? { ...entry, remainingCount: 9 }
            : { ...entry }
        ),
      });
    case "standard_opponent_play":
      return buildSnapshot({
        playerLibraryCount: 23,
        opponentPlayed: [count(CARD.charmedStray, 1)],
        opponentHandCount: 3,
        opponentOpenManaTotal: 1,
        opponentOpenManaLandGrpIds: [CARD.plains],
        opponentOpenManaColors: { W: 1 },
        threatPrediction: mockPrediction([
          mockThreat(CARD.charmedStray, "battlefield", 56, "B", 1, 1, 1),
        ]),
      });
    case "standard_turn":
      return buildSnapshot({
        turnNumber: 6,
        opponentPlayed: [count(CARD.charmedStray, 1), count(CARD.hallowedPriest, 1)],
        opponentHandCount: 3,
        opponentOpenManaTotal: 2,
        opponentOpenManaLandGrpIds: [CARD.plains],
        opponentOpenManaColors: { W: 2 },
        threatPrediction: mockPrediction(
          [
            mockThreat(CARD.charmedStray, "battlefield", 56, "B", 1, 1, 1),
            mockThreat(CARD.hallowedPriest, "battlefield", 78, "A", 2, 2, 1),
          ],
          mockThreat(CARD.hallowedPriest, "battlefield", 78, "A", 2, 2, 1)
        ),
      });
    case "sacred_cat_bounce":
      // 圣堂猫回手：played 1 + 已亮手牌 1，前端合并应为 ×1（FIX-OPP-COUNT 口径）。
      return buildSnapshot({
        turnNumber: 3,
        opponentPlayed: [count(CARD.sanctuaryCat, 1)],
        opponentRevealedHandGrpIds: [CARD.sanctuaryCat],
        opponentHandCount: 4,
      });
    case "sacred_cat_after_play":
      return buildSnapshot({
        turnNumber: 4,
        opponentPlayed: [count(CARD.sanctuaryCat, 1)],
        opponentHandCount: 3,
      });
    case "two_copies":
      // 真实两张同名牌：应为 ×2（ADR-003）。
      return buildSnapshot({
        turnNumber: 7,
        opponentPlayed: [count(CARD.loxodon, 2)],
        opponentHandCount: 3,
      });
    case "empty_state":
      return { ...EMPTY_SNAPSHOT };
    case "constructed_meta":
      return buildSnapshot({
        formatCategory: "constructed",
        formatKey: "constructed.play",
        setCode: "ANB",
        turnNumber: 4,
        opponentPlayed: [count(CARD.charmedStray, 1)],
        opponentHandCount: 4,
        opponentOpenManaTotal: 3,
        opponentOpenManaLandGrpIds: [CARD.plains],
        opponentOpenManaColors: { W: 2, U: 1 },
        threatPrediction: mockConstructedPrediction(false),
      });
    case "constructed_sideboard":
      return buildSnapshot({
        formatCategory: "constructed",
        formatKey: "constructed.play",
        setCode: "ANB",
        gameNumber: 2,
        turnNumber: 6,
        opponentPlayed: [count(CARD.charmedStray, 1)],
        opponentHandCount: 4,
        opponentOpenManaTotal: 3,
        opponentOpenManaLandGrpIds: [CARD.plains],
        opponentOpenManaColors: { W: 2, U: 1 },
        threatPrediction: mockConstructedPrediction(true),
      });
    case "brawl_staples":
      return buildSnapshot({
        formatCategory: "brawl",
        formatKey: "brawl.historic",
        setCode: "ANB",
        turnNumber: 5,
        opponentPlayed: [count(CARD.loxodon, 1)],
        opponentHandCount: 5,
        opponentOpenManaTotal: 4,
        opponentOpenManaLandGrpIds: [CARD.plains],
        opponentOpenManaColors: { W: 2, G: 2 },
        threatPrediction: {
          schemaVersion: 1,
          generatedAtMs: Date.now(),
          ratingsSource: "meta_snapshot_proxy",
          metaFormatKey: "historic_brawl",
          opponentCommanderGrpId: CARD.angelOfVitality,
          archetypeCandidates: [],
          items: [
            {
              ...mockThreat(CARD.loxodon, "battlefield", 74, "A", 3, 3, 1),
              sourceKind: "brawl_staples",
              inclusionRate: 0.61,
              reasons: [{ key: "overlay.threatReasons.metaInclusion", value: 61 }],
            },
            {
              kind: "trick",
              arenaId: CARD.hallowedPriest,
              score: 58,
              tier: "B",
              timing: "open_mana",
              sourceKind: "brawl_staples",
              inclusionRate: 0.44,
              reasons: [
                { key: "overlay.threatReasons.metaInclusion", value: 44 },
                { key: "overlay.threatReasons.flash" },
              ],
            },
          ],
        },
      });
    default:
      return null;
  }
}

/** 场景内出现的全部 arenaId（供 `ensureCards` 水合）。 */
export function scenarioArenaIds(snapshot: MatchLiveSnapshot): number[] {
  const ids = new Set<number>();
  for (const list of [
    snapshot.playerDeck,
    snapshot.opponentPlayed,
    snapshot.playerGraveyard,
    snapshot.playerExile,
    snapshot.opponentGraveyard,
    snapshot.opponentExile,
  ]) {
    for (const entry of list) {
      ids.add(entry.arenaId);
    }
  }
  for (const id of snapshot.opponentRevealedHandGrpIds) {
    ids.add(id);
  }
  for (const id of snapshot.opponentOpenManaLandGrpIds) {
    ids.add(id);
  }
  const prediction = snapshot.threatPrediction;
  if (prediction) {
    for (const item of prediction.items) {
      ids.add(item.arenaId);
    }
    if (prediction.bombAlert) {
      ids.add(prediction.bombAlert.arenaId);
    }
  }
  return [...ids];
}
