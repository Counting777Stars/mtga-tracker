import { useCallback, useEffect, useRef, useState } from "react";
import { DashboardFooter } from "@/components/dashboard/DashboardFooter";
import { DashboardHeader } from "@/components/dashboard/DashboardHeader";
import { ErrorBanner } from "@/components/dashboard/ErrorBanner";
import {
  getDbStats,
  getLiveMatchSnapshot,
  normalizeAppError,
  onAppPreferencesChanged,
  onCardsImagesHydrated,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onLayoutSaved,
  onMatchUpdate,
  onVisibilityChanged,
  runHealthCheck,
  toggleOverlayWindow,
} from "@/lib/tauri";
import { CardLookupPanel } from "@/pages/CardLookupPanel";
import { HealthCheckPanel } from "@/pages/HealthCheckPanel";
import { MockConsolePanel } from "@/pages/MockConsolePanel";
import { SyncPanel } from "@/pages/SyncPanel";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { exitApp } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

export function DashboardApp() {
  const locale = useSettingsStore((s) => s.locale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const settingsHydrated = useSettingsStore((s) => s.hydrated);
  const setLocale = useSettingsStore((s) => s.setLocale);
  const setPreferredArtLang = useSettingsStore((s) => s.setPreferredArtLang);
  const openManaCapsule = useSettingsStore((s) => s.openManaCapsule);
  const setOpenManaCapsule = useSettingsStore((s) => s.setOpenManaCapsule);
  const showOverlayOnStart = useSettingsStore((s) => s.showOverlayOnStart);
  const setShowOverlayOnStart = useSettingsStore((s) => s.setShowOverlayOnStart);
  const hydratePreferences = useSettingsStore((s) => s.hydratePreferences);
  const applyPreferencesFromEvent = useSettingsStore(
    (s) => s.applyPreferencesFromEvent
  );
  const hydratedArtLangRef = useRef<"zh" | "en" | null>(null);

  const [health, setHealth] = useState<HealthCheckStatus | null>(null);
  const [dbStats, setDbStats] = useState<DbStats | null>(null);
  const [errorState, setErrorState] = useState<AppError | null>(null);
  const [overlayOpen, setOverlayOpen] = useState(false);

  const setEditMode = useLayoutStore((s) => s.setEditMode);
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
      onMatchUpdate((snapshot) => {
        const store = useMatchStore.getState();
        store.applyMatchUpdate(snapshot);
        store.ensureCards([
          ...snapshot.playerDeck.map((count) => count.arenaId),
          ...snapshot.opponentPlayed.map((count) => count.arenaId),
          ...snapshot.opponentRevealedHandGrpIds,
          ...snapshot.opponentOpenManaLandGrpIds,
        ]);
      }),
      onCardsImagesHydrated((items) => {
        useMatchStore.getState().hydrateCards(items);
      }),
    ];
    // 启动竞态兜底：首帧广播可能早于本 WebView 注册监听。
    void useMatchStore.getState().loadDeckView();
    void getLiveMatchSnapshot()
      .then((snapshot) => useMatchStore.getState().applyMatchUpdate(snapshot))
      .catch(() => undefined);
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

  useEffect(() => {
    if (!settingsHydrated) {
      return;
    }
    if (hydratedArtLangRef.current === null) {
      hydratedArtLangRef.current = preferredArtLang;
      return;
    }
    if (hydratedArtLangRef.current === preferredArtLang) {
      return;
    }
    // 卡牌语言切换：只对已见 id 重取一次；locale 变化不会进入本 effect。
    hydratedArtLangRef.current = preferredArtLang;
    void useMatchStore.getState().refreshCardsForLang(preferredArtLang);
  }, [settingsHydrated, preferredArtLang]);

  const handleToggleLocale = () => {
    setLocale(locale === "zh-CN" ? "en-US" : "zh-CN");
  };

  const handleToggleArtLanguage = () => {
    setPreferredArtLang(preferredArtLang === "zh" ? "en" : "zh");
  };

  const handleToggleManaCapsule = () => {
    setOpenManaCapsule(!openManaCapsule);
  };

  const handleToggleShowOnStart = () => {
    setShowOverlayOnStart(!showOverlayOnStart);
  };

  const handleExit = () => {
    void exitApp();
  };

  const handleToggleOverlay = async () => {
    try {
      const next = await toggleOverlayWindow(!overlayOpen);
      setOverlayOpen(next);
    } catch (err) {
      setErrorState(normalizeAppError(err));
    }
  };

  const handleEnsureOverlayOpen = () => {
    setOverlayOpen(true);
  };

  return (
    <div className="min-h-screen bg-dashboard text-text-primary flex flex-col">
      <DashboardHeader
        locale={locale}
        preferredArtLang={preferredArtLang}
        onToggleLocale={handleToggleLocale}
        onToggleArtLanguage={handleToggleArtLanguage}
        onToggleOverlay={handleToggleOverlay}
        openManaCapsule={openManaCapsule}
        onToggleManaCapsule={handleToggleManaCapsule}
        showOverlayOnStart={showOverlayOnStart}
        onToggleShowOnStart={handleToggleShowOnStart}
        onExit={handleExit}
      />

      <main className="mx-auto w-full max-w-6xl flex-1 space-y-6 p-6">
        {errorState && <ErrorBanner error={errorState} />}

        {/* Phase 2 Offline Mock Overlay Visual Inspection Console */}
        <MockConsolePanel
          overlayOpen={overlayOpen}
          onToggleOverlay={handleToggleOverlay}
          onEnsureOverlayOpen={handleEnsureOverlayOpen}
        />

        {/* Diagnostics Grid */}
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
          <HealthCheckPanel health={health} onRefresh={refreshDiagnostics} />
          <SyncPanel
            dbStats={dbStats}
            onDbStatsChange={setDbStats}
            onErrorStateChange={setErrorState}
          />
        </div>

        {/* Arena ID Lookup Inspector */}
        <CardLookupPanel
          onDbStatsChange={setDbStats}
          onErrorStateChange={setErrorState}
        />
      </main>

      <DashboardFooter />
    </div>
  );
}
