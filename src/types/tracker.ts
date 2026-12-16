export type Locale = "zh-CN" | "en-US";

export interface AppPreferences {
  locale: Locale;
  preferredArtLang: "zh" | "en";
  /** 启动即显示悬浮窗（默认关；编辑态/MTGA 聚焦会自动显示） */
  showOverlayOnStart: boolean;
  /** 新对局自动唤醒悬浮窗（默认开；尊重手动隐藏/编辑态/前台判定） */
  autoShowOnMatch: boolean;
  /** Issue #82：自动归档脱敏对局日志（默认开） */
  replayAutoArchive?: boolean;
  replayArchiveDir?: string | null;
  replayMaxMatches?: number;
  replayMaxBytes?: number;
  /** 开发者模式（默认关；仅收纳 Mock/诊断 UI，不是安全边界） */
  developerMode: boolean;
}
export interface ExportDirInfo {
  path: string;
  isCustom: boolean;
  defaultPath: string;
}

export interface SavedExportFile {
  path: string;
  dir: string;
  fileName: string;
  bytes: number;
}

export type ManaColor = "W" | "U" | "B" | "R" | "G" | "C";
export type ThreatTier = "S" | "A" | "B" | "C";
export type UserTier = "guest" | "free" | "pro" | "beta";
export type DraftLayoutMode = "bottom_deck" | "right_deck";
export type DraftFrameHighlightMode = "top1" | "top3" | "off";

export type FeatureFlag =
  | "match_deck_tracker"
  | "limited_match_assist"
  | "pro_draft_pick"
  | "pro_deck_builder"
  | "pro_deck_guide";

export interface LogicalRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface GameWindowMetrics {
  rect: LogicalRect;
  safeViewport: LogicalRect;
  scaleFactor: number;
  focused: boolean;
}

export interface HealthCheckStatus {
  mtgaInstalledDetected: boolean;
  mtgaCardDbPath: string | null;
  bepinexDetected: boolean;
  playerLogFound: boolean;
  detailedLogsEnabled: boolean;
  aiModelStatus?: AiServerStatus | null;
}

export interface UserProfile {
  userId: string;
  email: string;
  displayName: string;
  emailVerified: boolean;
  avatarUrl: string | null;
  hasPassword: boolean;
  linkedProviders: "google"[];
  planTier: "free" | "pro";
  proExpiresAt: number | null;
}

export interface BoundDevice {
  deviceId: string;
  deviceName: string;
  isCurrent: boolean;
  lastActiveAt: number;
}

export interface EntitlementState {
  tier: UserTier;
  isAuthenticated: boolean;
  betaDefaultUnlock: boolean;
  trialRemaining: number;
  enabledFeatures: FeatureFlag[];
  leaseExpiresAt: number | null;
  profile: UserProfile | null;
}

export interface DetectedDraftGrid {
  mode: DraftLayoutMode;
  cols: number;
  x0: number;
  y0: number;
  cardW: number;
  cardH: number;
  dx: number;
  dy: number;
  coordSpace: "client" | "safe16x9";
  confidence: number;
  clientWidthPx: number;
  clientHeightPx: number;
}

export interface DraftGridCalibration {
  /** Phase 5A-2：缺省视为 v1；当前默认 v4（16:9 兜底校准）。 */
  schemaVersion?: number;
  activeMode: DraftLayoutMode;
  frameHighlightMode: DraftFrameHighlightMode;
  layouts: Record<
    DraftLayoutMode,
    {
      cols: number;
      x0: number;
      y0: number;
      cardW: number;
      cardH: number;
      dx: number;
      dy: number;
    }
  >;
}

export interface CardMeta {
  arenaId: number;
  setCode: string;
  nameEn: string;
  nameZh: string | null;
  manaCost: string;
  cmc: number;
  colors: ManaColor[];
  types: string[];
  typeLineZh: string | null;
  rarity: "common" | "uncommon" | "rare" | "mythic";
  orderMythic: number;
  orderColor: number;
  enText: string;
  zhText: string;
  isDfc: boolean;
  backZhName: string | null;
  backZhText: string | null;
  localArtCropPath: string | null;
  localFrontImgPath: string | null;
  localBackImgPath: string | null;
  frontImgLang: "zh" | "en";
  limitedRating?: {
    gihWr: number | null;
    iwd: number | null;
    alsa: number | null;
    grade: string | null;
  };
}

export interface CardLookupItem {
  arenaId: number;
  card: CardMeta | null;
}

