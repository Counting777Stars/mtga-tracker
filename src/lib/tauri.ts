import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { recordDevtoolsEvent } from "@/lib/devtoolsTelemetry";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError,
  AppPreferences,
  CalibrationState,
  CardLookupItem,
  CardMeta,
  CursorPosEvent,
  DbStats,
  DraftGridCalibration,
  EditModeEvent,
  GameRectEvent,
  HealthCheckStatus,
  InteractiveHotzone,
  LimitedRatingsStatus,
  LimitedRatingsSyncResult,
  ManualOpenManaPayload,
  MatchDeckViewPrefs,
  MatchLiveSnapshot,
  MetaSnapshotStatus,
  MetaSnapshotSyncResult,
  MockControlEvent,
  ExportDirInfo,
  OverlayAppearance,
  SavedExportFile,
  OverlayLayoutConfig,
  ReplayArchiveOverview,
  ReplayArchiveSettings,
  ReplayControl,
  ReplayFrame,
  ReplayImportOverview,
  ReplayStartResult,
  SyncSummary,
} from "@/types/tracker";

export interface VisibilityEvent {
  visible: boolean;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function toAssetUrl(localPath: string | null | undefined): string | null {
  if (!localPath || !isTauriRuntime()) {
    return null;
  }
  return convertFileSrc(localPath);
}

export function normalizeAppError(err: unknown): AppError {
  if (typeof err === "object" && err !== null && "code" in err && "message" in err) {
    const candidate = err as Partial<AppError>;
    return {
      code: String(candidate.code ?? "UNKNOWN"),
      message: String(candidate.message ?? "Unexpected error"),
      retryable: Boolean(candidate.retryable ?? false),
    };
  }
  return {
    code: "UNKNOWN",
    message: err instanceof Error ? err.message : String(err),
    retryable: false,
  };
}

export async function runHealthCheck(): Promise<HealthCheckStatus> {
  return invoke<HealthCheckStatus>("run_health_check");
}

export async function getDbStats(): Promise<DbStats> {
  return invoke<DbStats>("get_db_stats");
}

export async function syncLocalAndMtgch(setCode?: string): Promise<SyncSummary> {
  return invoke<SyncSummary>("sync_local_and_mtgch", {
    setCode: setCode?.trim() ? setCode.trim().toUpperCase() : null,
  });
}

/** Phase 4A：17Lands 评分缓存状态（只读，不联网）。 */
export async function getLimitedRatingsStatus(
  setCode: string
): Promise<LimitedRatingsStatus | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<LimitedRatingsStatus>("get_limited_ratings_status", {
    setCode: setCode.trim().toUpperCase(),
  });
}

/** Phase 4A：拉取并合并某 set 的 17Lands 评分（7 天 TTL，`force` 忽略 TTL）。 */
export async function syncLimitedSet(
  setCode: string,
  force = false
): Promise<LimitedRatingsSyncResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<LimitedRatingsSyncResult>("sync_limited_set", {
    setCode: setCode.trim().toUpperCase(),
    force,
  });
}

/** Phase 4B-1：构筑 Meta 静态快照缓存状态（只读，不联网）。 */
export async function getMetaSnapshotStatus(): Promise<MetaSnapshotStatus | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<MetaSnapshotStatus>("get_meta_snapshot_status");
}

/** Phase 4B-1：拉取并合并构筑赛制 Meta 静态快照（7 天 TTL，`force` 忽略 TTL）。 */
export async function syncMetaSnapshot(
  force?: boolean
): Promise<MetaSnapshotSyncResult | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<MetaSnapshotSyncResult>("sync_meta_snapshot", {
    force: force ?? null,
  });
}

/** Phase 4B-1：设置自定义快照 URL（`null` = 恢复默认数据源）。 */
export async function setMetaSnapshotUrl(
  url: string | null
): Promise<MetaSnapshotStatus | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<MetaSnapshotStatus>("set_meta_snapshot_url", { url });
}

/** Phase 4B-2：同局锁定/解锁构筑原型候选（`null` = 恢复自动 Top-1）。 */
export async function setSelectedArchetype(
  archetypeId: string | null
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke("set_selected_archetype", { archetypeId });
}

export async function lookupCard(
  arenaId: number,
  preferredLang: "zh" | "en",
  fetchImages: boolean,
  formatKey?: string
): Promise<CardMeta> {
  return invoke<CardMeta>("lookup_card", {
    arenaId,
    preferredLang,
    fetchImages,
    formatKey: formatKey ?? null,
  });
}

