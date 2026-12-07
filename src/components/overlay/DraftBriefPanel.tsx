import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Crown } from "lucide-react";
import { MANA_COLOR_HEX } from "@/components/card/colorStyle";
import { CardBar } from "@/components/card/CardBar";
import { useDraftStore } from "@/stores/draftStore";
import type { ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

const WUBRG: ManaColor[] = ["W", "U", "B", "R", "G"];
const SET_NAME_ZH: Record<string, string> = {
  ECL: "洛温：暗影笼罩",
  DSK: "暮光骇境",
  FDN: "基石",
  BLB: "斑隆洛",
  MH3: "摩登新篇3",
};

export function DraftBriefPanel() {
  const { t, i18n } = useTranslation();
  const draftState = useDraftStore((s) => s.draftState);
  const code = draftState.setCode ?? "MTG";
  const setLabel =
    i18n.language.startsWith("zh") && SET_NAME_ZH[code]
      ? `${SET_NAME_ZH[code]} (${code})`
      : code;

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

  return (
    <DraggableOverlayPanel
      panelKey="draftBrief"
      title={t("overlay.draftBriefTitle")}
      widthPx={250}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <div className="flex items-center justify-between gap-2 border-b border-hairline px-1 pb-1.5">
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
          <span className="rounded-full border border-accent-pro/40 bg-accent-pro/15 px-2 py-0.5 text-[10px] font-semibold text-accent-pro">
            AI · Pro
          </span>
        </div>

        {/* Top 3 Recommendations + Reasons */}
        <div className="space-y-1.5">
          <div className="px-0.5 text-[10px] font-medium text-text-secondary">
            {t("overlay.topRecommendations")}
          </div>
          {top3.map((cand) => (
            <div key={`brief-top-${cand.card.arenaId}`} className="space-y-0.5">
              <CardBar
                hoverId={`brief-top-${cand.card.arenaId}`}
                card={cand.card}
                context="draft"
                draftCandidate={cand}
                highlightTier={cand.rank === 1 ? "top1" : "top3"}
                rightText={`#${cand.rank}`}
                rightSubtext={cand.score.toFixed(1)}
              />
              {cand.reasons.length > 0 && (
                <div className="px-1 text-[10px] leading-snug text-text-secondary truncate">
                  {cand.reasons[0]}
                </div>
              )}
            </div>
          ))}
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
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
