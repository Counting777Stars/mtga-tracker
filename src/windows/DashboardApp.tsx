import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Database,
  Eye,
  Flame,
  Languages,
  Layers,
  Lock,
  RefreshCw,
  RotateCcw,
  Search,
  Sparkles,
  Unlock,
} from "lucide-react";
import {
  dispatchOverlayMockControl,
  getDbStats,
  lookupCard,
  normalizeAppError,
  onAppPreferencesChanged,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onLayoutSaved,
  onVisibilityChanged,
  runHealthCheck,
  syncLocalAndMtgch,
  toAssetUrl,
  toggleOverlayWindow,
} from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type {
  AppError,
  CardMeta,
  DbStats,
  HealthCheckStatus,
  ManaColor,
  SyncSummary,
} from "@/types/tracker";

const COLOR_HEX: Record<ManaColor, string> = {
  W: "#F8F4E3",
  U: "#3B82F6",
  B: "#7C3AED",
  R: "#EF4444",
  G: "#22C55E",
  C: "#94A3B8",
};

function parseManaTokens(manaCost: string): string[] {
  const matches = manaCost.match(/\{([^}]+)\}/g);
  if (!matches) {
    return [];
  }
  return matches.map((token) =>
    token.slice(1, -1).replace(/\//g, "").toLowerCase()
  );
}

function buildFallbackGradient(colors: ManaColor[]): string {
  const c1 = colors[0] ? COLOR_HEX[colors[0]] : "#94A3B8";
  const c2 = colors[1] ? COLOR_HEX[colors[1]] : c1;
  return `radial-gradient(circle at 75% 30%, ${c1}2b 0%, ${c2}14 45%, #181A20 100%)`;
}

function CardImageSlot({
  localPath,
  alt,
  colors,
  emptyLabel,
  aspectClass,
}: {
  localPath: string | null;
  alt: string;
  colors: ManaColor[];
  emptyLabel: string;
  aspectClass: string;
}) {
  const [failedPath, setFailedPath] = useState<string | null>(null);
  const imgFailed = failedPath !== null && failedPath === localPath;
  const src = !imgFailed ? toAssetUrl(localPath) : null;

  if (src) {
    return (
      <div
        className={`relative overflow-hidden rounded-lg border border-hairline bg-card-bar ${aspectClass}`}
      >
        <img
          src={src}
          alt={alt}
          onError={() => setFailedPath(localPath)}
          className="h-full w-full object-cover"
        />
      </div>
    );
  }

  return (
    <div
      className={`flex items-center justify-center rounded-lg border border-hairline p-4 text-center text-xs text-text-secondary ${aspectClass}`}
      style={{ backgroundImage: buildFallbackGradient(colors) }}
    >
      <span>{emptyLabel}</span>
    </div>
  );
}

