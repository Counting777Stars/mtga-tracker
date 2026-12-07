import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { removeHotzoneRect, upsertHotzoneRect } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import type { DeckSortKey } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { ZoneSection } from "./ZoneSection";

const SCROLL_HOTZONE_ID = "match-deck-scroll";
const SCROLLBAR_WIDTH = 16;

const SORT_OPTIONS: { key: DeckSortKey; labelKey: string }[] = [
  { key: "cmc", labelKey: "overlay.sortCmc" },
  { key: "type", labelKey: "overlay.sortType" },
  { key: "color", labelKey: "overlay.sortColor" },
  { key: "name", labelKey: "overlay.sortName" },
];

export function PlayerDeckPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const deckView = useMatchStore((s) => s.deckView);
  const setDeckSortKey = useMatchStore((s) => s.setDeckSortKey);
  const toggleLandsLast = useMatchStore((s) => s.toggleLandsLast);
  const safeHeight = useLayoutStore((s) => s.gameRect.safeViewport.height);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const lib = Math.max(0, match.playerLibraryCount);
  const landPct = lib > 0 ? Math.round((match.playerLandsRemaining / lib) * 100) : 0;
  const spellPct = lib > 0 ? Math.max(0, 100 - landPct) : 0;
  // 常规 40/60 张直接展开；只有内容真的溢出时才出现滚动条热区（ruling D3）。
  const listMaxHeight = Math.max(240, Math.round((safeHeight || 1080) - 200));

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) {
      return;
    }
    const sync = () => {
      if (el.scrollHeight > el.clientHeight + 2) {
        const rect = el.getBoundingClientRect();
        upsertHotzoneRect(SCROLL_HOTZONE_ID, {
          x: rect.right - SCROLLBAR_WIDTH,
          y: rect.top,
          width: SCROLLBAR_WIDTH,
          height: rect.height,
        });
      } else {
        removeHotzoneRect(SCROLL_HOTZONE_ID);
      }
    };
    const rafId = window.requestAnimationFrame(sync);
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
    observer?.observe(el);
    return () => {
      window.cancelAnimationFrame(rafId);
      observer?.disconnect();
      removeHotzoneRect(SCROLL_HOTZONE_ID);
    };
  }, [match.playerDeck.length, listMaxHeight]);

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

          {/* Sort controls (ruling D3) */}
          <div className="flex items-center gap-0.5 text-[10px]">
            {SORT_OPTIONS.map((option) => (
              <button
                key={option.key}
                type="button"
                onClick={() => setDeckSortKey(option.key)}
                className={`rounded px-1 py-0.5 transition-colors ${
                  deckView.sortKey === option.key
                    ? "bg-accent-trick/20 text-accent-trick"
                    : "text-text-secondary hover:text-text-primary"
                }`}
              >
                {t(option.labelKey)}
              </button>
            ))}
            <button
              type="button"
              onClick={toggleLandsLast}
              className={`ml-auto rounded px-1 py-0.5 transition-colors ${
                deckView.landsLast
                  ? "bg-white/10 text-text-primary"
                  : "text-text-secondary hover:text-text-primary"
              }`}
            >
              {t("overlay.landsLast")}
            </button>
          </div>
        </div>

        {/* Deck Card Bars */}
        <div
          ref={scrollRef}
          className="overlay-scroll space-y-1 overflow-y-auto pr-0.5"
          style={{ maxHeight: listMaxHeight }}
        >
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

        <ZoneSection
          title={t("overlay.myGraveyard")}
          entries={match.playerGraveyard}
          hotzoneId="zone-player-graveyard"
        />
        <ZoneSection
          title={t("overlay.myExile")}
          entries={match.playerExile}
          hotzoneId="zone-player-exile"
        />
      </div>
    </DraggableOverlayPanel>
  );
}