export interface DeckCardEntry {
  card: CardMeta;
  initialCount: number;
  remainingCount: number;
  drawProbability: number;
  justChanged?: "drawn" | "added" | "played";
}

export interface ThreatItem {
  instanceId: number;
  card: CardMeta;
  zone: "stack" | "revealed_hand" | "battlefield";
  tier: ThreatTier;
  threatScore: number;
  ptText: string;
  isTapped: boolean;
  isToken: boolean;
  count: number;
  reasons: string[];
}

export interface CombatTrickCandidate {
  card: CardMeta;
  tags: string[];
  /** Issue #72：后端 reason keys，用于行内功能标签/颜色映射（不依赖翻译文案）。 */
  tagKeys?: string[];
}

export interface DraftPickCandidate {
  card: CardMeta;
  gridIndex: number;
  rank: number;
  score: number;
  synergyDelta: number;
  source: "local" | "cloud";
  reasons: string[];
  /** Phase 5A-2a：live 快照的结构化理由（含插值 value）；Mock 可缺省。 */
  reasonDetails?: DraftReason[];
}

/** Phase 5A-1：live 轮抓 IPC（卡面由前端 lookup_cards_batch 水合）。 */
export interface DraftReason {
  key: string;
  value?: number;
}

export interface DraftRankedCandidate {
  arenaId: number;
  rank: number;
  score: number;
  reasons: DraftReason[];
}

export interface DraftPoolEntry {
  arenaId: number;
  count: number;
}

export interface DraftLiveSnapshot {
  schemaVersion: number;
  generatedAtMs: number;
  active: boolean;
  completed: boolean;
  draftId?: string;
  eventName: string;
  setCode: string;
  draftType: string;
  packNumber: number;
  pickNumber: number;
  ratingsSource: string;
  modelId?: string | null;
  packCandidates: DraftRankedCandidate[];
  pickedPool: DraftPoolEntry[];
  pickedCount: number;
}

/** Phase 5A-3b：本地组牌工作台 IPC。 */
export interface DraftSessionSummary {
  draftId: string;
  eventName: string;
  setCode: string;
  draftType: string;
  pickedCount: number;
  hasPool: boolean;
  startedAt: number;
}

export interface LimitedDeckEntry {
  arenaId: number;
  nameEn: string;
  count: number;
}

export interface LimitedBasicLand {
  color: string;
  nameEn: string;
  count: number;
}

export interface ResolveLimitedPoolUnresolved {
  line: number;
  raw: string;
  name: string;
  setCode: string | null;
  qty: number;
}

export interface ResolveLimitedPoolResult {
  arenaIds: number[];
  resolvedCount: number;
  basicLandsSkipped: number;
  detectedSetCode: string | null;
  unresolved: ResolveLimitedPoolUnresolved[];
}

export interface BuiltLimitedDeck {
  engineSource?: string;
  modelId?: string | null;
  colors: string[];
  splashColors: string[];
  landCount: number;
  spellCount: number;
  main: LimitedDeckEntry[];
  sideboard: LimitedDeckEntry[];
  basics: LimitedBasicLand[];
  pips: Record<string, number>;
  totalScore: number;
}

/** Phase 5B-2：AI 推理服务配置与状态。 */
export interface AiServerConfig {
  url: string;
  hasToken: boolean;
}

export interface AiSetStatus {
  setCode: string;
  hasDraftBot: boolean;
  hasDeckBuilder: boolean;
  hasSynergyMatrix: boolean;
  draftBotModelId?: string | null;
  deckBuilderModelId?: string | null;
  synergyModelId?: string | null;
}

export interface AiServerStatus {
  configured: boolean;
  reachable: boolean;
  latencyMs?: number | null;
  error?: string | null;
  sets: AiSetStatus[];
}

export interface DraftOverlayState {
  inDraft: boolean;
  draftId: string | null;
  setCode: string | null;
  packNumber: number;
  pickNumber: number;
  packCandidates: DraftPickCandidate[];
  pickedCards: DeckCardEntry[];
  colorCounts: Record<ManaColor, number>;
}

/** Phase 4A：17Lands 评分缓存中单个赛制的状态（DevTools 只读观察）。 */
export interface LimitedRatingsFormatStatus {
  format: string;
  cards: number;
  fetchedAt: number | null;
  stale: boolean;
}

/** Phase 4A：17Lands 评分缓存状态。 */
export interface LimitedRatingsStatus {
  setCode: string;
  ttlSeconds: number;
  inFlight: boolean;
  lastError?: string;
  formats: LimitedRatingsFormatStatus[];
}

