import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { useMatchStore } from "@/stores/matchStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

export function PlayerDeckPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);

  const lib = Math.max(0, match.playerLibraryCount);
  const landPct = lib > 0 ? Math.round((match.playerLandsRemaining / lib) * 100) : 0;
  const spellPct = lib > 0 ? Math.max(0, 100 - landPct) : 0;

  return (
    <DraggableOverlayPanel
      panelKey="playerDeck"
      title={t("overlay.playerDeckTitle")}
      widthPx={270}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Panel Header */}
        <div className="space-y-1 border-b border-hairline pb-2 px-1">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-semibold text-text-primary truncate">
              {t("overlay.playerDeckTitle")}
            </span>
            <div className="flex items-center gap-1 text-[10px] tabular-nums">
              <span className="rounded-full bg-white/10 px-1.5 py-0.5 text-text-secondary">
                {t("overlay.turn", { turn: match.turnNumber })}
              </span>
              {match.onPlay !== null && (
                <span className="rounded-full bg-accent-trick/15 px-1.5 py-0.5 text-accent-trick">
                  {match.onPlay ? t("overlay.onPlay") : t("overlay.onDraw")}
                </span>
              )}
            </div>
          </div>

          <div className="flex items-center justify-between text-[11px] text-text-secondary tabular-nums">
            <span className="truncate">{match.formatLabel}</span>
            <span className="font-semibold text-text-primary shrink-0">
              {t("overlay.libraryCount", { count: lib })}
            </span>
          </div>

          <div className="flex items-center justify-between rounded-lg bg-black/35 px-2 py-1 text-[10px] text-text-secondary tabular-nums">
            <span>
              {t("overlay.landRatio", {
                lands: match.playerLandsRemaining,
                pct: landPct,
              })}
            </span>
            <span>{t("overlay.spellRatio", { pct: spellPct })}</span>
          </div>
        </div>

        {/* Deck Card Bars */}
        <div className="overlay-scroll max-h-[380px] space-y-1 overflow-y-auto pr-0.5">
          {match.playerDeck.map((entry) => {
            const pctText = `${Math.round(entry.drawProbability * 100)}%`;
            return (
              <CardBar
                key={`player-${entry.card.arenaId}`}
                hoverId={`player-${entry.card.arenaId}`}
                card={entry.card}
                context="match"
                rightText={`×${entry.remainingCount}`}
                rightSubtext={entry.remainingCount > 0 ? pctText : "0%"}
                depleted={entry.remainingCount === 0}
                justChanged={entry.justChanged}
              />
            );
          })}
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