/**
 * Phase 3b 批量水合：Arena ID 去重由调用方负责，后端上限 250。
 * 同步快路径返回 `card: null` 的占位项，后台补图完成后再经
 * `cards:images_hydrated` 事件推送同一 `CardLookupItem[]` 载荷。
 */
export async function lookupCardsBatch(
  arenaIds: number[],
  preferredLang?: "zh" | "en",
  fetchImages?: boolean,
  retryMissing?: boolean,
  formatKey?: string
): Promise<CardLookupItem[]> {
  return invoke<CardLookupItem[]>("lookup_cards_batch", {
    arenaIds,
    preferredLang: preferredLang ?? null,
    fetchImages: fetchImages ?? null,
    retryMissing: retryMissing ?? null,
    formatKey: formatKey ?? null,
  });
}

/**
 * WebView 挂载晚于 Rust 首帧广播时主动补拉一次最新快照（启动竞态）。
 * 非 Tauri 浏览器环境下返回空态快照，保证 UI 仍可用。
 */
export async function getMatchDeckView(): Promise<MatchDeckViewPrefs> {
  return invoke<MatchDeckViewPrefs>("get_match_deck_view");
}

export async function setMatchDeckView(
  prefs: MatchDeckViewPrefs
): Promise<void> {
  return invoke<void>("set_match_deck_view", { prefs });
}

/** Q1：显式退出（托盘菜单同路径） */
export async function exitApp(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return invoke<void>("exit_app");
}

/** 编辑态校准诊断帧（3c-3 / D7） */
export function onCalibrationState(
  handler: (payload: CalibrationState) => void
): Promise<UnlistenFn> {
  return safeListen<CalibrationState>("overlay:calibration_state", handler);
}

export async function getLiveMatchSnapshot(): Promise<MatchLiveSnapshot> {
  if (!isTauriRuntime()) {
    return {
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
  }
  return invoke<MatchLiveSnapshot>("get_live_match_snapshot");
}

export async function toggleOverlayWindow(visible?: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    return Boolean(visible ?? true);
  }
  const result = await invoke<boolean>("toggle_overlay_window", {
    visible: visible ?? null,
  });
  recordDevtoolsEvent("ipc", "toggle_overlay_window", `visible=${result}`);
  return result;
}

/** Issue #79：调试台历史轮抓日志回放（临时内存 DB，只读脱敏摘要）。 */
export async function previewDraftLogReplay(
  path: string
): Promise<import("@/types/tracker").DraftReplaySummary> {
  return invoke("preview_draft_log_replay", { path });
}

/** Issue #65 PR-B：新对局单次自动唤醒（后端负责手动隐藏/编辑态/前台判定）。 */
export async function requestOverlayMatchAutoshow(
  matchId: string
): Promise<boolean> {
  if (!isTauriRuntime()) {
    return false;
  }
  const shown = await invoke<boolean>("request_overlay_match_autoshow", {
    matchId,
  });
  recordDevtoolsEvent("ipc", "request_overlay_match_autoshow", `shown=${shown}`);
  return shown;
}

/** Issue #57：跨窗口触发缺图重试（Dashboard 只负责发指令，Overlay 执行水合）。 */
export async function retryMissingCardImages(): Promise<void> {  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("retry_missing_card_images");
  recordDevtoolsEvent("ipc", "retry_missing_card_images", "");
}

export async function showDashboardWindow(page?: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return invoke<void>("show_dashboard_window", { page: page ?? null });
}

/** Phase 3d-3：Dashboard 导航事件（overlay 「打开外观设置」等）。 */
export function onAppNavigate(
  handler: (page: string) => void
): Promise<UnlistenFn> {
  return safeListen<string>("app:navigate", handler);
}

export async function getAppPreferences(): Promise<AppPreferences | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<AppPreferences>("get_app_preferences");
}

export async function setAppPreferences(
  preferences: AppPreferences
): Promise<AppPreferences> {
  if (!isTauriRuntime()) {
    return preferences;
  }
  return invoke<AppPreferences>("set_app_preferences", { preferences });
}

export async function setInteractiveHotzones(
  zones: InteractiveHotzone[]
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return invoke<void>("set_interactive_hotzones", { zones });
}