/** Phase 4A：`sync_limited_set` 结果。 */
export interface LimitedRatingsSyncResult {
  setCode: string;
  formatsSynced: string[];
  rows: number;
  skipped: boolean;
  fetchedAt: number;
}

/** Phase 4B-1：构筑 Meta 静态快照中单个赛制的缓存状态（DevTools 只读观察）。 */
export interface MetaSnapshotFormatStatus {
  /** `standard | pioneer | historic | historic_brawl | timeless` */
  format: string;
  /** `direct | proxy | none`；无缓存时可为 `""` 或 `"none"`。 */
  quality: string;
  generatedAt: number | null;
  fetchedAt: number | null;
  sampleSize: number;
  stale: boolean;
  sourceUrl: string | null;
  schemaVersion: number | null;
}

/** Phase 4B-1：构筑 Meta 静态快照缓存状态（ADR-004 §4 离线快照）。 */
export interface MetaSnapshotStatus {
  ttlSeconds: number;
  checkedAt: number | null;
  inFlight: boolean;
  lastError: string | null;
  customUrl: string | null;
  formats: MetaSnapshotFormatStatus[];
}

/** Phase 4B-1：`sync_meta_snapshot` 结果。 */
export interface MetaSnapshotSyncResult {
  synced: string[];
  skipped: boolean;
  errors: string[];
  checkedAt: number | null;
}

/** Phase 4A-2 / ADR-004：威胁/互动预测的轻量契约（4B 只增可选字段）。 */
export interface ThreatPredictionReason {
  /** i18n key（`overlay.threatReasons.*`）。 */
  key: string;
  /** 数值参数（如 GIH WR 百分比）。 */
  value?: number;
}

export interface ThreatPredictionItem {
  kind: "threat" | "trick";
  arenaId: number;
  score: number;
  tier: "S" | "A" | "B" | "C";
  timing: "now" | "open_mana" | "next_turn";
  sourceKind: "limited_set" | "constructed_meta" | "brawl_staples";
  zone?: "battlefield" | "stack" | "revealed_hand" | "command" | "exile" | "graveyard";
  instanceId?: number;
  isTapped?: boolean;
  count?: number;
  power?: number;
  toughness?: number;
  isSideboard?: boolean;
  inclusionRate?: number;
  reasons: ThreatPredictionReason[];
}

export interface ArchetypeCandidate {
  id: string;
  name: string;
  metaShare: number;
  confidence: number;
}

export interface ThreatPredictionSnapshot {
  schemaVersion: number;
  generatedAtMs: number;
  ratingsSource: "17lands" | "local_heuristic" | string;
  metaFormatKey?: string;
  opponentCommanderGrpId?: number;
  items: ThreatPredictionItem[];
  archetypeCandidates: ArchetypeCandidate[];
  selectedArchetypeId?: string;
  bombAlert?: ThreatPredictionItem;
  bombAlertUntilMs?: number;
}

export interface BuiltDeckSuggestion {
  archetypeLabel: string;
  colors: ManaColor[];
  overallScore: number;
  mainSpells: DeckCardEntry[];
  lands: { color: ManaColor; count: number; nameEn: string; nameZh: string }[];
  sideboard: DeckCardEntry[];
  source: "local" | "cloud";
  guideSummary?: string[];
}

export interface MatchLiveCardCount {
  arenaId: number;
  initialCount: number;
  remainingCount: number;
  /** 0.0 ~ 1.0；playerDeck 走 hypergeom(draws=1)，opponentPlayed 固定 0.0 */
  drawProbability: number;
  /** 单帧提示：抽到 / 对手打出，驱动 CardBar 扫光 */
  justChanged?: "drawn" | "played";
}

export type DeckSortKey = "cmc" | "type" | "color" | "name";

/** 悬浮窗牌库视图偏好（持久化在 app_settings.match_deck_view） */
export interface MatchDeckViewPrefs {
  sortKey: DeckSortKey;
  landsLast: boolean;
}

