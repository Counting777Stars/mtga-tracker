import { useTranslation } from "react-i18next";
import { Grid3x3, RotateCcw, Sparkles } from "lucide-react";
import { dispatchOverlayMockControl } from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";

interface LimitedDebuggerPanelProps {
  onEnsureOverlayOpen: () => void | Promise<void>;
}

/**
 * 限制赛调试台（Issue #28 A1：收编原 P2 MockConsolePanel 的轮抓能力）。
 * 剥离对局相关按钮（模拟抽牌/炸弹/对局重置/对局场景），只保留轮抓场景、
 * 布局模式、框选高亮与重置；17Lands / 牌池 / 抓位观察槽位为 Phase 4 占位。
 */
export function LimitedDebuggerPanel({
  onEnsureOverlayOpen,
}: LimitedDebuggerPanelProps) {
  const { t } = useTranslation();
  const activeScene = useLayoutStore((s) => s.activeScene);
  const draftCalibration = useLayoutStore((s) => s.draftCalibration);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setDraftLayoutMode = useLayoutStore((s) => s.setDraftLayoutMode);
  const setFrameHighlightMode = useLayoutStore(
    (s) => s.setFrameHighlightMode
  );

  const ensureOverlay = async () => {
    await onEnsureOverlayOpen();
  };

  const handleDraftScene = async () => {
    setActiveScene("draft");
    await ensureOverlay();
    void dispatchOverlayMockControl({ action: "set_scene", scene: "draft" });
  };

  const handleLayoutMode = async (layoutMode: "bottom_deck" | "right_deck") => {
    setDraftLayoutMode(layoutMode);
    await ensureOverlay();
    void dispatchOverlayMockControl({ action: "set_layout_mode", layoutMode });
  };

  const handleFrameMode = (frameMode: "top3" | "top1" | "off") => {
    setFrameHighlightMode(frameMode);
    void dispatchOverlayMockControl({ action: "set_frame_mode", frameMode });
  };

  const handleReset = () => {
    setActiveScene("draft");
    void dispatchOverlayMockControl({ action: "reset_mock" });
  };

  const placeholders = [
    t("devtools.limited.placeholder1"),
    t("devtools.limited.placeholder2"),
    t("devtools.limited.placeholder3"),
  ];

  return (
    <section className="space-y-3 rounded-xl border border-hairline bg-card-bar/40 p-3">
      <div>
        <div className="flex items-center gap-2">
          <Sparkles className="h-4 w-4 text-accent-picked" />
          <h3 className="text-xs font-semibold text-text-primary">
            {t("devtools.limited.title")}
          </h3>
        </div>
        <p className="mt-0.5 text-[11px] leading-relaxed text-text-secondary">
          {t("devtools.limited.desc")}
        </p>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={() => void handleDraftScene()}
          className={`rounded-lg border px-2.5 py-1 text-[11px] ${
            activeScene === "draft"
              ? "border-accent-picked/60 bg-accent-picked/15 text-accent-picked"
              : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
          }`}
        >
          {t("devtools.limited.sceneDraft")}
        </button>
        <span className="mx-1 h-4 w-px bg-hairline" />
        {(["bottom_deck", "right_deck"] as const).map((mode) => (
          <button
            key={mode}
            type="button"
            onClick={() => void handleLayoutMode(mode)}
            className={`rounded-lg border px-2.5 py-1 text-[11px] ${
              draftCalibration.activeMode === mode
                ? "border-accent-trick/70 bg-accent-trick/10 text-text-primary"
                : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
            }`}
          >
            {mode === "bottom_deck"
              ? t("devtools.limited.layoutBottom")
              : t("devtools.limited.layoutRight")}
          </button>
        ))}
        <span className="mx-1 h-4 w-px bg-hairline" />
        {(["top3", "top1", "off"] as const).map((mode) => (
          <button
            key={mode}
            type="button"
            onClick={() => handleFrameMode(mode)}
            className={`rounded-lg border px-2.5 py-1 text-[11px] ${
              draftCalibration.frameHighlightMode === mode
                ? "border-accent-pro/70 bg-accent-pro/10 text-accent-pro"
                : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
            }`}
          >
            {mode === "top3"
              ? t("devtools.limited.frameTop3")
              : mode === "top1"
                ? t("devtools.limited.frameTop1")
                : t("devtools.limited.frameOff")}
          </button>
        ))}
        <span className="mx-1 h-4 w-px bg-hairline" />
        <button
          type="button"
          onClick={handleReset}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          <RotateCcw className="h-3 w-3" />
          {t("devtools.limited.reset")}
        </button>
      </div>

      <div className="grid gap-2 md:grid-cols-3">
        {placeholders.map((label) => (
          <div
            key={label}
            className="rounded-lg border border-dashed border-hairline bg-card-bar/40 p-3"
          >
            <div className="flex items-center gap-1.5 text-[11px] font-medium text-text-secondary">
              <Grid3x3 className="h-3 w-3 text-accent-pro" />
              {label}
            </div>
            <p className="mt-1 text-[10px] leading-relaxed text-text-secondary/80">
              {t("devtools.limited.placeholderHint")}
            </p>
          </div>
        ))}
      </div>
    </section>
  );
}
