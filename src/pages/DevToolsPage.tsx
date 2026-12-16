import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ClipboardCopy, FolderOpen, X } from "lucide-react";
import { LimitedDebuggerPanel } from "@/components/dashboard/LimitedDebuggerPanel";
import { MatchDebuggerPanel } from "@/components/dashboard/MatchDebuggerPanel";
import { MetaSnapshotPanel } from "@/components/dashboard/MetaSnapshotPanel";
import { ReplayPanel } from "@/components/dashboard/ReplayPanel";
import { DraftReplayDiagnostics } from "@/components/dashboard/DraftReplayDiagnostics";
import {
  DevToolsControlBar,
  type DevToolsTab,
} from "@/components/dashboard/DevToolsControlBar";
import { DevToolsTelemetryTab } from "@/components/dashboard/DevToolsTelemetryTab";
import { CardLookupPanel } from "@/pages/CardLookupPanel";
import { HealthCheckPanel } from "@/pages/HealthCheckPanel";
import { SyncPanel } from "@/pages/SyncPanel";
import {
  buildDiagnosticsBundle,
  sanitizeDiagnosticsText,
} from "@/lib/devtoolsDiagnostics";
import type { SavedExportFile } from "@/types/tracker";
import {
  clearDevtoolsEvents,
  getDevtoolsEvents,
  recordDevtoolsEvent,
  subscribeDevtoolsEvents,
  type DevtoolsEvent,
  type DevtoolsEventCategory,
} from "@/lib/devtoolsTelemetry";
import { buildScenarioSnapshot } from "@/mock/matchScenarios";
import {
  dispatchOverlayMockControl,
  openExportDir,
  saveExportFile,
} from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

const TAB_STORAGE_KEY = "mtga.devtools.tab";

const TAB_ORDER: DevToolsTab[] = [
  "match",
  "limited",
  "replay",
  "telemetry",
  "diagnostics",
  "meta",
];

function readStoredTab(): DevToolsTab {
  if (typeof window === "undefined") {
    return "match";
  }
  try {
    const value = window.localStorage.getItem(TAB_STORAGE_KEY);
    if (value && TAB_ORDER.includes(value as DevToolsTab)) {
      return value as DevToolsTab;
    }
  } catch {
    // Storage unavailable (browser preview/private mode) -> default tab.
  }
  return "match";
}

function exportTimestamp(): string {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(
    now.getHours()
  )}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
}

interface DevToolsPageProps {
  health: HealthCheckStatus | null;
  dbStats: DbStats | null;
  onRefresh: () => void;
  onDbStatsChange: (stats: DbStats) => void;
  onErrorStateChange: (error: AppError | null) => void;
  overlayOpen: boolean;
  onToggleOverlay: () => void | Promise<void>;
  onEnsureOverlayOpen: () => void | Promise<void>;
}

function sceneForTab(tab: DevToolsTab): "match" | "draft" | null {
  if (tab === "match" || tab === "replay") {
    return "match";
  }
  if (tab === "limited") {
    return "draft";
  }
  // meta / telemetry / diagnostics：纯面板视图，不联动 Overlay Mock 场景。
  return null;
}