export async function setManualOpenMana(
  manaState: ManualOpenManaPayload
): Promise<ManualOpenManaPayload> {
  if (!isTauriRuntime()) {
    return manaState;
  }
  return invoke<ManualOpenManaPayload>("set_manual_open_mana", { manaState });
}

export async function getDraftCalibration(): Promise<DraftGridCalibration | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<DraftGridCalibration>("get_draft_calibration");
}

export async function saveDraftCalibration(
  calibration: DraftGridCalibration
): Promise<DraftGridCalibration> {
  if (!isTauriRuntime()) {
    return calibration;
  }
  return invoke<DraftGridCalibration>("save_draft_calibration", { calibration });
}

export async function getExportDir(): Promise<ExportDirInfo | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ExportDirInfo>("get_export_dir");
}

export async function setExportDir(
  dir: string | null
): Promise<ExportDirInfo | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<ExportDirInfo>("set_export_dir", { dir });
}

export async function saveExportFile(
  filename: string,
  content: string
): Promise<SavedExportFile | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<SavedExportFile>("save_export_file", { filename, content });
}

export async function openExportDir(
  selectFile?: string
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  return invoke<void>("open_export_dir", { selectFile: selectFile ?? null });
}

export async function getOverlayAppearance(): Promise<OverlayAppearance | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<OverlayAppearance>("get_overlay_appearance");
}

export async function saveOverlayAppearance(
  appearance: OverlayAppearance
): Promise<OverlayAppearance> {
  if (!isTauriRuntime()) {
    return appearance;
  }
  return invoke<OverlayAppearance>("save_overlay_appearance", { appearance });
}

export async function getOverlayLayout(): Promise<OverlayLayoutConfig | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<OverlayLayoutConfig>("get_overlay_layout");
}

export async function saveOverlayLayout(
  layout: OverlayLayoutConfig
): Promise<OverlayLayoutConfig> {
  if (!isTauriRuntime()) {
    return layout;
  }
  return invoke<OverlayLayoutConfig>("save_overlay_layout", { layout });
}

export async function setOverlayEditMode(isEditMode: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    return isEditMode;
  }
  return invoke<boolean>("set_overlay_edit_mode", { isEditMode });
}

export async function setOverlayFollowFocus(
  followFocus: boolean
): Promise<OverlayLayoutConfig | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<OverlayLayoutConfig>("set_overlay_follow_focus", { followFocus });
}

export async function dispatchOverlayMockControl(
  event: MockControlEvent
): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  try {
    await invoke<void>("dispatch_overlay_mock_control", { event });
    recordDevtoolsEvent("ipc", "dispatch_overlay_mock_control", event.action);
  } catch (error) {
    recordDevtoolsEvent("error", "dispatch_overlay_mock_control_failed", String(error));
    throw error;
  }
}

async function safeListen<T>(
  eventName: string,
  handler: (payload: T) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<T>(eventName, (ev) => handler(ev.payload));
}

export function onGameRect(handler: (payload: GameRectEvent) => void): Promise<UnlistenFn> {
  return safeListen<GameRectEvent>("overlay:game_rect", handler);
}

export function onCursorPos(handler: (payload: CursorPosEvent) => void): Promise<UnlistenFn> {
  return safeListen<CursorPosEvent>("overlay:cursor_pos", handler);
}

export function onEditModeChanged(handler: (payload: EditModeEvent) => void): Promise<UnlistenFn> {
  return safeListen<EditModeEvent>("overlay:edit_mode_changed", handler);
}

export function onMockControl(handler: (payload: MockControlEvent) => void): Promise<UnlistenFn> {
  return safeListen<MockControlEvent>("overlay:mock_control", handler);
}

export function onDraftCalibrationSaved(
  handler: (payload: DraftGridCalibration) => void
): Promise<UnlistenFn> {
  return safeListen<DraftGridCalibration>("overlay:draft_calibration_saved", handler);
}

export function onAppearanceChanged(
  handler: (payload: OverlayAppearance) => void
): Promise<UnlistenFn> {
  return safeListen<OverlayAppearance>("app:appearance_changed", handler);
}

export function onLayoutSaved(
  handler: (payload: OverlayLayoutConfig) => void
): Promise<UnlistenFn> {
  return safeListen<OverlayLayoutConfig>("overlay:layout_saved", handler);
}