export function DashboardApp() {
  const { t } = useTranslation();
  const locale = useSettingsStore((s) => s.locale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const setLocale = useSettingsStore((s) => s.setLocale);
  const setPreferredArtLang = useSettingsStore((s) => s.setPreferredArtLang);
  const hydratePreferences = useSettingsStore((s) => s.hydratePreferences);
  const applyPreferencesFromEvent = useSettingsStore(
    (s) => s.applyPreferencesFromEvent
  );

  const [health, setHealth] = useState<HealthCheckStatus | null>(null);
  const [dbStats, setDbStats] = useState<DbStats | null>(null);
  const [setCodeInput, setSetCodeInput] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [syncSummary, setSyncSummary] = useState<SyncSummary | null>(null);

  const [arenaIdInput, setArenaIdInput] = useState("98316");
  const [fetchImages, setFetchImages] = useState(true);
  const [lookingUp, setLookingUp] = useState(false);
  const [cardResult, setCardResult] = useState<CardMeta | null>(null);
  const [errorState, setErrorState] = useState<AppError | null>(null);
  const [overlayOpen, setOverlayOpen] = useState(false);
  const lookupSeqRef = useRef(0);

  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const activeScene = useLayoutStore((s) => s.activeScene);
  const previewBackdrop = useLayoutStore((s) => s.previewBackdrop);
  const draftCalibration = useLayoutStore((s) => s.draftCalibration);
  const overlayLayout = useLayoutStore((s) => s.overlayLayout);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setPreviewBackdrop = useLayoutStore((s) => s.setPreviewBackdrop);
  const setDraftLayoutMode = useLayoutStore((s) => s.setDraftLayoutMode);
  const setFrameHighlightMode = useLayoutStore((s) => s.setFrameHighlightMode);
  const setFollowFocus = useLayoutStore((s) => s.setFollowFocus);
  const hydrateLayoutFromBackend = useLayoutStore(
    (s) => s.hydrateLayoutFromBackend
  );
  const applyDraftCalibrationFromEvent = useLayoutStore(
    (s) => s.applyDraftCalibrationFromEvent
  );
  const applyOverlayLayoutFromEvent = useLayoutStore(
    (s) => s.applyOverlayLayoutFromEvent
  );

  const refreshDiagnostics = useCallback(async () => {
    try {
      const [h, stats] = await Promise.all([runHealthCheck(), getDbStats()]);
      setHealth(h);
      setDbStats(stats);
    } catch (err) {
      setErrorState(normalizeAppError(err));
    }
  }, []);

  useEffect(() => {
    void refreshDiagnostics();
    void hydrateLayoutFromBackend();
    void hydratePreferences();
    const unlisteners = [
      onEditModeChanged((ev) => setEditMode(ev.isEditMode, false)),
      onDraftCalibrationSaved((cal) => applyDraftCalibrationFromEvent(cal)),
      onLayoutSaved((layout) => applyOverlayLayoutFromEvent(layout)),
      onVisibilityChanged((ev) => setOverlayOpen(ev.visible)),
      onAppPreferencesChanged((prefs) => applyPreferencesFromEvent(prefs)),
    ];
    return () => {
      for (const p of unlisteners) {
        void p.then((unlisten) => unlisten());
      }
    };
  }, [
    refreshDiagnostics,
    hydrateLayoutFromBackend,
    hydratePreferences,
    applyPreferencesFromEvent,
    setEditMode,
    applyDraftCalibrationFromEvent,
    applyOverlayLayoutFromEvent,
  ]);

  const handleSync = async () => {
    setSyncing(true);
    setErrorState(null);
    try {
      const summary = await syncLocalAndMtgch(setCodeInput);
      setSyncSummary(summary);
      const stats = await getDbStats();
      setDbStats(stats);
    } catch (err) {
      setErrorState(normalizeAppError(err));
    } finally {
      setSyncing(false);
    }
  };

  const performLookup = useCallback(
    async (arenaId: number, artLang: "zh" | "en", shouldFetchImages: boolean) => {
      const seq = ++lookupSeqRef.current;
      setLookingUp(true);
      setErrorState(null);
      try {
        const card = await lookupCard(arenaId, artLang, shouldFetchImages);
        if (seq !== lookupSeqRef.current) {
          return;
        }
        setCardResult(card);
        const stats = await getDbStats();
        if (seq === lookupSeqRef.current) {
          setDbStats(stats);
        }
      } catch (err) {
        if (seq === lookupSeqRef.current) {
          setErrorState(normalizeAppError(err));
          setCardResult(null);
        }
      } finally {
        if (seq === lookupSeqRef.current) {
          setLookingUp(false);
        }
      }
    },
    []
  );

  // 卡牌语言切换（本窗口按钮或另一窗口广播）后，按新语言重新拉取已打开的查卡结果
  const lastArtLangRef = useRef(preferredArtLang);
  useEffect(() => {
    if (lastArtLangRef.current === preferredArtLang) {
      return;
    }
    lastArtLangRef.current = preferredArtLang;
    if (cardResult) {
      void performLookup(cardResult.arenaId, preferredArtLang, fetchImages);
    }
  }, [preferredArtLang, cardResult, fetchImages, performLookup]);

  const handleLookup = async (e: React.FormEvent) => {
    e.preventDefault();
    const parsed = Number.parseInt(arenaIdInput.trim(), 10);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      setErrorState({
        code: "INVALID_INPUT",
        message: t("errors.INVALID_INPUT"),
        retryable: false,
      });
      return;
    }
    await performLookup(parsed, preferredArtLang, fetchImages);
  };

  const handleToggleArtLanguage = () => {
    setPreferredArtLang(preferredArtLang === "zh" ? "en" : "zh");
  };

  const handleToggleOverlay = async () => {
    try {
      const next = await toggleOverlayWindow(!overlayOpen);
      setOverlayOpen(next);
    } catch (err) {
      setErrorState(normalizeAppError(err));
    }
  };

  const handleSceneChange = (scene: "match" | "draft") => {
    setActiveScene(scene);
    setOverlayOpen(true);
    void dispatchOverlayMockControl({ action: "set_scene", scene });
  };

  const handleLayoutModeChange = (layoutMode: "bottom_deck" | "right_deck") => {
    setDraftLayoutMode(layoutMode);
    setOverlayOpen(true);
    void dispatchOverlayMockControl({ action: "set_layout_mode", layoutMode });
  };

  const handleFrameModeChange = (frameMode: "top3" | "top1" | "off") => {
    setFrameHighlightMode(frameMode);
    void dispatchOverlayMockControl({ action: "set_frame_mode", frameMode });
  };

  const handleBackdropToggle = () => {
    const next = !previewBackdrop;
    setPreviewBackdrop(next);
    void dispatchOverlayMockControl({ action: "set_backdrop", backdrop: next });
  };

  const handleEditModeToggle = () => {
    setEditMode(!isEditMode, true);
  };

  const manaTokens = cardResult ? parseManaTokens(cardResult.manaCost) : [];
  const displayCardTitle = cardResult
    ? preferredArtLang === "zh"
      ? cardResult.nameZh || cardResult.nameEn
      : cardResult.nameEn
    : "";
  const displayCardSubtitleName =
    cardResult && preferredArtLang === "zh" && cardResult.nameZh ? cardResult.nameEn : null;

  return (
    <div className="min-h-screen bg-dashboard text-text-primary flex flex-col">
      {/* Top Bar */}
      <header className="border-b border-hairline bg-surface/90 backdrop-blur-md px-6 py-4">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-accent-pro/15 text-accent-pro border border-accent-pro/30">
              <Database className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h1 className="text-base font-semibold tracking-tight">
                  {t("app.title")}
                </h1>
                <span className="rounded-full bg-accent-trick/15 px-2.5 py-0.5 text-xs font-medium text-accent-trick border border-accent-trick/30">
                  {t("app.phaseBadge")}
                </span>
              </div>
              <p className="text-xs text-text-secondary">
                {t("app.guestNotice")}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={() =>
                setLocale(locale === "zh-CN" ? "en-US" : "zh-CN")
              }
              className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-white/20"
            >
              <Languages className="h-3.5 w-3.5 text-accent-trick" />
              <span>
                {t("app.language")}: {locale}
              </span>
            </button>

            <button
              type="button"
              onClick={handleToggleArtLanguage}
              className="rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-white/20"
            >
              {t("app.artLanguage")}: {preferredArtLang.toUpperCase()}
            </button>

            <button
              type="button"
              onClick={() => void handleToggleOverlay()}
              className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs font-medium text-text-primary transition duration-180 ease-hdt-ease hover:border-accent-trick/50"
            >
              <Eye className="h-3.5 w-3.5 text-accent-trick" />
              <span>{t("app.toggleOverlay")}</span>
            </button>
          </div>
        </div>
      </header>

      {/* Main Content */}
      <main className="mx-auto w-full max-w-6xl flex-1 space-y-6 p-6">
        {errorState && (
          <div className="flex items-start gap-3 rounded-xl border border-threat-S/40 bg-threat-S/10 p-4 text-sm">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-threat-S" />
            <div className="space-y-1">
              <div className="font-medium text-text-primary">
                {t(`errors.${errorState.code}`, {
                  defaultValue: t("errors.UNKNOWN"),
                })}
              </div>
              <div className="text-xs text-text-secondary">
                [{errorState.code}]
                {errorState.retryable ? ` · ${t("errors.retryHint")}` : ""}
              </div>
            </div>
          </div>
        )}

        {/* Phase 2 Offline Mock Overlay Visual Inspection Console */}
        <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="space-y-1">
              <div className="flex items-center gap-2">
                <Layers className="h-4 w-4 text-accent-pro" />
                <h2 className="text-sm font-semibold">
                  {t("overlay.mockStudioTitle")}
                </h2>
              </div>
              <p className="text-xs text-text-secondary">
                {t("overlay.mockStudioDesc")}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => void handleToggleOverlay()}
                className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition duration-180 ease-hdt-ease ${
                  overlayOpen
                    ? "border border-accent-trick/50 bg-accent-trick/15 text-accent-trick"
                    : "bg-accent-pro text-black hover:brightness-110"
                }`}
              >
                <Eye className="h-3.5 w-3.5" />
                <span>
                  {overlayOpen ? t("overlay.hideOverlay") : t("overlay.openOverlay")}
                </span>
              </button>

              <button
                type="button"
                onClick={handleEditModeToggle}
                className={`flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition duration-180 ease-hdt-ease ${
                  isEditMode
                    ? "border-edit-mode bg-accent-trick/20 text-accent-trick"
                    : "border-hairline bg-card-bar text-text-primary hover:border-white/20"
                }`}
              >
                {isEditMode ? (
                  <Unlock className="h-3.5 w-3.5" />
                ) : (
                  <Lock className="h-3.5 w-3.5" />
                )}
                <span>
                  {isEditMode ? t("overlay.editMode") : t("overlay.lockedMode")}
                </span>
              </button>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => handleSceneChange("match")}
              className={`rounded-lg border px-3 py-1.5 text-xs font-medium transition duration-180 ease-hdt-ease ${
                activeScene === "match"
                  ? "border-accent-trick bg-accent-trick/15 text-text-primary"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {t("overlay.sceneMatch")}
            </button>
            <button
              type="button"
              onClick={() => handleSceneChange("draft")}
              className={`rounded-lg border px-3 py-1.5 text-xs font-medium transition duration-180 ease-hdt-ease ${
                activeScene === "draft"
                  ? "border-accent-pro bg-accent-pro/15 text-accent-pro"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {t("overlay.sceneDraft")}
            </button>

            <span className="h-4 w-px bg-hairline mx-1" />

            <button
              type="button"
              onClick={() => handleLayoutModeChange("bottom_deck")}
              className={`rounded-lg border px-2.5 py-1.5 text-xs transition duration-180 ease-hdt-ease ${
                draftCalibration.activeMode === "bottom_deck"
                  ? "border-accent-trick/70 bg-accent-trick/10 text-text-primary"
                  : "border-hairline bg-card-bar text-text-secondary"
              }`}
            >
              {t("overlay.layoutBottomDeck")}
            </button>
            <button
              type="button"
              onClick={() => handleLayoutModeChange("right_deck")}
              className={`rounded-lg border px-2.5 py-1.5 text-xs transition duration-180 ease-hdt-ease ${
                draftCalibration.activeMode === "right_deck"
                  ? "border-accent-trick/70 bg-accent-trick/10 text-text-primary"
                  : "border-hairline bg-card-bar text-text-secondary"
              }`}
            >
              {t("overlay.layoutRightDeck")}
            </button>

            {(["top3", "top1", "off"] as const).map((fm) => (
              <button
                key={fm}
                type="button"
                onClick={() => handleFrameModeChange(fm)}
                className={`rounded-lg border px-2.5 py-1.5 text-xs transition duration-180 ease-hdt-ease ${
                  draftCalibration.frameHighlightMode === fm
                    ? "border-accent-pro/70 bg-accent-pro/10 text-accent-pro"
                    : "border-hairline bg-card-bar text-text-secondary"
                }`}
              >
                {fm === "top3"
                  ? t("overlay.frameTop3")
                  : fm === "top1"
                    ? t("overlay.frameTop1")
                    : t("overlay.frameOff")}
              </button>
            ))}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-hairline pt-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={handleBackdropToggle}
                className={`rounded-lg border px-2.5 py-1 transition duration-180 ease-hdt-ease ${
                  previewBackdrop
                    ? "border-accent-trick/60 bg-accent-trick/15 text-text-primary"
                    : "border-hairline bg-card-bar text-text-secondary"
                }`}
              >
                {t("overlay.toggleBackdrop")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setActiveScene("match");
                  void dispatchOverlayMockControl({ action: "simulate_draw" });
                }}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <Sparkles className="h-3 w-3 text-accent-trick" />
                <span>{t("overlay.simulateDraw")}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setActiveScene("match");
                  void dispatchOverlayMockControl({ action: "trigger_bomb" });
                }}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <Flame className="h-3 w-3 text-threat-S" />
                <span>{t("overlay.triggerBomb")}</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  void dispatchOverlayMockControl({ action: "reset_mock" })
                }
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t("overlay.resetMock")}</span>
              </button>
            </div>

            <label className="flex items-center gap-2 text-text-secondary cursor-pointer">
              <input
                type="checkbox"
                checked={overlayLayout.followFocus}
                onChange={(e) => setFollowFocus(e.target.checked)}
                className="rounded border-hairline bg-card-bar"
              />
              <span>{t("overlay.followFocus")}</span>
            </label>
          </div>
        </section>

        {/* Diagnostics Grid */}
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          {/* Health Check Card */}
          <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Activity className="h-4 w-4 text-accent-picked" />
                <h2 className="text-sm font-semibold">{t("health.title")}</h2>
              </div>
              <button
                type="button"
                onClick={() => void refreshDiagnostics()}
                className="flex items-center gap-1.5 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-xs text-text-secondary transition duration-180 ease-hdt-ease hover:text-text-primary"
              >
                <RefreshCw className="h-3 w-3" />
                <span>{t("health.recheck")}</span>
              </button>
            </div>

            {health && (
              <div className="space-y-2 text-xs">
                <StatusRow
                  label={t("health.mtgaInstall")}
                  ok={health.mtgaInstalledDetected}
                  value={
                    health.mtgaInstalledDetected
                      ? t("health.ok")
                      : t("health.missing")
                  }
                />
                <StatusRow
                  label={t("health.mtgaDbPath")}
                  ok={Boolean(health.mtgaCardDbPath)}
                  value={health.mtgaCardDbPath ?? t("health.missing")}
                  mono
                />
                <StatusRow
                  label={t("health.bepinex")}
                  ok={health.bepinexDetected}
                  neutral={!health.bepinexDetected}
                  value={
                    health.bepinexDetected
                      ? t("health.detected")
                      : t("health.notDetected")
                  }
                />
                <StatusRow
                  label={t("health.playerLog")}
                  ok={health.playerLogFound}
                  value={
                    health.playerLogFound ? t("health.ok") : t("health.missing")
                  }
                />
                <StatusRow
                  label={t("health.detailedLogs")}
                  ok={health.detailedLogsEnabled}
                  value={
                    health.detailedLogsEnabled
                      ? t("health.enabled")
                      : t("health.disabled")
                  }
                />
              </div>
            )}
          </section>

          {/* Local Seed & Three-Layer Sync Card */}
          <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Database className="h-4 w-4 text-accent-pro" />
                <h2 className="text-sm font-semibold">{t("sync.title")}</h2>
              </div>
              {dbStats && (
                <span className="rounded-full border border-hairline bg-card-bar px-2.5 py-0.5 text-xs tabular-nums text-text-secondary">
                  {t("sync.schemaVersion")} v{dbStats.schemaVersion}
                </span>
              )}
            </div>

            {dbStats && (
              <div className="grid grid-cols-3 gap-3">
                <StatTile label={t("sync.setsCount")} value={dbStats.setsCount} />
                <StatTile
                  label={t("sync.cardsCount")}
                  value={dbStats.cardsCount}
                />
                <StatTile
                  label={t("sync.altMappings")}
                  value={dbStats.altMappingsCount}
                />
              </div>
            )}

            <div className="flex flex-wrap items-center gap-2 pt-1">
              <input
                type="text"
                value={setCodeInput}
                onChange={(e) => setSetCodeInput(e.target.value)}
                placeholder={t("sync.setPlaceholder")}
                className="flex-1 min-w-[180px] rounded-lg border border-hairline bg-card-bar px-3 py-2 text-xs text-text-primary placeholder:text-text-secondary focus:border-accent-trick focus:outline-none"
              />
              <button
                type="button"
                disabled={syncing}
                onClick={() => void handleSync()}
                className="flex items-center gap-2 rounded-lg bg-accent-pro px-4 py-2 text-xs font-semibold text-black transition duration-180 ease-hdt-ease hover:brightness-110 disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
                />
                <span>{syncing ? t("sync.syncing") : t("sync.runSync")}</span>
              </button>
            </div>

            {syncSummary && (
              <div className="rounded-lg border border-accent-picked/30 bg-accent-picked/10 p-3 text-xs text-text-primary tabular-nums space-y-1">
                <div>
                  Sets: {syncSummary.setsSynced} · Local .mtga:{" "}
                  {syncSummary.localCardsLoaded} · Alt:{" "}
                  {syncSummary.altMappingsLoaded} · mtgch:{" "}
                  {syncSummary.mtgchCardsSynced}
                </div>
                {syncSummary.warnings.length > 0 && (
                  <div className="text-threat-A">
                    {syncSummary.warnings
                      .map((w) => {
                        const msg = t(`warnings.${w.code}`, {
                          defaultValue: t("warnings.UNKNOWN"),
                        });
                        return w.target ? `${msg} (${w.target})` : msg;
                      })
                      .join(" · ")}
                  </div>
                )}
              </div>
            )}
          </section>
        </div>

        {/* Arena ID Lookup Inspector */}
        <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Search className="h-4 w-4 text-accent-trick" />
              <h2 className="text-sm font-semibold">{t("lookup.title")}</h2>
            </div>

            <form
              onSubmit={(e) => void handleLookup(e)}
              className="flex flex-wrap items-center gap-3"
            >
              <label className="flex items-center gap-2 text-xs text-text-secondary cursor-pointer">
                <input
                  type="checkbox"
                  checked={fetchImages}
                  onChange={(e) => setFetchImages(e.target.checked)}
                  className="rounded border-hairline bg-card-bar"
                />
                <span>{t("lookup.fetchImages")}</span>
              </label>

              <input
                type="text"
                value={arenaIdInput}
                onChange={(e) => setArenaIdInput(e.target.value)}
                placeholder={t("lookup.placeholder")}
                className="w-56 rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs tabular-nums text-text-primary placeholder:text-text-secondary focus:border-accent-trick focus:outline-none"
              />

              <button
                type="submit"
                disabled={lookingUp}
                className="rounded-lg bg-accent-trick px-4 py-1.5 text-xs font-semibold text-black transition duration-180 ease-hdt-ease hover:brightness-110 disabled:opacity-50"
              >
                {lookingUp ? t("lookup.searching") : t("lookup.search")}
              </button>
            </form>
          </div>

          {!cardResult ? (
            <div className="rounded-lg border border-hairline bg-card-bar/60 p-6 text-center text-xs text-text-secondary">
              {t("lookup.emptyHint")}
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
              {/* Metadata & Oracle */}
              <div className="lg:col-span-6 space-y-3">
                <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="text-base font-semibold">
                        {displayCardTitle}
                      </div>
                      <div className="text-xs text-text-secondary">
                        {displayCardSubtitleName ? `${displayCardSubtitleName} · ` : ""}
                        {cardResult.setCode} · #
                        <span className="tabular-nums">
                          {cardResult.arenaId}
                        </span>
                      </div>
                    </div>
                    <div className="flex items-center gap-1">
                      {manaTokens.map((sym, idx) => (
                        <i
                          key={`${sym}-${idx}`}
                          className={`ms ms-cost ms-${sym} text-sm`}
                        />
                      ))}
                    </div>
                  </div>

                  <div className="flex flex-wrap gap-2 pt-1 text-xs tabular-nums">
                    <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                      {cardResult.rarity}
                    </span>
                    <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                      {t("lookup.orderMythic")}: {cardResult.orderMythic}
                    </span>
                    <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                      {t("lookup.orderColor")}: {cardResult.orderColor}
                    </span>
                    <span className="rounded-full border border-hairline bg-surface px-2.5 py-0.5 text-text-secondary">
                      {cardResult.isDfc
                        ? t("lookup.dfcYes")
                        : t("lookup.dfcNo")}
                    </span>
                  </div>
                </div>

                <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2 text-xs">
                  <div className="font-semibold text-text-secondary">
                    {t("lookup.zhOracle")}
                  </div>
                  <p className="whitespace-pre-line leading-relaxed text-text-primary">
                    {cardResult.zhText || "—"}
                  </p>
                  {cardResult.typeLineZh && (
                    <div className="text-text-secondary">
                      {cardResult.typeLineZh}
                    </div>
                  )}
                </div>

                <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-2 text-xs">
                  <div className="font-semibold text-text-secondary">
                    {t("lookup.enOracle")}
                  </div>
                  <p className="whitespace-pre-line leading-relaxed text-text-primary">
                    {cardResult.enText || "—"}
                  </p>
                </div>

                {cardResult.isDfc && (
                  <div className="rounded-lg border border-hairline bg-card-bar p-4 space-y-1 text-xs">
                    <div className="font-semibold text-text-secondary">
                      {t("lookup.backOracle")}:{" "}
                      {cardResult.backZhName ?? "—"}
                    </div>
                    <p className="whitespace-pre-line leading-relaxed text-text-primary">
                      {cardResult.backZhText || "—"}
                    </p>
                  </div>
                )}
              </div>

              {/* Cached Local Images rendered via convertFileSrc() */}
              <div className="lg:col-span-6 space-y-3">
                <div className="space-y-1">
                  <div className="text-xs text-text-secondary">
                    {t("lookup.cropLabel")}
                  </div>
                  <CardImageSlot
                    localPath={cardResult.localArtCropPath}
                    alt={`${cardResult.nameEn} crop`}
                    colors={cardResult.colors}
                    emptyLabel={t("lookup.noImage")}
                    aspectClass="h-28 w-full"
                  />
                </div>

                <div className="grid grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <div className="text-xs text-text-secondary">
                      {t("lookup.frontLabel")} ({cardResult.frontImgLang.toUpperCase()})
                    </div>
                    <CardImageSlot
                      localPath={cardResult.localFrontImgPath}
                      alt={cardResult.nameEn}
                      colors={cardResult.colors}
                      emptyLabel={t("lookup.noImage")}
                      aspectClass="aspect-[5/7] w-full"
                    />
                  </div>

                  {cardResult.isDfc && (
                    <div className="space-y-1">
                      <div className="text-xs text-text-secondary">
                        {t("lookup.backLabel")}
                      </div>
                      <CardImageSlot
                        localPath={cardResult.localBackImgPath}
                        alt={`${cardResult.nameEn} back`}
                        colors={cardResult.colors}
                        emptyLabel={t("lookup.noImage")}
                        aspectClass="aspect-[5/7] w-full"
                      />
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}
        </section>
      </main>

      {/* Footer with Required Open Data Attributions */}
      <footer className="border-t border-hairline bg-surface/60 px-6 py-3 text-xs text-text-secondary">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2">
          <span>
            {t("attribution.prefix")} {t("attribution.seventeenLands")} ·{" "}
            {t("attribution.mtgch")}
          </span>
          <span className="tabular-nums">v0.1.0 · Phase 2</span>
        </div>
      </footer>
    </div>
  );
}

function StatusRow({
  label,
  value,
  ok,
  neutral = false,
  mono = false,
}: {
  label: string;
  value: string;
  ok: boolean;
  neutral?: boolean;
  mono?: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-4 rounded-lg border border-hairline bg-card-bar px-3 py-2">
      <span className="text-text-secondary shrink-0">{label}</span>
      <div className="flex items-center gap-1.5 min-w-0">
        {ok ? (
          <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-accent-picked" />
        ) : neutral ? (
          <span className="h-2 w-2 rounded-full bg-text-secondary shrink-0" />
        ) : (
          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-threat-A" />
        )}
        <span
          className={`truncate ${mono ? "font-mono text-[11px]" : ""}`}
          title={value}
        >
          {value}
        </span>
      </div>
    </div>
  );
}

function StatTile({ label, value }: { label: string; value: number }) {
  return (
    <div className="rounded-lg border border-hairline bg-card-bar p-3">
      <div className="text-[11px] text-text-secondary">{label}</div>
      <div className="mt-1 text-lg font-semibold tabular-nums">{value}</div>
    </div>
  );
}
