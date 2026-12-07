import { useCallback, useEffect, useState } from "react";
import { DashboardFooter } from "@/components/dashboard/DashboardFooter";
import { DashboardHeader } from "@/components/dashboard/DashboardHeader";
import { ErrorBanner } from "@/components/dashboard/ErrorBanner";
import {
  getDbStats,
  normalizeAppError,
  onAppPreferencesChanged,
  onDraftCalibrationSaved,
  onEditModeChanged,
  onLayoutSaved,
  onVisibilityChanged,
  runHealthCheck,
  toggleOverlayWindow,
} from "@/lib/tauri";
import { CardLookupPanel } from "@/pages/CardLookupPanel";
import { HealthCheckPanel } from "@/pages/HealthCheckPanel";
import { MockConsolePanel } from "@/pages/MockConsolePanel";
import { SyncPanel } from "@/pages/SyncPanel";
import { useLayoutStore } from "@/stores/layoutStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

export function DashboardApp() {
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

  const handleToggleLocale = () => {
    setLocale(locale === "zh-CN" ? "en-US" : "zh-CN");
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
