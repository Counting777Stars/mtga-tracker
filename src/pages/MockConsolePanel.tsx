import {
  Eye,
  Flame,
  Layers,
  Lock,
  RotateCcw,
  Sparkles,
  Unlock,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { dispatchOverlayMockControl } from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";

export interface MockConsolePanelProps {
  overlayOpen: boolean;
  onToggleOverlay: () => void | Promise<void>;
  onEnsureOverlayOpen: () => void;
}

export function MockConsolePanel({
  overlayOpen,
  onToggleOverlay,
  onEnsureOverlayOpen,
}: MockConsolePanelProps) {
  const { t } = useTranslation();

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

  const handleSceneChange = (scene: "match" | "draft") => {
    setActiveScene(scene);
    onEnsureOverlayOpen();
    void dispatchOverlayMockControl({ action: "set_scene", scene });
  };

  const handleLayoutModeChange = (layoutMode: "bottom_deck" | "right_deck") => {
    setDraftLayoutMode(layoutMode);
    onEnsureOverlayOpen();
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

  return (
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
            onClick={() => void onToggleOverlay()}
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
  );
}
