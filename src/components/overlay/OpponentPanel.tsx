import { useTranslation } from "react-i18next";
import { ShieldAlert } from "lucide-react";
import { getDisplayFrontName } from "@/components/card/colorStyle";
import { CardBar } from "@/components/card/CardBar";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

export function OpponentPanel() {
  const { t } = useTranslation();
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const match = useMatchStore((s) => s.matchState);

  return (
    <DraggableOverlayPanel
      panelKey="opponent"
      title={t("overlay.opponentTitle")}
      widthPx={270}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-hairline px-1 pb-1.5">
          <span className="text-xs font-semibold text-text-primary">
            {t("overlay.opponentTitle")}
          </span>
          <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary tabular-nums">
            {t("overlay.cardCount", { count: match.opponentHandSlots.length })}
          </span>
        </div>

        {/* Hand / Playable Exile Slots */}
        <div className="space-y-1 px-0.5">
          <div className="text-[10px] font-medium text-text-secondary">
            {t("overlay.handSlots")}
          </div>
          <div className="flex flex-wrap gap-1">
            {match.opponentHandSlots.map((slot) => {
              const revealed = slot.revealedCard;
              const isExile = slot.zone === "exile_playable";
              const label = revealed
                ? getDisplayFrontName(revealed, preferredArtLang)
                : slot.isOpeningHand
                  ? t("overlay.slotOpening")
                  : t("overlay.slotDrawn", { turn: slot.drawnTurn });
              return (
                <span
                  key={slot.instanceId}
                  className={`inline-flex max-w-[120px] items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] leading-[1.35] tabular-nums truncate ${
                    isExile
                      ? "border-threat-A/50 bg-threat-A/15 text-threat-A"
                      : revealed
                        ? "border-accent-trick/50 bg-accent-trick/15 text-accent-trick"
                        : "border-hairline bg-card-bar text-text-secondary"
                  }`}
                  title={label}
                >
                  <span className="shrink-0 opacity-75">
                    {isExile ? t("overlay.slotExile") : `T${slot.drawnTurn}`}
                  </span>
                  <span className="truncate font-medium">{label}</span>
                </span>
              );
            })}
          </div>
        </div>

        {/* High Threat Monitor (S / A) */}
        {match.opponentThreats.length > 0 && (
          <div className="space-y-1 border-t border-hairline pt-2">
            <div className="flex items-center gap-1 px-0.5 text-[10px] font-semibold text-threat-A">
              <ShieldAlert className="h-3 w-3 shrink-0" />
              <span>{t("overlay.threatsTitle")}</span>
            </div>
            <div className="space-y-1">
              {match.opponentThreats.map((threat) => (
                <CardBar
                  key={`threat-${threat.instanceId}`}
                  hoverId={`threat-${threat.instanceId}`}
                  card={threat.card}
                  context="threat"
                  highlightTier={threat.tier}
                  threatItem={threat}
                  rightText={threat.ptText}
                  rightSubtext={threat.isTapped ? t("overlay.tapped") : `${threat.threatScore}`}
                />
              ))}
            </div>
          </div>
        )}

        {/* Opponent Played Full List */}
        <div className="space-y-1 border-t border-hairline pt-2">
          <div className="px-0.5 text-[10px] font-medium text-text-secondary">
            {t("overlay.playedTitle")}
          </div>
          <div className="overlay-scroll max-h-[210px] space-y-1 overflow-y-auto pr-0.5">
            {match.opponentPlayed.map((entry) => (
              <CardBar
                key={`opp-played-${entry.card.arenaId}`}
                hoverId={`opp-played-${entry.card.arenaId}`}
                card={entry.card}
                context="match"
                rightText={`×${entry.remainingCount}`}
              />
            ))}
          </div>
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