export function onVisibilityChanged(
  handler: (payload: VisibilityEvent) => void
): Promise<UnlistenFn> {
  return safeListen<VisibilityEvent>("overlay:visibility_changed", handler);
}

export function onAppPreferencesChanged(
  handler: (payload: AppPreferences) => void
): Promise<UnlistenFn> {
  return safeListen<AppPreferences>("app:preferences_changed", handler);
}

export function onMatchUpdate(
  handler: (payload: MatchLiveSnapshot) => void
): Promise<UnlistenFn> {
  return safeListen<MatchLiveSnapshot>("overlay:match_update", handler);
}

export function onCardsImagesHydrated(
  handler: (payload: CardLookupItem[]) => void
): Promise<UnlistenFn> {
  return safeListen<CardLookupItem[]>("cards:images_hydrated", handler);
}

/** Issue #57：Rust 清短 TTL 负缓存后广播，Overlay 窗口据此重试自己的缺图卡。 */
export function onRetryMissingCardImages(handler: () => void): Promise<UnlistenFn> {
  return safeListen<null>("cards:retry_missing_images", () => handler());
}

/** Issue #64：17Lands 评分同步成功后广播 setCode，两个 WebView 重新回填 cardCache 评分。 */
export function onCardsRatingsSynced(
  handler: (setCode: string) => void
): Promise<UnlistenFn> {
  return safeListen<string>("cards:ratings_synced", handler);
}

// ---------------------------------------------------------------------------
// Issue #82 PR 82-2：调试台历史对局回放。
// ---------------------------------------------------------------------------

export async function replayArchiveOverview(): Promise<ReplayArchiveOverview> {
  return invoke("replay_archive_overview");
}

export async function replayDeleteEntry(
  fileName: string
): Promise<ReplayArchiveOverview> {
  return invoke("replay_delete_entry", { fileName });
}

export async function replayClearArchive(): Promise<ReplayArchiveOverview> {
  return invoke("replay_clear_archive");
}

export async function replayImportLog(
  path: string
): Promise<ReplayImportOverview> {
  return invoke("replay_import_log", { path });
}

export async function replayStartArchive(
  fileName: string
): Promise<ReplayStartResult> {
  return invoke("replay_start_archive", { fileName });
}

export async function replayStartImport(
  path: string,
  matchIndex: number
): Promise<ReplayStartResult> {
  return invoke("replay_start_import", { path, matchIndex });
}

export async function replayPlay(): Promise<void> {
  return invoke("replay_play");
}

export async function replayPause(): Promise<void> {
  return invoke("replay_pause");
}

export async function replayTogglePlay(): Promise<void> {
  return invoke("replay_toggle_play");
}

export async function replayStep(delta: number): Promise<void> {
  return invoke("replay_step", { delta });
}

export async function replaySeek(index: number): Promise<void> {
  return invoke("replay_seek", { index });
}

export async function replaySetSpeed(speed: number): Promise<void> {
  return invoke("replay_set_speed", { speed });
}

export async function replaySetSyncOverlay(enabled: boolean): Promise<void> {
  return invoke("replay_set_sync_overlay", { enabled });
}

export async function replayStop(): Promise<void> {
  return invoke("replay_stop");
}

export async function replayControlState(): Promise<ReplayControl> {
  return invoke("replay_control_state");
}

export async function replayCurrentFrame(): Promise<ReplayFrame | null> {
  return invoke("replay_current_frame");
}

export async function replayGetSettings(): Promise<ReplayArchiveSettings> {
  return invoke("replay_get_settings");
}

export async function replaySaveSettings(
  settings: ReplayArchiveSettings
): Promise<ReplayArchiveSettings> {
  return invoke("replay_save_settings", { settings });
}

export async function replayOpenArchiveDir(): Promise<string> {
  return invoke("replay_open_archive_dir");
}

export function onReplayFrame(
  handler: (payload: ReplayFrame) => void
): Promise<UnlistenFn> {
  return safeListen<ReplayFrame>("overlay:replay_frame", handler);
}

export function onReplayControl(
  handler: (payload: ReplayControl) => void
): Promise<UnlistenFn> {
  return safeListen<ReplayControl>("overlay:replay_control", handler);
}

/** 真实对局开始：后端抢占回放，双端立即退出回放模式。 */
export function onReplayForceStop(
  handler: (payload: { reason: string }) => void
): Promise<UnlistenFn> {
  return safeListen<{ reason: string }>("replay_force_stop", handler);
}