export interface MatchLiveSnapshot {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  /** 无前缀 i18n key，如 "constructed.traditional_bo3" / "unknown" */
  formatKey: string;
  setCode: string | null;
  gameNumber: number;
  turnNumber: number;
  onPlay: boolean | null;
  opponentName: string;
  playerLibraryCount: number;
  playerLandsRemaining: number;
  playerDeck: MatchLiveCardCount[];
  /** Issue #82：己方手牌（回放/调试消费；旧载荷可能缺省） */
  playerHand?: MatchLiveCardCount[];
  /** Issue #87：己方战场（回放信息区消费；旧载荷缺省） */
  playerBattlefield?: MatchLiveCardCount[];
  opponentPlayed: MatchLiveCardCount[];
  playerGraveyard: MatchLiveCardCount[];
  playerExile: MatchLiveCardCount[];
  opponentGraveyard: MatchLiveCardCount[];
  opponentExile: MatchLiveCardCount[];
  /** Issue #87：对手战场（回放信息区消费） */
  opponentBattlefield?: MatchLiveCardCount[];
  opponentHandCount: number;
  opponentRevealedHandGrpIds: number[];
  opponentOpenManaTotal: number;
  opponentOpenManaLandGrpIds: number[];
  /** Rust 侧权威计算的 WUBRG 可用色（基本地精确映射 + 非基本地产费文本启发式） */
  opponentOpenManaColors: Record<string, number>;
  manualOpenMana: {
    enabled: boolean;
    total: number;
    colors: Record<string, number>;
  };
  lastResult: "win" | "loss" | "draw" | "";
  /** Phase 4A-2 / ADR-004：Rust 权威预测信封；4A 只填 items/bombAlert。 */
  threatPrediction?: ThreatPredictionSnapshot;
}

export interface MatchOverlayState {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: "limited" | "constructed" | "brawl" | "unknown";
  formatLabel: string;
  setCode: string | null;
  turnNumber: number;
  onPlay: boolean | null;
  playerLibraryCount: number;
  playerLandsRemaining: number;
  playerDeck: DeckCardEntry[];
  opponentPlayed: DeckCardEntry[];
  playerGraveyard: DeckCardEntry[];
  playerExile: DeckCardEntry[];
  opponentGraveyard: DeckCardEntry[];
  opponentExile: DeckCardEntry[];
  opponentHandSlots: {
    instanceId: number;
    drawnTurn: number;
    isOpeningHand: boolean;
    zone: "hand" | "exile_playable";
    revealedCard?: CardMeta;
  }[];
  opponentThreats: ThreatItem[];
  opponentOpenMana: {
    isAutoMode: boolean;
    totalOpenMana: number;
    availableColors: Record<ManaColor, number>;
  };
  limitedTricks: CombatTrickCandidate[];
  recentBombAlert: ThreatItem | null;
}

export interface DraftReplayPickSample {
  packNumber: number;
  pickNumber: number;
  pickedArenaId: number;
}

export interface DraftReplaySessionSummary {
  eventName: string;
  setCode: string;
  draftType: string;
  pickCount: number;
  poolCount: number;
  samplePicks: DraftReplayPickSample[];
}

export interface DraftReplaySummary {
  sessions: DraftReplaySessionSummary[];
  idempotentOk: boolean;
  noDraftSessions: boolean;
  lineCount: number;
  officialSessionCount: number;
  officialPickCount: number;
}

export interface AppError {
  code: string;
  message: string;
  retryable: boolean;
}

export interface SyncWarning {
  code: string;
  target?: string;
}

export interface SyncSummary {
  setsSynced: number;
  localCardsLoaded: number;
  altMappingsLoaded: number;
  mtgchCardsSynced: number;
  warnings: SyncWarning[];
}

export interface DbStats {
  schemaVersion: number;
  setsCount: number;
  cardsCount: number;
  altMappingsCount: number;
}

export interface InteractiveHotzone {
  id: string;
  rect: LogicalRect;
}

export interface GameRectEvent {
  x: number;
  y: number;
  width: number;
  height: number;
  safeViewport: LogicalRect;
  scaleFactor: number;
  focused: boolean;
}

export interface CursorPosEvent {
  x: number;
  y: number;
  visible: boolean;
}

export interface EditModeEvent {
  isEditMode: boolean;
}

export interface ManualOpenManaPayload {
  enabled: boolean;
  total: number;
  colors: Partial<Record<ManaColor, number>>;
}

export interface PanelAnchor {
  x: number;
  y: number;
}

export interface LimitedDeckPanelState {
  visible: boolean;
  collapsed: boolean;
}

export interface OverlayLayoutConfig {
  followFocus: boolean;
  playerDeck: PanelAnchor;
  opponent: PanelAnchor;
  draftBrief: PanelAnchor;
  waitingStatus: PanelAnchor;
  limitedDeck: PanelAnchor;
  limitedDeckPanel: LimitedDeckPanelState;
}

