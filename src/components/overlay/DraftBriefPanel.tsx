import { ModelReloadStatusStrip, useModelReload } from "../ModelReload";
import { useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Crown, RefreshCw } from "lucide-react";
import { MANA_COLOR_HEX } from "@/components/card/colorStyle";
import { CardBar } from "@/components/card/CardBar";
import { draftGridSlots } from "@/lib/draftPackOrder";
import { formatDraftReason } from "@/lib/draftReasons";
import { draftScore, hasPackScores, pickReasons } from "@/lib/draftScore";
import { useDraftStore } from "@/stores/draftStore";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import type { ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";

const WUBRG: ManaColor[] = ["W", "U", "B", "R", "G"];

export function DraftBriefPanel() {
  const { t } = useTranslation();
  const draftState = useDraftStore((s) => s.draftState);
  const dataMode = useDraftStore((s) => s.dataMode);
  const liveSnapshot = useDraftStore((s) => s.liveSnapshot);
  const visualSlotMatches = useDraftStore((s) => s.visualSlotMatches);
  const visualMatchMissingTemplates = useDraftStore(
    (s) => s.visualMatchMissingTemplates
  );
  const detectingDraftGrid = useLayoutStore((s) => s.detectingDraftGrid);
  const autoDetectDraftGrid = useLayoutStore((s) => s.autoDetectDraftGrid);
  const reload = useModelReload();
  const refreshBusy = detectingDraftGrid || reload.busy;
  const code = draftState.setCode ?? "MTG";
  const translated = t(`sets.${code}`, { defaultValue: "" });
  const setLabel = translated ? `${translated} (${code})` : code;

  const { warning } = useMemo(
    () => draftGridSlots(draftState.packCandidates, dataMode === "live", visualSlotMatches),
    [draftState.packCandidates, dataMode, visualSlotMatches]
  );
  const top3 = useMemo(
    () =>
      [...draftState.packCandidates]
        .sort((a, b) => a.rank - b.rank)
        .slice(0, 3),
    [draftState.packCandidates]
  );

  const manaCurve = useMemo(() => {
    const buckets = [0, 0, 0, 0, 0, 0];
    let totalPicked = 0;
    for (const entry of draftState.pickedCards) {
      if (entry.card.types.includes("land")) {
        continue;
      }
      const cmcIdx = Math.max(0, Math.min(5, Math.floor(entry.card.cmc) - 1));
      buckets[cmcIdx] += entry.initialCount;
      totalPicked += entry.initialCount;
    }
    const maxBucket = Math.max(1, ...buckets);
    return { buckets, maxBucket, totalPicked };
  }, [draftState.pickedCards]);

  const totalColors = Math.max(
    1,
    WUBRG.reduce((sum, c) => sum + (draftState.colorCounts[c] ?? 0), 0)
  );
  const liveSource = dataMode === "live" ? liveSnapshot?.ratingsSource : null;
  const aiRecommended = dataMode !== "live" || hasPackScores(liveSnapshot);

  useEffect(() => {
    requestHotzoneResync();
  }, [
    setLabel,
    draftState.packNumber,
    draftState.pickNumber,
    aiRecommended,
    liveSource,
    warning,
    reload.status.phase,
    reload.version,
    refreshBusy,
  ]);
  const sourceLabel = liveSource === "mixed" ? t("overlay.threatSection.mixed") :
    liveSource === "ai_draftbot"
      ? t("overlay.draftSourceAiDraftBot")
      : liveSource === "ai_synergy"
        ? t("overlay.draftSourceAiSynergy")
        : liveSource === "17lands"
          ? t("overlay.draftSource17lands")
          : liveSource === "local_heuristic"
            ? t("overlay.draftSourceLocal")
            : t("overlay.draftSourcePro");
  const sourceClass =
    liveSource === "ai_draftbot" || liveSource === "ai_synergy"
      ? "border-accent-pro/40 bg-accent-pro/15 text-accent-pro"
      : liveSource === "17lands"
        ? "border-mana-G/40 bg-mana-G/15 text-mana-G"
        : liveSource === "local_heuristic"
          ? "border-hairline bg-card-bar/80 text-text-secondary"
          : "border-accent-pro/40 bg-accent-pro/15 text-accent-pro";

  return (
    <DraggableOverlayPanel
      panelKey="draftBrief"
      title={t("overlay.draftBriefTitle")}
      widthPx={250}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-1.5 border-b border-hairline px-1 pb-1.5">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-xs font-semibold text-text-primary">
              <Crown className="h-3.5 w-3.5 shrink-0 text-accent-pro" />
              <span className="truncate">
                {setLabel} · P{draftState.packNumber}P
                {draftState.pickNumber}
              </span>
            </div>
            <div className="text-[10px] text-text-secondary">
              {t("overlay.draftBriefTitle")}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <Hotzone id="draft-brief-layout-toggle" hoverHighlight={false}>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  data-no-drag
                  disabled={refreshBusy}
                  title={t("overlay.autoAlignDraftTitle")}
                  aria-label={t("overlay.autoAlignDraftTitle")}
                  onClick={() => {
                    void autoDetectDraftGrid(true, draftState.packCandidates.length);
                    if (dataMode === "live" && liveSnapshot?.active) {
                      void reload.triggerReload();
                    }
                  }}
                  className="inline-flex items-center gap-1 rounded-full border border-hairline bg-card-bar/85 px-1.5 py-0.5 text-[10px] font-medium text-accent-trick transition hover:border-accent-trick/60 disabled:opacity-50"
                >
                  <RefreshCw size={10} className={refreshBusy ? "animate-spin" : ""} />
                  {refreshBusy
                    ? t("overlay.autoAlignDraftBusy")
                    : t("overlay.autoAlignDraft")}
                </button>
              </div>
            </Hotzone>
            <span className={`rounded-full border px-2 py-0.5 text-[10px] font-semibold ${sourceClass}`}>
              {aiRecommended ? sourceLabel : "17Lands"}
            </span>
          </div>
        </div>

        {dataMode === "live" && (
          <ModelReloadStatusStrip
            status={reload.status}
            busy={reload.busy}
            version={reload.version}
          />
        )}
        {warning && (
          <div role="status" className="text-[10px] text-accent-pro">
            {t(
              warning === "overlay.draftOrderAmbiguous" && visualMatchMissingTemplates
                ? "overlay.draftOrderSyncing"
                : warning
            )}
          </div>
        )}
        {/* Top 3 Recommendations + Reasons (AI Pro service only) */}
        <div className="space-y-1.5">
          <div className="px-0.5 text-[10px] font-medium text-text-secondary">
            {aiRecommended ? t("overlay.topRecommendations") : t("overlay.draftSource17lands")}
          </div>
          {!aiRecommended ? (
            <div className="rounded-lg border border-hairline bg-black/25 px-2.5 py-2 text-[10px] leading-relaxed text-text-secondary">
              {t("overlay.draftGradeGuide")}
            </div>
          ) : (
            top3.map((cand) => (
              <div key={`brief-top-${cand.card.arenaId}-${cand.gridIndex}`} className="space-y-0.5">
                <CardBar
                  hoverId={`brief-top-${cand.card.arenaId}-${cand.gridIndex}`}
                  card={cand.card}
                  context="draft"
                  draftCandidate={cand}
                  highlightTier={cand.rank === 1 ? "top1" : "top3"}
                  rightText={`#${cand.rank}`}
                  rightSubtext={draftScore(cand, true)}
                />
                {cand.reasons.length > 0 && (
                  <div className="px-1 text-[10px] leading-snug text-text-secondary truncate">
                    {cand.reasonDetails?.length
                      ? pickReasons(cand.reasonDetails)
                          .slice(0, 2)
                          .map((reason) => formatDraftReason(reason, t))
                          .join(" · ")
                      : cand.reasons
                          .slice(0, 2)
                          .map((reason) =>
                            reason.startsWith("overlay.")
                              ? t(reason, { defaultValue: reason })
                              : reason
                          )
                          .join(" · ")}
                  </div>
                )}
              </div>
            ))
          )}
        </div>

        {/* Picked 5-Color Bar + Mini 48px Curve */}
        <div className="space-y-2 border-t border-hairline pt-2 px-0.5">
          <div className="flex items-center justify-between text-[10px] text-text-secondary tabular-nums">
            <span>{t("overlay.pickedCurve")}</span>
            <span>{t("overlay.pickedTotal", { count: manaCurve.totalPicked })}</span>
          </div>

          <div className="flex h-2 w-full overflow-hidden rounded-full bg-black/40">
            {WUBRG.map((color) => {
              const count = draftState.colorCounts[color] ?? 0;
              if (count <= 0) {
                return null;
              }
              return (
                <div
                  key={color}
                  style={{
                    width: `${(count / totalColors) * 100}%`,
                    backgroundColor: MANA_COLOR_HEX[color],
                  }}
                  title={`${color}: ${count}`}
                />
              );
            })}
          </div>

          <div className="grid h-[48px] grid-cols-6 items-end gap-1 rounded-lg bg-black/35 px-2 py-1.5 tabular-nums">
            {manaCurve.buckets.map((count, idx) => {
              const heightPct = Math.round((count / manaCurve.maxBucket) * 100);
              return (
                <div
                  key={idx}
                  className="flex h-full flex-col items-center justify-end gap-0.5"
                >
                  <div
                    className="w-full rounded-t bg-accent-trick/75 transition-all duration-180 ease-hdt-ease"
                    style={{ height: count > 0 ? `${Math.max(18, heightPct)}%` : "2px" }}
                    title={`${idx === 5 ? "6+" : idx + 1}: ${count}`}
                  />
                  <span className="text-[9px] leading-[1.25] text-text-secondary">
                    {idx === 5 ? "6+" : idx + 1}
                  </span>
                </div>
              );
            })}
          </div>
          {(liveSource === "mixed" || liveSource === "17lands" ||
            liveSource === "ai_draftbot" ||
            liveSource === "ai_synergy") && (
            <div className="px-0.5 text-[9px] leading-tight text-text-secondary/80">
              {t("overlay.draftSourceAttribution")}
            </div>
          )}
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
