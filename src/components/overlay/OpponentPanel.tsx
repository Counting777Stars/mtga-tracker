import { useTranslation } from "react-i18next";
import { ShieldAlert } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { useMatchStore } from "@/stores/matchStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { ZoneSection } from "./ZoneSection";

export function OpponentPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);

  const revealedSlots = match.opponentHandSlots.filter(
    (slot) => slot.revealedCard !== undefined
  );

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
            {t("overlay.handCount", { count: match.opponentHandSlots.length })}
          </span>
        </div>

        {/* Revealed hand cards only (T0 slots removed in 3c-2 / ruling D5). */}
        {revealedSlots.length > 0 && (
          <div className="space-y-1 px-0.5">
            <div className="text-[10px] font-medium text-text-secondary">
              {t("overlay.revealedTitle")}
            </div>
            <div className="space-y-1">
              {revealedSlots.map((slot) => (
                <CardBar
                  key={`revealed-${slot.instanceId}`}
                  hoverId={`revealed-${slot.instanceId}`}
                  card={slot.revealedCard!}
                  context="match"
                />
              ))}
            </div>
          </div>
        )}

        {/* High Threat Monitor (S / A) — Phase 4 数据接入前通常为空 */}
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
                  context="match"
                  rightText={threat.ptText}
                  threatItem={threat}
                />
              ))}
            </div>
          </div>
        )}

        {/* Played cards */}
        {match.opponentPlayed.length > 0 && (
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
                  justChanged={entry.justChanged}
                />
              ))}
            </div>
          </div>
        )}

        <ZoneSection
          title={t("overlay.opponentGraveyard")}
          entries={match.opponentGraveyard}
          hotzoneId="zone-opponent-graveyard"
        />
        <ZoneSection
          title={t("overlay.opponentExile")}
          entries={match.opponentExile}
          hotzoneId="zone-opponent-exile"
        />
      </div>
    </DraggableOverlayPanel>
  );
}