export function DevToolsPage({
  health,
  dbStats,
  onRefresh,
  onDbStatsChange,
  onErrorStateChange,
  overlayOpen,
  onToggleOverlay,
  onEnsureOverlayOpen,
}: DevToolsPageProps) {
  const { t, i18n } = useTranslation();
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const activeScene = useLayoutStore((s) => s.activeScene);
  const followFocus = useLayoutStore((s) => s.overlayLayout.followFocus);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const setFollowFocus = useLayoutStore((s) => s.setFollowFocus);
  const dataMode = useMatchStore((s) => s.dataMode);
  const setDataMode = useMatchStore((s) => s.setDataMode);
  const matchState = useMatchStore((s) => s.matchState);
  const developerMode = useSettingsStore((s) => s.developerMode);

  const [tab, setTab] = useState<DevToolsTab>(readStoredTab);
  const [events, setEvents] = useState<DevtoolsEvent[]>(() =>
    getDevtoolsEvents()
  );
  const [eventFilter, setEventFilter] = useState<
    DevtoolsEventCategory | "all"
  >("all");
  const [diagnosticsCopied, setDiagnosticsCopied] = useState(false);
  const [telemetryCopied, setTelemetryCopied] = useState(false);
  const [savedExport, setSavedExport] = useState<SavedExportFile | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const [pathCopied, setPathCopied] = useState(false);

  useEffect(() => {
    if (typeof window === "undefined") {
      return;
    }
    try {
      window.localStorage.setItem(TAB_STORAGE_KEY, tab);
    } catch {
      // Ignore storage failures; tab persistence is a convenience only.
    }
  }, [tab]);

  useEffect(
    () => subscribeDevtoolsEvents(() => setEvents(getDevtoolsEvents())),
    []
  );
  useEffect(() => {
    setEvents(getDevtoolsEvents());
  }, [tab]);

  /** 进入 Mock：应用 standard_start 共享场景（真实 adapt 链路）+ 跨窗口同步。 */
  const enterMockMode = () => {
    const snapshot = buildScenarioSnapshot("standard_start");
    if (snapshot) {
      useMatchStore.getState().applyMockSnapshot(snapshot);
    }
    setDataMode("mock");
    recordDevtoolsEvent("overlay", "enter_mock");
    if (overlayOpen) {
      const scene = sceneForTab(tab) ?? "match";
      void dispatchOverlayMockControl({ action: "set_scene", scene });
      // 仅对局 Tab 才应用对局预设；限制赛 Tab 保持 draft 场景（P2）。
      if (scene === "match") {
        void dispatchOverlayMockControl({
          action: "apply_preset",
          preset: "standard_start",
        });
      }
    }
  };

  const handleModeSwitch = () => {
    if (dataMode === "mock") {
      setDataMode("live");
      recordDevtoolsEvent("overlay", "back_to_live");
      if (overlayOpen) {
        void dispatchOverlayMockControl({
          action: "set_data_mode",
          dataMode: "live",
        });
      }
      return;
    }
    enterMockMode();
  };

  /**
   * Tab 与 Overlay 场景统一联动（Issue #28 全量梳理裁决 §2）：
   * - match → setActiveScene("match")；窗口开则同步 set_scene；无真实对局时同步 mock
   * - limited → setActiveScene("draft")；窗口开则同步 set_scene
   * - telemetry/diagnostics → 只切面板视图
   */
  const syncSceneForTab = (nextTab: DevToolsTab, forceVisible = false) => {
    const scene = sceneForTab(nextTab);
    if (!scene) {
      return;
    }
    setActiveScene(scene);
    if (!overlayOpen && !forceVisible) {
      return;
    }
    void dispatchOverlayMockControl({ action: "set_scene", scene });
    // 回放 Tab 不需要 Mock 对局：回放帧会覆盖悬浮窗视图，保持 live 场景即可。
    if (nextTab !== "replay" && scene === "match") {
      const liveInMatch =
        useMatchStore.getState().liveSnapshot?.inMatch === true;
      if (!liveInMatch) {
        setDataMode("mock");
        void useMatchStore
          .getState()
          .hydrateMockCards(useSettingsStore.getState().preferredArtLang);
      }
    }
  };

  const handleTabChange = (nextTab: DevToolsTab) => {
    setTab(nextTab);
    syncSceneForTab(nextTab);
  };

  const handleToggleOverlay = async () => {
    const wasOpen = overlayOpen;
    await onToggleOverlay();
    if (!wasOpen) {
      // 从隐藏切到显示：「所见即所显」，按当前 Tab 同步一次场景。
      // 注意 await 之后当前闭包里的 overlayOpen 仍是旧值，必须 forceVisible。
      syncSceneForTab(tab, true);
    }
  };

  const buildDiagnostics = () =>
    buildDiagnosticsBundle({
      generatedAt: new Date().toISOString(),
      environment: {
        locale: i18n.language,
        developerMode,
        overlayOpen,
        scene: activeScene === "draft" ? "draft" : "match",
        dataMode,
      },
      stateSummary: {
        inMatch: matchState.inMatch,
        turnNumber: matchState.turnNumber,
        formatLabel: matchState.formatLabel,
        playerLibraryCount: matchState.playerLibraryCount,
        opponentPlayedCount: matchState.opponentPlayed.length,
        opponentRevealedCount: matchState.opponentHandSlots.length,
      },
      events: getDevtoolsEvents(),
      maxEvents: 30,
    });

  const handleCopyDiagnostics = () => {
    const bundle = buildDiagnostics();
    recordDevtoolsEvent("overlay", "copy_diagnostics");
    const clipboard =
      typeof navigator !== "undefined" ? navigator.clipboard : undefined;
    if (!clipboard) {
      return;
    }
    void clipboard.writeText(bundle.markdown).then(
      () => {
        setDiagnosticsCopied(true);
        window.setTimeout(() => setDiagnosticsCopied(false), 1500);
      },
      () => undefined
    );
  };

  const handleSaveExport = async (kind: "diagnostics" | "telemetry") => {
    setExportError(null);
    try {
      const content =
        kind === "diagnostics"
          ? buildDiagnostics().json
          : JSON.stringify(
              getDevtoolsEvents().map((event) => ({
                ...event,
                action: sanitizeDiagnosticsText(event.action),
                detail: event.detail
                  ? sanitizeDiagnosticsText(event.detail)
                  : undefined,
              })),
              null,
              2
            );
      const saved = await saveExportFile(
        `mtga-devtools-${kind}-${exportTimestamp()}.json`,
        content
      );
      if (!saved) {
        throw new Error("export unavailable outside Tauri runtime");
      }
      setSavedExport(saved);
      recordDevtoolsEvent("overlay", `export_${kind}`, saved.fileName);
    } catch (error) {
      setSavedExport(null);
      setExportError(error instanceof Error ? error.message : String(error));
    }
  };

  const handleCopyExportPath = () => {
    if (!savedExport) {
      return;
    }
    const clipboard =
      typeof navigator !== "undefined" ? navigator.clipboard : undefined;
    if (!clipboard) {
      return;
    }
    void clipboard.writeText(savedExport.path).then(
      () => {
        setPathCopied(true);
        window.setTimeout(() => setPathCopied(false), 1500);
      },
      () => undefined
    );
  };

  const handleCopyTelemetry = () => {
    const clipboard =
      typeof navigator !== "undefined" ? navigator.clipboard : undefined;
    if (!clipboard) {
      return;
    }
    void clipboard.writeText(JSON.stringify(getDevtoolsEvents(), null, 2)).then(
      () => {
        setTelemetryCopied(true);
        window.setTimeout(() => setTelemetryCopied(false), 1500);
      },
      () => undefined
    );
  };

  return (
    <div className="space-y-4">
      <DevToolsControlBar
        tab={tab}
        overlayOpen={overlayOpen}
        isEditMode={isEditMode}
        followFocus={followFocus}
        dataMode={dataMode}
        scene={activeScene === "draft" ? "draft" : "match"}
        diagnosticsCopied={diagnosticsCopied}
        onTabChange={handleTabChange}
        onToggleOverlay={handleToggleOverlay}
        onToggleEditMode={() => setEditMode(!isEditMode, true)}
        onToggleFollowFocus={() => setFollowFocus(!followFocus)}
        onModeSwitch={handleModeSwitch}
        onCopyDiagnostics={handleCopyDiagnostics}
        onExportDiagnostics={() => void handleSaveExport("diagnostics")}
      />

      {(savedExport || exportError) && (
        <div className="flex flex-wrap items-center gap-2 rounded-xl border border-hairline bg-surface/70 px-3 py-2 text-[11px]">
          {savedExport ? (
            <>
              <span className="text-text-secondary">
                {t("devtools.export.savedTo")}
              </span>
              <code className="truncate font-mono text-text-primary">
                {savedExport.fileName}
              </code>
              <span className="min-w-0 flex-1 truncate text-text-secondary">
                {savedExport.dir}
              </span>
              <button
                type="button"
                onClick={() => void openExportDir(savedExport.path)}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2 py-1 text-[10px] text-text-secondary hover:text-text-primary"
              >
                <FolderOpen className="h-3 w-3" />
                {t("devtools.export.openFolder")}
              </button>
              <button
                type="button"
                onClick={handleCopyExportPath}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2 py-1 text-[10px] text-text-secondary hover:text-text-primary"
              >
                <ClipboardCopy className="h-3 w-3" />
                {pathCopied
                  ? t("devtools.export.copied")
                  : t("devtools.export.copyPath")}
              </button>
            </>
          ) : (
            <span className="text-threat-S">
              {t("devtools.export.failed")}: {exportError}
            </span>
          )}
          <button
            type="button"
            aria-label={t("devtools.export.dismiss")}
            onClick={() => {
              setSavedExport(null);
              setExportError(null);
            }}
            className="ml-auto rounded p-1 text-text-secondary hover:text-text-primary"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      )}

      {tab === "match" && (
        <MatchDebuggerPanel onEnsureOverlayOpen={onEnsureOverlayOpen} />
      )}
      {tab === "limited" && (
        <LimitedDebuggerPanel onEnsureOverlayOpen={onEnsureOverlayOpen} />
      )}
      {tab === "meta" && <MetaSnapshotPanel />}
      {tab === "replay" && (
        <ReplayPanel onEnsureOverlayOpen={onEnsureOverlayOpen} />
      )}
      {tab === "telemetry" && (
        <DevToolsTelemetryTab
          events={events}
          filter={eventFilter}
          copied={telemetryCopied}
          onFilterChange={setEventFilter}
          onClear={() => clearDevtoolsEvents()}
          onCopy={handleCopyTelemetry}
          onExport={() => void handleSaveExport("telemetry")}
        />
      )}
      {tab === "diagnostics" && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <HealthCheckPanel health={health} onRefresh={onRefresh} />
          <SyncPanel
            dbStats={dbStats}
            onDbStatsChange={onDbStatsChange}
            onErrorStateChange={onErrorStateChange}
          />
          <div className="lg:col-span-2">
            <CardLookupPanel
              onDbStatsChange={onDbStatsChange}
              onErrorStateChange={onErrorStateChange}
            />
          </div>
        </div>
      )}
      <DraftReplayDiagnostics />
    </div>
  );
}