/** Phase 3d-3：overlay 外观预设（custom = 用户自定义参数）。 */
export type AppearancePreset = "compact" | "standard" | "large" | "custom";
export type OverlayTheme = "dark-glass" | "pure-dark" | "high-contrast";

/** Phase 3d-3：overlay 外观（`app_settings.overlay_appearance`，唯一事实源）。 */
export interface OverlayAppearance {
  preset: AppearancePreset;
  /** 牌条缩放 0.80 ~ 1.35（旧 OverlayLayoutConfig.cardScale 已迁移到此） */
  cardScale: number;
  /** 字号缩放 0.85 ~ 1.30 */
  fontScale: number;
  /** 主面板宽度 230 ~ 340 px */
  panelWidth: number;
  /** 面板背景不透明度 0.45 ~ 0.96 */
  panelOpacity: number;
  theme: OverlayTheme;
  fontColor: string;
  accentColor: string;
}

/** 编辑态 `overlay:calibration_state` 载荷（3c-3 / D7） */
export interface CalibrationState {
  mtgaDetected: boolean;
  physical: { x: number; y: number; width: number; height: number };
  logical: LogicalRect;
  dpr: number;
  targetRect: LogicalRect;
  safeViewport: LogicalRect;
}

export interface MockControlEvent {
  action:
    | "set_scene"
    | "set_layout_mode"
    | "set_frame_mode"
    | "set_backdrop"
    | "trigger_bomb"
    | "simulate_draw"
    | "reset_mock"
    | "apply_preset"
    | "set_data_mode"
    | "apply_draft_snapshot";
  scene?: "match" | "draft";
  layoutMode?: DraftLayoutMode;
  frameMode?: DraftFrameHighlightMode;
  backdrop?: boolean;
  /** Phase A2：共享场景预设 ID（双端查表 `src/mock/matchScenarios.ts`）。 */
  preset?: string;
  /** Phase A2：跨窗口数据模式同步。 */
  dataMode?: "live" | "mock";
  /** Phase 5A-2b：DevTools 轮抓步进器预览帧。 */
  draftSnapshot?: DraftLiveSnapshot;
}

export interface HoverTargetPayload {
  id: string;
  card: CardMeta;
  context: "match" | "draft" | "threat" | "trick";
  draftCandidate?: DraftPickCandidate;
  threatItem?: ThreatItem;
  trickTags?: string[];
}

/** Issue #82 PR 82-2：历史对局回放 IPC 载荷（与 Rust `services/replay_types.rs` 对齐）。 */
export interface ReplayArchiveEntry {
  fileName: string;
  eventName: string;
  formatCategory: string;
  result: string;
  turns: number;
  createdAt: number;
  bytes: number;
}

export interface ReplayArchiveOverview {
  dir: string;
  entries: ReplayArchiveEntry[];
  totalBytes: number;
  count: number;
  autoArchive: boolean;
  maxMatches: number;
  maxBytes: number;
}

export interface ReplayMatchSummary {
  index: number;
  matchId: string | null;
  eventName: string;
  result: string;
  turns: number;
  lineStart: number;
  lineEnd: number;
  byteLen: number;
}

export interface ReplayImportOverview {
  source: string;
  matches: ReplayMatchSummary[];
}

export interface ReplayFrameSummary {
  index: number;
  turn: number;
  label: string;
  /** Issue #91：GRE turnInfo.phase（如 `Phase_Combat`），Room/完赛帧为空。 */
  phase: string;
  /** Issue #91：GRE turnInfo.step（如 `Step_DeclareAttack`），主阶段为空。 */
  step: string;
}

export interface ReplayStartResult {
  source: string;
  matchLabel: string;
  frames: ReplayFrameSummary[];
}

export interface ReplayFrame {
  snapshot: MatchLiveSnapshot;
  frameIndex: number;
  frameTotal: number;
  turn: number;
  label: string;
  /** Issue #91：真实阶段/步骤（枚举字符串；空表示无，前端做本地化与兜底）。 */
  phase: string;
  step: string;
  matchLabel: string;
  source: string;
  playing: boolean;
  speed: number;
  syncOverlay: boolean;
}

export interface ReplayControl {
  active: boolean;
  playing: boolean;
  frameIndex: number;
  frameTotal: number;
  speed: number;
  source: string;
  matchLabel: string;
  syncOverlay: boolean;
}

export interface ReplayArchiveSettings {
  autoArchive: boolean;
  archiveDir: string | null;
  maxMatches: number;
  maxBytes: number;
}
