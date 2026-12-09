import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Activity,
  Bug,
  ClipboardCopy,
  Database,
  Eye,
  EyeOff,
  Layers,
  Lock,
  Sparkles,
  Swords,
  Unlock,
} from "lucide-react";
import { LimitedDebuggerPanel } from "@/components/dashboard/LimitedDebuggerPanel";
import { MatchDebuggerPanel } from "@/components/dashboard/MatchDebuggerPanel";
import { CardLookupPanel } from "@/pages/CardLookupPanel";
import { HealthCheckPanel } from "@/pages/HealthCheckPanel";
import { SyncPanel } from "@/pages/SyncPanel";
import { dispatchOverlayMockControl } from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { AppError, DbStats, HealthCheckStatus } from "@/types/tracker";

type DevToolsTab = "match" | "limited" | "telemetry" | "diagnostics";

const TAB_STORAGE_KEY = "mtga.devtools.tab";
const TAB_ORDER: DevToolsTab[] = [
  "match",
  "limited",
  "telemetry",
  "diagnostics",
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

const TAB_META: {
  tab: DevToolsTab;
  labelKey: string;
  icon: typeof Bug;
}[] = [
  { tab: "match", labelKey: "devtools.tabs.match", icon: Swords },
  { tab: "limited", labelKey: "devtools.tabs.limited", icon: Sparkles },
  { tab: "telemetry", labelKey: "devtools.tabs.telemetry", icon: Activity },
  {
    tab: "diagnostics",
    labelKey: "devtools.tabs.diagnostics",
    icon: Database,
  },
];

function sceneForTab(tab: DevToolsTab): "match" | "draft" | null {
  if (tab === "match") {
    return "match";
  }
  if (tab === "limited") {
    return "draft";
  }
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
  const { t } = useTranslation();
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const activeScene = useLayoutStore((s) => s.activeScene);
  const followFocus = useLayoutStore((s) => s.overlayLayout.followFocus);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const setFollowFocus = useLayoutStore((s) => s.setFollowFocus);
  const dataMode = useMatchStore((s) => s.dataMode);
  const setDataMode = useMatchStore((s) => s.setDataMode);

  const [tab, setTab] = useState<DevToolsTab>(readStoredTab);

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

  /** 进入 Mock：本地切 mock + 水合卡牌；若窗口已开，按当前 Tab 同步场景。 */
  const enterMockMode = () => {
    setDataMode("mock");
    void useMatchStore
      .getState()
      .hydrateMockCards(useSettingsStore.getState().preferredArtLang);
    if (overlayOpen) {
      const scene = sceneForTab(tab) ?? "match";
      void dispatchOverlayMockControl({ action: "set_scene", scene });
    }
  };

  const handleModeSwitch = () => {
    if (dataMode === "mock") {
      setDataMode("live");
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
    if (scene === "match") {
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

  return (
    <div className="space-y-4">
      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
              <Bug className="h-4 w-4 text-accent-pro" />
              {t("devtools.title")}
            </h2>
            <p className="mt-1 text-xs text-text-secondary">
              {t("devtools.subtitle")}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex flex-wrap items-center gap-2 rounded-lg border border-hairline bg-card-bar/50 px-2.5 py-1 text-[10px] text-text-secondary">
              <span className="flex items-center gap-1">
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    overlayOpen ? "bg-accent-picked" : "bg-white/30"
                  }`}
                />
                {overlayOpen
                  ? t("devtools.status.overlayShown")
                  : t("devtools.status.overlayHidden")}
              </span>
              <span>·</span>
              <span>
                {t("devtools.status.scene")}:{" "}
                {activeScene === "draft"
                  ? t("devtools.status.sceneDraft")
                  : t("devtools.status.sceneMatch")}
              </span>
              <span>·</span>
              <span>
                {t("devtools.status.mode")}: {dataMode.toUpperCase()}
              </span>
            </div>
            <button
              type="button"
              onClick={() => void handleToggleOverlay()}
              className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-[11px] ${
                overlayOpen
                  ? "border-accent-trick/40 bg-accent-trick/10 text-accent-trick"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {overlayOpen ? (
                <EyeOff className="h-3 w-3" />
              ) : (
                <Eye className="h-3 w-3" />
              )}
              {overlayOpen
                ? t("devtools.controls.hideOverlay")
                : t("devtools.controls.showOverlay")}
            </button>
            <button
              type="button"
              onClick={() => setEditMode(!isEditMode, true)}
              className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-[11px] ${
                isEditMode
                  ? "border-edit-mode bg-accent-trick/20 text-accent-trick"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {isEditMode ? (
                <Unlock className="h-3 w-3" />
              ) : (
                <Lock className="h-3 w-3" />
              )}
              {isEditMode
                ? t("devtools.controls.editModeOn")
                : t("devtools.controls.editMode")}
            </button>
            <button
              type="button"
              onClick={() => setFollowFocus(!followFocus)}
              className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-[11px] ${
                followFocus
                  ? "border-accent-picked/40 bg-accent-picked/10 text-accent-picked"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              <Layers className="h-3 w-3" />
              {t("devtools.controls.followFocus")}
            </button>
            <button
              type="button"
              onClick={handleModeSwitch}
              className="rounded-lg border border-accent-trick/40 bg-accent-trick/10 px-2.5 py-1 text-[11px] text-accent-trick"
            >
              {dataMode === "mock"
                ? t("devtools.controls.backToLive")
                : t("devtools.controls.enterMock")}
            </button>
            <button
              type="button"
              disabled
              title={t("devtools.controls.diagnosticsSoon")}
              className="inline-flex cursor-not-allowed items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary opacity-50"
            >
              <ClipboardCopy className="h-3 w-3" />
              {t("devtools.controls.copyDiagnostics")}
            </button>
          </div>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-1 border-t border-hairline pt-3">
          {TAB_META.map((item) => {
            const Icon = item.icon;
            const active = item.tab === tab;
            return (
              <button
                key={item.tab}
                type="button"
                onClick={() => handleTabChange(item.tab)}
                className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs transition duration-180 ease-hdt-ease ${
                  active
                    ? "bg-accent-trick/15 font-medium text-accent-trick ring-1 ring-inset ring-accent-trick/30"
                    : "text-text-secondary hover:bg-white/5 hover:text-text-primary"
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {t(item.labelKey)}
              </button>
            );
          })}
        </div>
      </section>

      {tab === "match" && (
        <MatchDebuggerPanel onEnsureOverlayOpen={onEnsureOverlayOpen} />
      )}
      {tab === "limited" && (
        <LimitedDebuggerPanel onEnsureOverlayOpen={onEnsureOverlayOpen} />
      )}
      {tab === "telemetry" && (
        <section className="rounded-xl border border-dashed border-hairline bg-surface/40 p-6">
          <h3 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
            <Activity className="h-4 w-4 text-accent-trick" />
            {t("devtools.telemetry.title")}
          </h3>
          <p className="mt-2 text-xs leading-relaxed text-text-secondary">
            {t("devtools.telemetry.hint")}
          </p>
        </section>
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
    </div>
  );
}
