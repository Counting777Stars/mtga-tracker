import { MatchHistory } from "@/components/dashboard/MatchHistory";
import { DashboardPreview } from "@/components/dashboard/DashboardPreview";
import { PlayerEntries, LimitedSwitcher, type LimitedView } from "@/components/dashboard/PlayerHub";
import { DraftHistory } from "@/components/dashboard/DraftHistory";
import type { HistorySession } from "@/lib/tauri";
import { useLiveDraftBridge } from "@/lib/useLiveDraftBridge";
import { useDraftStore } from "@/stores/draftStore";
import { useCallback, useEffect, useRef, useState } from "react";
import { GuestServices, ServiceButtons, type ServiceView } from "@/components/dashboard/GuestServices";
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
import {
  loadRememberedLimitedState,
  saveRememberedLimitedState,
} from "@/lib/limitedNavMemory";
import { HomePage } from "@/pages/HomePage";
import { LimitedPage } from "@/pages/LimitedPage";
import { useTranslation } from "react-i18next";
import { SettingsPage } from "@/pages/SettingsPage";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { exitApp } from "@/lib/tauri";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

export function DashboardApp() {
  const { t } = useTranslation();
  const locale = useSettingsStore((s) => s.locale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const settingsHydrated = useSettingsStore((s) => s.hydrated);
  const setLocale = useSettingsStore((s) => s.setLocale);
  const setPreferredArtLang = useSettingsStore((s) => s.setPreferredArtLang);
  const showOverlayOnStart = useSettingsStore((s) => s.showOverlayOnStart);
  const lastSaveError = useSettingsStore((s) => s.lastSaveError);
  const clearLastSaveError = useSettingsStore((s) => s.clearLastSaveError);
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
  const [service, setService] = useState<ServiceView | null>(null);
  const [activePage, setActivePage] = useState<DashboardPage>(DEFAULT_DASHBOARD_PAGE);
  const liveDraft = useLiveDraftBridge();
  const initialLimited = useRef(loadRememberedLimitedState());
  const [view, setView] = useState<LimitedView>(initialLimited.current.view);
  const [draftHistoryOpen, setDraftHistoryOpen] = useState<boolean>(initialLimited.current.history);
  const [picksVisited, setPicksVisited] = useState(false);
  const [builderVisited, setBuilderVisited] = useState(false);
  const positions = useRef(new Map<string, number>());
  const [recentMatch, setRecentMatch] = useState<string>();
  const [draftTarget, setDraftTarget] = useState<{ id: string; tab: "picks" | "matches" } | null>(null);
  const consumeDraftTarget = useCallback(() => setDraftTarget(null), []);
  const [draftReturn, setDraftReturn] = useState<{ id: string; tab: "picks" | "matches" } | null>(null);
  const [incoming, setIncoming] = useState<HistorySession | null>(null);
  const consume = useCallback(() => setIncoming(null), []);
  useEffect(() => {
    saveRememberedLimitedState({ view, history: draftHistoryOpen });
  }, [view, draftHistoryOpen]);
  useEffect(() => {
    if (activePage !== "limited") return;
    if (view === "picks") setPicksVisited(true);
    if (view === "build") setBuilderVisited(true);
  }, [activePage, view]);
  const navigate = useCallback((page: DashboardPage, target?: LimitedView) => {
    if (page === "devtools") return;
    if (page !== "matches") {
      setRecentMatch(undefined);
      setDraftReturn(null);
    }
    setService(null);
    if (page === "limited" && target !== undefined) {
      setView(target);
    }
    setActivePage(page);
    window.scrollTo(0, 0);
  }, []);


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
          navigate(page);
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
        useDraftStore.getState().hydrateCards(items);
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
    navigate,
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
    if (hydratedArtLangRef.current !== preferredArtLang) {
      void useDraftStore.getState().refreshCardsForLang(preferredArtLang);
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
      <div className="flex flex-wrap items-center justify-end border-b border-hairline bg-surface">
        <div className="min-w-0 flex-[1_1_680px]">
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
        </div>
        <ServiceButtons view={service} onOpen={(next) => {
          setService(next);
          window.scrollTo(0, 0);
        }} />
      </div>

      <div className="mx-auto flex w-full max-w-[1600px] flex-1 items-start gap-4 p-3 xl:gap-6 xl:p-6">
        <aside className="w-44 shrink-0 space-y-4">
          <DashboardSidebar page={activePage} onNavigate={navigate} />
          {activePage !== "home" && <div className="space-y-1 text-xs">
            <p className="px-3 text-text-secondary">{t("playerHub.shortcuts")}</p>
            {(["tracker","picks","build"] as const).map(key =>
              <button key={key} type="button" className="block w-full rounded-lg p-3 text-left hover:bg-surface hover:text-accent-trick"
                onClick={() => key === "tracker" ? navigate("matches") : navigate("limited",key)}>{t("playerHub."+key)}</button>)}
          </div>}
        </aside>

        <main className="min-w-0 flex-1">
          <DashboardPreview route={service ?? activePage + "/" + view}>
          {service && <GuestServices view={service} onBack={() => setService(null)}
            onGo={(key) => {
              if (key === "settings" || key === "tracker") navigate(key === "tracker" ? "matches" : "settings");
              else navigate("limited", key);
            }} />}
          <div hidden={service !== null} className="space-y-6">
          {errorState && <ErrorBanner error={errorState} />}
          {lastSaveError && (
            <div onClick={clearLastSaveError} role="presentation">
              <ErrorBanner error={lastSaveError} />
            </div>
          )}

          {activePage === "home" && (
            <PlayerEntries openMatch={id=>{setRecentMatch(id);navigate("matches")}} choose={row=>{setIncoming(row);navigate("limited","build")}} live={liveDraft} onTracker={() => navigate("matches")} onOpen={(target) => navigate("limited", target)} />
          )}
          {(activePage === "home" || activePage === "matches") && (
            <HomePage tracker={activePage === "matches"}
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
          {activePage === "matches" && (
            <MatchHistory
              initial={recentMatch}
              onBackToDraft={
                draftReturn
                  ? () => {
                      const target = draftReturn;
                      setDraftReturn(null);
                      setDraftTarget(target);
                      navigate("limited", "picks");
                    }
                  : undefined
              }
            />
          )}
          {activePage === "limited" && (
            <LimitedSwitcher view={view} onOpen={(target) => navigate("limited", target)} />
          )}
          {picksVisited && (
            <div hidden={activePage !== "limited" || view !== "picks"}>
              <DraftHistory live={liveDraft}
                positions={positions.current} initialDraft={draftTarget} consumeInitialDraft={consumeDraftTarget}
                historyMode={draftHistoryOpen} onHistoryModeChange={setDraftHistoryOpen}
                openMatch={(matchId, draftId)=>{
                  setDraftReturn({ id: draftId, tab: "matches" });
                  setRecentMatch(matchId);
                  navigate("matches");
                }} build={session => {
                  setIncoming(session);
                  navigate("limited", "build");
                }} />
            </div>
          )}
          {builderVisited && (
            <div hidden={activePage !== "limited" || view !== "build"}>
              <LimitedPage active={activePage === "limited" && view === "build"} incoming={incoming} consume={consume} />
            </div>
          )}
          {activePage === "settings" && <SettingsPage />}
          </div>
          </DashboardPreview>
        </main>
      </div>

      <DashboardFooter />
    </div>
  );
}
