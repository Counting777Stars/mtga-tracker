import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { LayoutDashboard, Lock, Palette, RotateCcw, Sparkles } from "lucide-react";
import {
  buildCardRadialGradient,
  getDisplayFrontName,
} from "@/components/card/colorStyle";
import { ManaCost } from "@/components/card/ManaCost";
import {
  detectedGridCacheKey,
  findDetectedDraftGrid,
  shouldAutoDetectDraftGrid,
} from "@/lib/draftCalibration";
import { draftScore, hasPackScores } from "@/lib/draftScore";
import { isTauriRuntime, showDashboardWindow, toAssetUrl } from "@/lib/tauri";
import { draftGridSlots } from "@/lib/draftPackOrder";
import { toClientNormalizedGrid, useDraftSlotMatcher } from "@/lib/useDraftSlotMatcher";
import { useDraftStore } from "@/stores/draftStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { DraftPickCandidate, LogicalRect } from "@/types/tracker";

function DraftPackCardSlot({
  candidate,
  rect,
  frameClass,
  showRankGlow,
  showRank,
  showBackdrop,
}: {
  candidate: DraftPickCandidate;
  rect: LogicalRect;
  frameClass: string;
  showRankGlow: boolean;
  showRank: boolean;
  showBackdrop: boolean;
}) {
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const slotRef = useRef<HTMLDivElement | null>(null);
  const [failedFrontPath, setFailedFrontPath] = useState<string | null>(null);
  const frontArtFailed =
    failedFrontPath !== null && failedFrontPath === candidate.card.localFrontImgPath;
  const frontArtUrl =
    showBackdrop && !frontArtFailed
      ? toAssetUrl(candidate.card.localFrontImgPath)
      : null;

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
      className="pointer-events-none fixed z-[5] select-none"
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

      {/* Top centered frosted score badge */}
      <div
        className={`pointer-events-none absolute -top-2 left-1/2 z-10 flex h-[20px] -translate-x-1/2 items-center gap-1 whitespace-nowrap rounded-full px-1.5 text-[11px] leading-[1.2] tabular-nums shadow-lg backdrop-blur-md ${
          showRank && isTop1 && showRankGlow
            ? "border border-accent-pro bg-card-bar/95 font-bold text-accent-pro"
            : showRank && isTop3 && showRankGlow
              ? "border border-accent-trick/95 bg-card-bar/95 font-semibold text-accent-trick shadow-[0_0_8px_rgba(56,189,248,0.35)]"
              : "border border-white/20 bg-card-bar/95 text-text-primary/90"
        }`}
      >
        {showRank && (
          <>
            <span>#{candidate.rank}</span>
            <span className="opacity-50">·</span>
          </>
        )}
        <span className={showRank && isTop1 ? "text-accent-pro" : "text-text-primary"}>
          {draftScore(candidate, showRank)}
        </span>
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
  const detectedDraftGrids = useLayoutStore((s) => s.detectedDraftGrids);
  const detectedGridSingleRowKeys = useLayoutStore(
    (s) => s.detectedGridSingleRowKeys
  );
  const useDetectedGrid = useLayoutStore((s) => s.useDetectedGrid);
  const detectingDraftGrid = useLayoutStore((s) => s.detectingDraftGrid);
  const draftVisualMatchNonce = useLayoutStore((s) => s.draftVisualMatchNonce);
  const overlayFocusNonce = useLayoutStore((s) => s.overlayFocusNonce);
  const autoDetectDraftGrid = useLayoutStore((s) => s.autoDetectDraftGrid);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const setDraftLayoutMode = useLayoutStore((s) => s.setDraftLayoutMode);
  const setFrameHighlightMode = useLayoutStore((s) => s.setFrameHighlightMode);
  const updateActiveDraftParam = useLayoutStore((s) => s.updateActiveDraftParam);
  const resetDraftCalibration = useLayoutStore((s) => s.resetDraftCalibration);
  const setEditMode = useLayoutStore((s) => s.setEditMode);
  const persistAllLayout = useLayoutStore((s) => s.persistAllLayout);
  const autoAttemptRef = useRef<string | null>(null);

  const localSafeViewport = useMemo<LogicalRect>(
    () => ({
      x: gameRect.safeViewport.x - gameRect.x,
      y: gameRect.safeViewport.y - gameRect.y,
      width: gameRect.safeViewport.width,
      height: gameRect.safeViewport.height,
    }),
    [gameRect]
  );

  const physW = Math.round(gameRect.width * gameRect.scaleFactor);
  const physH = Math.round(gameRect.height * gameRect.scaleFactor);

  const activeDetectedForCheck = findDetectedDraftGrid(
    detectedDraftGrids,
    physW,
    physH,
    calibration.activeMode
  );
  const detectedSingleRowOnly = activeDetectedForCheck
    ? Boolean(
        detectedGridSingleRowKeys[
          detectedGridCacheKey(
            activeDetectedForCheck.clientWidthPx,
            activeDetectedForCheck.clientHeightPx,
            activeDetectedForCheck.mode
          )
        ]
      )
    : false;

  useEffect(() => {
    if (
      !shouldAutoDetectDraftGrid({
        isTauri: isTauriRuntime(),
        isEditMode,
        recheckOnPick: true,
        useDetectedGrid,
        packCount: draftState.packCandidates.length,
        physW,
        physH,
        detectedDraftGrids,
        activeMode: calibration.activeMode,
        detectedSingleRowOnly,
      })
    ) {
      return;
    }
    const attemptKey = `${draftState.packNumber}:${draftState.pickNumber}:${physW}x${physH}:${overlayFocusNonce}`;
    if (autoAttemptRef.current === attemptKey) {
      return;
    }
    const timer = window.setTimeout(() => {
      autoAttemptRef.current = attemptKey;
      void autoDetectDraftGrid(false, draftState.packCandidates.length, true);
    }, 300);
    return () => window.clearTimeout(timer);
  }, [
    isEditMode,
    draftState.packCandidates.length,
    draftState.packNumber,
    draftState.pickNumber,
    physW,
    physH,
    overlayFocusNonce,
    useDetectedGrid,
    autoDetectDraftGrid,
  ]);

  const dataMode = useDraftStore((s) => s.dataMode);
  const liveSnapshot = useDraftStore((s) => s.liveSnapshot);
  const setVisualSlotMatches = useDraftStore((s) => s.setVisualSlotMatches);
  const aiRecommended =
    dataMode !== "live" || hasPackScores(liveSnapshot);

  const detectedLayout =
    useDetectedGrid && !isEditMode
      ? findDetectedDraftGrid(
          detectedDraftGrids,
          physW,
          physH,
          calibration.activeMode
        )
      : null;
  const renderLayout = detectedLayout ?? calibration.layouts[calibration.activeMode];
  const frameRect: LogicalRect =
    detectedLayout && detectedLayout.coordSpace === "client"
      ? { x: 0, y: 0, width: gameRect.width, height: gameRect.height }
      : localSafeViewport;
  const activeLayout = calibration.layouts[calibration.activeMode];
  const cols = Math.max(1, renderLayout.cols);
  const clientGrid = useMemo(
    () =>
      toClientNormalizedGrid(
        {
          cols,
          x0: renderLayout.x0,
          y0: renderLayout.y0,
          cardW: renderLayout.cardW,
          cardH: renderLayout.cardH,
          dx: renderLayout.dx,
          dy: renderLayout.dy,
        },
        frameRect,
        { width: gameRect.width, height: gameRect.height }
      ),
    [cols, renderLayout, frameRect, gameRect.width, gameRect.height]
  );

  const { matches: visualMatches, hasMissingTemplates } = useDraftSlotMatcher({
    enabled: isTauriRuntime() && dataMode === "live" && !isEditMode,
    draftId: liveSnapshot?.draftId ?? null,
    setCode: draftState.setCode ?? "",
    packNumber: draftState.packNumber,
    pickNumber: draftState.pickNumber,
    packCandidates: draftState.packCandidates,
    layoutMode: calibration.activeMode,
    clientGrid,
    physW,
    physH,
    preferredArtLang,
    detectingDraftGrid,
    manualRefreshNonce: draftVisualMatchNonce,
    focusRecoveryNonce: overlayFocusNonce,
  });

  useEffect(() => {
    setVisualSlotMatches(visualMatches, hasMissingTemplates);
  }, [
    visualMatches,
    hasMissingTemplates,
    draftState.packCandidates,
    setVisualSlotMatches,
  ]);

  const sortedCandidates = useMemo(
    () => draftGridSlots(draftState.packCandidates, dataMode === "live", visualMatches).slots,
    [draftState.packCandidates, dataMode, visualMatches]
  );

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
      {sortedCandidates.map((candidate) => {
        const idx = candidate.gridIndex;
        const col = idx % cols;
        const row = Math.floor(idx / cols);
        const rect: LogicalRect = {
          x:
            frameRect.x +
            (renderLayout.x0 + col * renderLayout.dx) * frameRect.width,
          y:
            frameRect.y +
            (renderLayout.y0 + row * renderLayout.dy) * frameRect.height,
          width: renderLayout.cardW * frameRect.width,
          height: renderLayout.cardH * frameRect.height,
        };

        const mode = calibration.frameHighlightMode;
        const frameClass =
          !aiRecommended || mode === "off"
            ? ""
            : candidate.rank === 1
              ? "draft-frame-top1"
              : mode === "top3" && (candidate.rank === 2 || candidate.rank === 3)
                ? "draft-frame-top3"
                : "";

        return (
          <DraftPackCardSlot
            key={`draft-slot-${candidate.gridIndex}`}
            candidate={candidate}
            rect={rect}
            frameClass={frameClass}
            showRankGlow={aiRecommended && mode !== "off"}
            showRank={aiRecommended}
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
                ["x0", 0.05, 0.35, 0.0005],
                ["y0", 0.05, 0.35, 0.0005],
                ["cardW", 0.04, 0.16, 0.0005],
                ["cardH", 0.1, 0.35, 0.0005],
                ["dx", 0.05, 0.18, 0.0005],
                ["dy", 0.1, 0.38, 0.0005],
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

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={resetDraftCalibration}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t("overlay.resetToV2Grid")}</span>
              </button>
              <button
                type="button"
                onClick={() => void showDashboardWindow("settings")}
                className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-text-secondary hover:text-text-primary"
              >
                <Palette className="h-3 w-3" />
                <span>{t("overlay.openAppearance")}</span>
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
