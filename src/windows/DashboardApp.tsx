import { useCallback, useEffect, useRef, useState } from "react";
import { DashboardFooter } from "@/components/dashboard/DashboardFooter";
import { DashboardHeader } from "@/components/dashboard/DashboardHeader";
import { ErrorBanner } from "@/components/dashboard/ErrorBanner";
import {
  getDbStats,
  getLiveMatchSnapshot,
  normalizeAppError,
  onAppNavigate,
  onAppearanceChanged,
  onAppPreferencesChanged,
  onCardsImagesHydrated,
  onCardsRatingsSynced,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onLayoutSaved,
  onMatchUpdate,
  onVisibilityChanged,
  runHealthCheck,
  toggleOverlayWindow,
} from "@/lib/tauri";
import { DashboardSidebar } from "@/components/dashboard/DashboardSidebar";
import { DEFAULT_DASHBOARD_PAGE, isDashboardPage, type DashboardPage } from "@/lib/dashboardNav";
import { HomePage } from "@/pages/HomePage";
import { LimitedPage } from "@/pages/LimitedPage";
import { MatchesPage } from "@/pages/MatchesPage";
import { DevToolsPage } from "@/pages/DevToolsPage";
import { SettingsPage } from "@/pages/SettingsPage";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { exitApp } from "@/lib/tauri";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

export function DashboardApp() {
  const locale = useSettingsStore((s) => s.locale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const settingsHydrated = useSettingsStore((s) => s.hydrated);
  const setLocale = useSettingsStore((s) => s.setLocale);
  const setPreferredArtLang = useSettingsStore((s) => s.setPreferredArtLang);
  const showOverlayOnStart = useSettingsStore((s) => s.showOverlayOnStart);
  const lastSaveError = useSettingsStore((s) => s.lastSaveError);
  const clearLastSaveError = useSettingsStore((s) => s.clearLastSaveError);
  const developerMode = useSettingsStore((s) => s.developerMode);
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
  const [activePage, setActivePage] = useState<DashboardPage>(DEFAULT_DASHBOARD_PAGE);
  useEffect(() => {
    if (activePage === "devtools" && !developerMode) {
      setActivePage("settings");
    }
  }, [activePage, developerMode]);

  const hydrateAppearance = useAppearanceStore((s) => s.hydrateAppearance);
  const applyAppearanceFromEvent = useAppearanceStore(
    (s) => s.applyAppearanceFromEvent
  );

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
    void hydrateAppearance();
    const unlisteners = [
      onEditModeChanged((ev) => setEditMode(ev.isEditMode, false)),
      onDraftCalibrationSaved((cal) => applyDraftCalibrationFromEvent(cal)),
      onLayoutSaved((layout) => applyOverlayLayoutFromEvent(layout)),
      onVisibilityChanged((ev) => setOverlayOpen(ev.visible)),
      onAppPreferencesChanged((prefs) => applyPreferencesFromEvent(prefs)),
      onAppNavigate((page) => {
        if (isDashboardPage(page)) {
          setActivePage(page);
        }
      }),
      onAppearanceChanged((payload) => applyAppearanceFromEvent(payload)),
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
      onCardsRatingsSynced((setCode) => {
        void useMatchStore.getState().refreshRatingsForSet(setCode);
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
    hydrateAppearance,
    applyAppearanceFromEvent,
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

  const handleEnsureOverlayOpen = async () => {
    try {
      const next = await toggleOverlayWindow(true);
      setOverlayOpen(next);
    } catch (err) {
      setErrorState(normalizeAppError(err));
    }
  };

  return (
    <div className="min-h-screen bg-dashboard text-text-primary flex flex-col">
      <DashboardHeader
        locale={locale}
        preferredArtLang={preferredArtLang}
        onToggleLocale={handleToggleLocale}
        onToggleArtLanguage={handleToggleArtLanguage}
        onToggleOverlay={handleToggleOverlay}
        showOverlayOnStart={showOverlayOnStart}
        onToggleShowOnStart={handleToggleShowOnStart}
        onExit={handleExit}
      />

      <div className="mx-auto flex w-full max-w-6xl flex-1 items-start gap-6 p-6">
        <DashboardSidebar page={activePage} onNavigate={setActivePage} />

        <main className="min-w-0 flex-1 space-y-6">
          {errorState && <ErrorBanner error={errorState} />}
          {lastSaveError && (
            <div onClick={clearLastSaveError} role="presentation">
              <ErrorBanner error={lastSaveError} />
            </div>
          )}

          {activePage === "home" && (
            <HomePage
              health={health}
              dbStats={dbStats}
              onRefresh={refreshDiagnostics}
              onDbStatsChange={setDbStats}
              onErrorStateChange={setErrorState}
              overlayOpen={overlayOpen}
              onToggleOverlay={handleToggleOverlay}
              onEnsureOverlayOpen={handleEnsureOverlayOpen}
            />
          )}
          {activePage === "matches" && <MatchesPage />}
          {activePage === "limited" && <LimitedPage />}
          {activePage === "settings" && <SettingsPage />}
          {activePage === "devtools" && developerMode && (
            <DevToolsPage
              health={health}
              dbStats={dbStats}
              onRefresh={refreshDiagnostics}
              onDbStatsChange={setDbStats}
              onErrorStateChange={setErrorState}
              overlayOpen={overlayOpen}
              onToggleOverlay={handleToggleOverlay}
              onEnsureOverlayOpen={handleEnsureOverlayOpen}
            />
          )}
        </main>
      </div>

      <DashboardFooter />
    </div>
  );
}
