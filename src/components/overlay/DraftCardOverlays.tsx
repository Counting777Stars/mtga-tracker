import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { LayoutDashboard, Lock, RotateCcw, Sparkles } from "lucide-react";
import {
  buildCardRadialGradient,
  getDisplayFrontName,
} from "@/components/card/colorStyle";
import { ManaCost } from "@/components/card/ManaCost";
import { showDashboardWindow, toAssetUrl } from "@/lib/tauri";
import { sortPackCardsMtgaOrder } from "@/mock/mockData";
import { useDraftStore } from "@/stores/draftStore";
import { registerHoverTarget, unregisterHoverTarget } from "@/stores/hoverStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { DraftPickCandidate, LogicalRect } from "@/types/tracker";

function DraftPackCardSlot({
  candidate,
  rect,
  frameClass,
  showRankGlow,
  showBackdrop,
}: {
  candidate: DraftPickCandidate;
  rect: LogicalRect;
  frameClass: string;
  showRankGlow: boolean;
  showBackdrop: boolean;
}) {
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const slotRef = useRef<HTMLDivElement | null>(null);
  const [failedFrontPath, setFailedFrontPath] = useState<string | null>(null);
  const hoverId = `draft-pack-${candidate.card.arenaId}`;
  const frontArtFailed =
    failedFrontPath !== null && failedFrontPath === candidate.card.localFrontImgPath;
  const frontArtUrl =
    showBackdrop && !frontArtFailed
      ? toAssetUrl(candidate.card.localFrontImgPath)
      : null;

  useEffect(() => {
    const el = slotRef.current;
    if (!el) {
      return;
    }
    registerHoverTarget(hoverId, el, {
      id: hoverId,
      card: candidate.card,
      context: "draft",
      draftCandidate: candidate,
    });
    return () => {
      unregisterHoverTarget(hoverId);
    };
  }, [hoverId, candidate]);

  const gihPct =
    candidate.card.limitedRating?.gihWr != null
      ? `${Math.round(candidate.card.limitedRating.gihWr * 100)}%`
      : "—";
  const isTop1 = candidate.rank === 1;
  const isTop3 = candidate.rank <= 3;

  return (
    <div
      ref={slotRef}
      style={{
        left: `${rect.x}px`,
        top: `${rect.y}px`,
        width: `${rect.width}px`,
        height: `${rect.height}px`,
      }}
      className="pointer-events-none fixed select-none"
    >
      {/* Optional offline mock card silhouette strictly behind transparent overlay frame */}
      {showBackdrop && (
        <div
          aria-hidden="true"
          style={
            frontArtUrl
              ? undefined
              : {
                  backgroundImage: buildCardRadialGradient(
                    candidate.card.colors,
                    candidate.card.types
                  ),
                }
          }
          className="absolute inset-0 z-0 flex flex-col justify-between overflow-hidden rounded-[8px] border border-white/15 bg-card-bar opacity-90"
        >
          {frontArtUrl ? (
            <img
              src={frontArtUrl}
              alt=""
              onError={() => setFailedFrontPath(candidate.card.localFrontImgPath)}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full flex-col justify-between p-1.5">
              <div className="flex items-start justify-between gap-1 pt-2">
                <span className="truncate py-[1px] text-[9px] font-medium leading-[1.25] text-text-primary/85">
                  {getDisplayFrontName(candidate.card, preferredArtLang)}
                </span>
                <ManaCost manaCost={candidate.card.manaCost} />
              </div>
              <div className="flex items-center justify-between text-[8px] text-text-secondary/80 tabular-nums">
                <span className="uppercase">{candidate.card.rarity.slice(0, 1)}</span>
                <span>{candidate.card.setCode}</span>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Transparent outer AI highlight ring — ONLY Top 1 (gold) & Top 2-3 (sky); #4+ have zero border */}
      {frameClass && (
        <div
          aria-hidden="true"
          className={`pointer-events-none absolute inset-0 z-10 bg-transparent transition duration-180 ease-hdt-ease ${frameClass}`}
        />
      )}

      {/* Top centered 22px frosted score badge */}
      <div
        className={`pointer-events-none absolute -top-3 left-1/2 z-10 flex h-[22px] -translate-x-1/2 items-center gap-1 whitespace-nowrap rounded-full px-2 text-[10px] leading-[1.25] tabular-nums shadow-lg backdrop-blur-md ${
          isTop1 && showRankGlow
            ? "border border-accent-pro bg-card-bar/95 font-bold text-accent-pro"
            : isTop3 && showRankGlow
              ? "border border-accent-trick/70 bg-card-bar/90 font-semibold text-accent-trick"
              : "border border-hairline bg-overlay-panel/85 text-text-secondary"
        }`}
      >
        <span>#{candidate.rank}</span>
        <span className="opacity-50">·</span>
        <span className={isTop1 ? "text-accent-pro" : "text-text-primary"}>
          {candidate.score.toFixed(1)}
        </span>
        <span className="opacity-50">·</span>
        <span>{gihPct}</span>
      </div>
    </div>
  );
}

export function DraftCardOverlays() {
  const { t } = useTranslation();
  const draftState = useDraftStore((s) => s.draftState);
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const previewBackdrop = useLayoutStore((s) => s.previewBackdrop);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const calibration = useLayoutStore((s) => s.draftCalibration);
  const cardScale = useLayoutStore((s) => s.overlayLayout.cardScale);
  const setDraftLayoutMode = useLayoutStore((s) => s.setDraftLayoutMode);
  const setFrameHighlightMode = useLayoutStore((s) => s.setFrameHighlightMode);
  const updateActiveDraftParam = useLayoutStore((s) => s.updateActiveDraftParam);
  const resetDraftCalibration = useLayoutStore((s) => s.resetDraftCalibration);
  const setCardScale = useLayoutStore((s) => s.setCardScale);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const persistAllLayout = useLayoutStore((s) => s.persistAllLayout);

  const localSafeViewport = useMemo<LogicalRect>(
    () => ({
      x: gameRect.safeViewport.x - gameRect.x,
      y: gameRect.safeViewport.y - gameRect.y,
      width: gameRect.safeViewport.width,
      height: gameRect.safeViewport.height,
    }),
    [gameRect]
  );

  const sortedCandidates = useMemo(
    () => sortPackCardsMtgaOrder(draftState.packCandidates),
    [draftState.packCandidates]
  );

  const activeLayout = calibration.layouts[calibration.activeMode];
  const cols = Math.max(1, activeLayout.cols);

  const handleSaveAndLock = () => {
    void persistAllLayout();
    setEditMode(false, true);
  };

  return (
    <>
      {/* 16:9 Safe Viewport guide outline in Edit Mode */}
      {isEditMode && (
        <div
          style={{
            left: `${localSafeViewport.x}px`,
            top: `${localSafeViewport.y}px`,
            width: `${localSafeViewport.width}px`,
            height: `${localSafeViewport.height}px`,
          }}
          className="pointer-events-none fixed z-10 rounded-xl border border-dashed border-accent-pro/40"
        />
      )}

      {/* Pack Card Slot Frames (1-to-1 MTGA order) */}
      {sortedCandidates.map((candidate, idx) => {
        const col = idx % cols;
        const row = Math.floor(idx / cols);
        const rect: LogicalRect = {
          x:
            localSafeViewport.x +
            (activeLayout.x0 + col * activeLayout.dx) * localSafeViewport.width,
          y:
            localSafeViewport.y +
            (activeLayout.y0 + row * activeLayout.dy) * localSafeViewport.height,
          width: activeLayout.cardW * localSafeViewport.width,
          height: activeLayout.cardH * localSafeViewport.height,
        };

        const mode = calibration.frameHighlightMode;
        const frameClass =
          mode === "off"
            ? ""
            : candidate.rank === 1
              ? "draft-frame-top1"
              : mode === "top3" && (candidate.rank === 2 || candidate.rank === 3)
                ? "draft-frame-top3"
                : "";

        return (
          <DraftPackCardSlot
            key={`draft-slot-${candidate.card.arenaId}`}
            candidate={candidate}
            rect={rect}
            frameClass={frameClass}
            showRankGlow={mode !== "off"}
            showBackdrop={previewBackdrop}
          />
        );
      })}

      {/* Edit / Calibration Floating Bar (z-40) */}
      {isEditMode && (
        <div className="pointer-events-auto fixed left-1/2 top-3 z-40 w-[min(780px,94vw)] -translate-x-1/2 rounded-xl frosted-panel border border-dashed border-edit-mode p-3 shadow-2xl space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold text-accent-trick">
              <Sparkles className="h-3.5 w-3.5" />
              <span>{t("overlay.calibrateTitle")}</span>
            </div>

            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              <button
                type="button"
                onClick={() => setDraftLayoutMode("bottom_deck")}
                className={`rounded-lg border px-2 py-1 transition duration-150 ${
                  calibration.activeMode === "bottom_deck"
                    ? "border-accent-trick bg-accent-trick/20 text-text-primary"
                    : "border-hairline bg-card-bar text-text-secondary"
                }`}
              >
                {t("overlay.layoutBottomDeck")}
              </button>
              <button
                type="button"
                onClick={() => setDraftLayoutMode("right_deck")}
                className={`rounded-lg border px-2 py-1 transition duration-150 ${
                  calibration.activeMode === "right_deck"
                    ? "border-accent-trick bg-accent-trick/20 text-text-primary"
                    : "border-hairline bg-card-bar text-text-secondary"
                }`}
              >
                {t("overlay.layoutRightDeck")}
              </button>
              <select
                value={calibration.frameHighlightMode}
                onChange={(e) =>
                  setFrameHighlightMode(
                    e.target.value as typeof calibration.frameHighlightMode
                  )
                }
                className="rounded-lg border border-hairline bg-card-bar px-2 py-1 text-[11px] text-text-primary focus:outline-none"
              >
                <option value="top3">{t("overlay.frameTop3")}</option>
                <option value="top1">{t("overlay.frameTop1")}</option>
                <option value="off">{t("overlay.frameOff")}</option>
              </select>
            </div>
          </div>

          <div className="grid grid-cols-3 gap-2 text-[10px] text-text-secondary tabular-nums sm:grid-cols-6">
            {(
              [
                ["x0", 0.05, 0.35, 0.002],
                ["y0", 0.05, 0.35, 0.002],
                ["cardW", 0.04, 0.16, 0.001],
                ["cardH", 0.1, 0.35, 0.001],
                ["dx", 0.05, 0.18, 0.001],
                ["dy", 0.1, 0.38, 0.001],
              ] as const
            ).map(([field, min, max, step]) => (
              <label
                key={field}
                className="flex flex-col gap-1 rounded-lg border border-hairline bg-card-bar/80 px-2 py-1"
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono">{field}</span>
                  <span className="text-text-primary">
                    {activeLayout[field].toFixed(4)}
                  </span>
                </div>
                <input
                  type="range"
                  min={min}
                  max={max}
                  step={step}
                  value={activeLayout[field]}
                  onChange={(e) =>
                    updateActiveDraftParam(field, Number(e.target.value))
                  }
                  onPointerUp={() => void persistAllLayout()}
                  className="accent-accent-trick"
                />
              </label>
            ))}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
            <label className="flex items-center gap-2 text-text-secondary tabular-nums">
              <span>{t("overlay.cardScale")}</span>
              <input
                type="range"
                min={0.85}
                max={1.25}
                step={0.05}
                value={cardScale}
                onChange={(e) => setCardScale(Number(e.target.value))}
                className="w-24 accent-accent-pro"
              />
              <span className="font-semibold text-text-primary">
                {cardScale.toFixed(2)}x
              </span>
            </label>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={resetDraftCalibration}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t("overlay.resetDefaults")}</span>
              </button>
              <button
                type="button"
                onClick={() => void showDashboardWindow()}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <LayoutDashboard className="h-3 w-3" />
                <span>{t("overlay.openDashboard")}</span>
              </button>
              <button
                type="button"
                onClick={handleSaveAndLock}
                className="inline-flex items-center gap-1 rounded-lg bg-accent-pro px-3 py-1 font-semibold text-black hover:brightness-110"
              >
                <Lock className="h-3 w-3" />
                <span>{t("overlay.saveAndLock")}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
