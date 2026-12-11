import { useTranslation } from "react-i18next";
import {
  Activity,
  Bug,
  ClipboardCopy,
  Cloud,
  Database,
  Download,
  Eye,
  EyeOff,
  History,
  Layers,
  Lock,
  Sparkles,
  Swords,
  Unlock,
} from "lucide-react";

export type DevToolsTab =
  | "match"
  | "limited"
  | "replay"
  | "telemetry"
  | "diagnostics"
  | "meta";

const TAB_META: {
  tab: DevToolsTab;
  labelKey: string;
  icon: typeof Bug;
}[] = [
  { tab: "match", labelKey: "devtools.tabs.match", icon: Swords },
  { tab: "limited", labelKey: "devtools.tabs.limited", icon: Sparkles },
  { tab: "replay", labelKey: "devtools.tabs.replay", icon: History },
  { tab: "telemetry", labelKey: "devtools.tabs.telemetry", icon: Activity },
  {
    tab: "diagnostics",
    labelKey: "devtools.tabs.diagnostics",
    icon: Database,
  },
  { tab: "meta", labelKey: "devtools.tabs.meta", icon: Cloud },
];

interface DevToolsControlBarProps {
  tab: DevToolsTab;
  overlayOpen: boolean;
  isEditMode: boolean;
  followFocus: boolean;
  dataMode: "live" | "mock";
  scene: "match" | "draft";
  diagnosticsCopied: boolean;
  onTabChange: (tab: DevToolsTab) => void;
  onToggleOverlay: () => void | Promise<void>;
  onToggleEditMode: () => void;
  onToggleFollowFocus: () => void;
  onModeSwitch: () => void;
  onCopyDiagnostics: () => void;
  onExportDiagnostics: () => void;
}

/** 调试台顶部公共控制条（单一来源；Issue #28 全量梳理裁决 §3）。 */
export function DevToolsControlBar({
  tab,
  overlayOpen,
  isEditMode,
  followFocus,
  dataMode,
  scene,
  diagnosticsCopied,
  onTabChange,
  onToggleOverlay,
  onToggleEditMode,
  onToggleFollowFocus,
  onModeSwitch,
  onCopyDiagnostics,
  onExportDiagnostics,
}: DevToolsControlBarProps) {
  const { t } = useTranslation();

  return (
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
              {scene === "draft"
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
            onClick={() => void onToggleOverlay()}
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
            onClick={onToggleEditMode}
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
            onClick={onToggleFollowFocus}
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
            onClick={onModeSwitch}
            className="rounded-lg border border-accent-trick/40 bg-accent-trick/10 px-2.5 py-1 text-[11px] text-accent-trick"
          >
            {dataMode === "mock"
              ? t("devtools.controls.backToLive")
              : t("devtools.controls.enterMock")}
          </button>
          <button
            type="button"
            onClick={onCopyDiagnostics}
            title={t("devtools.controls.diagnosticsHint")}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
          >
            <ClipboardCopy className="h-3 w-3" />
            {diagnosticsCopied
              ? t("devtools.controls.diagnosticsCopied")
              : t("devtools.controls.copyDiagnostics")}
          </button>
          <button
            type="button"
            onClick={onExportDiagnostics}
            title={t("devtools.controls.diagnosticsHint")}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
          >
            <Download className="h-3 w-3" />
            {t("devtools.controls.exportDiagnostics")}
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
              onClick={() => onTabChange(item.tab)}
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
  );
}
