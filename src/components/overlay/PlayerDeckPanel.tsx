import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { deckCategory, sortDeckEntries, type DeckCategory } from "@/lib/deckSort";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";

const FILTERS: { key: DeckCategory; labelKey: string }[] = [
  { key: "all", labelKey: "overlay.deckFilterAll" },
  { key: "creature", labelKey: "overlay.deckFilterCreature" },
  { key: "sorcery", labelKey: "overlay.deckFilterSorcery" },
  { key: "instant", labelKey: "overlay.deckFilterInstant" },
  { key: "other", labelKey: "overlay.deckFilterOther" },
  { key: "land", labelKey: "overlay.deckFilterLand" },
];

export function PlayerDeckPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const safeHeight = useLayoutStore((s) => s.gameRect.safeViewport.height);

  const [category, setCategory] = useState<DeckCategory>("all");
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [overflowing, setOverflowing] = useState(false);

  const listMaxHeight = Math.max(240, Math.round((safeHeight || 1080) - 220));

  // H4：统一默认排序（CMC → 颜色 → 名称），「全部」视图地牌置底。
  const sortedDeck = useMemo(
    () => sortDeckEntries(match.playerDeck),
    [match.playerDeck]
  );
  const categoryCounts = useMemo(() => {
    const counts = new Map<DeckCategory, number>([["all", 0]]);
    for (const entry of sortedDeck) {
      const key = deckCategory(entry.card);
      counts.set(key, (counts.get(key) ?? 0) + entry.remainingCount);
      counts.set("all", (counts.get("all") ?? 0) + entry.remainingCount);
    }
    return counts;
  }, [sortedDeck]);
  const visibleDeck = useMemo(
    () =>
      category === "all"
        ? sortedDeck
        : sortedDeck.filter((entry) => deckCategory(entry.card) === category),
    [sortedDeck, category]
  );

  const lib = Math.max(0, match.playerLibraryCount);
  const landPct = lib > 0 ? Math.round((match.playerLandsRemaining / lib) * 100) : 0;
  const spellPct = lib > 0 ? Math.max(0, 100 - landPct) : 0;

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) {
      return;
    }
    const sync = () => {
      setOverflowing(el.scrollHeight > el.clientHeight + 2);
    };
    const rafId = window.requestAnimationFrame(sync);
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
    observer?.observe(el);
    return () => {
      window.cancelAnimationFrame(rafId);
      observer?.disconnect();
    };
  }, [visibleDeck.length, listMaxHeight]);

  useEffect(() => {
    // H4：筛选项与列表行数变化会推移滚动条热区，主动重同步一次坐标。
    requestHotzoneResync();
  }, [visibleDeck.length, overflowing, category]);

  return (
    <DraggableOverlayPanel
      panelKey="playerDeck"
      title={t("overlay.playerDeckTitle")}
      widthPx={270}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Panel Header */}
        <div className="space-y-1 border-b border-hairline px-1 pb-2">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-xs font-semibold text-text-primary">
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
            <span className="shrink-0 font-semibold text-text-primary">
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

          {/* H4：按卡牌类型分类查看（锁定态可直接点） */}
          <Hotzone
            id="deck-type-filter"
            className="flex flex-wrap items-center gap-0.5 rounded px-0.5 py-0.5 text-[10px]"
          >
            {FILTERS.map((option) => (
              <button
                key={option.key}
                type="button"
                onClick={() => setCategory(option.key)}
                className={`rounded px-1 py-0.5 transition-colors ${
                  category === option.key
                    ? "bg-accent-trick/20 text-accent-trick"
                    : "text-text-secondary hover:text-text-primary"
                }`}
              >
                {t(option.labelKey)}
                <span className="ml-0.5 opacity-60">
                  {categoryCounts.get(option.key) ?? 0}
                </span>
              </button>
            ))}
          </Hotzone>
        </div>

        {/* Deck Card Bars + 溢出时的滚动条热区（16px） */}
        <div className="relative">
          <div
            ref={scrollRef}
            className="overlay-scroll space-y-1 overflow-y-auto pr-0.5"
            style={{ maxHeight: listMaxHeight }}
          >
            {visibleDeck.length === 0 ? (
              <div className="rounded-lg border border-dashed border-hairline px-2 py-3 text-center text-[10px] text-text-secondary">
                {t("overlay.deckFilterEmpty")}
              </div>
            ) : (
              visibleDeck.map((entry) => {
                const pctText = `${Math.round(entry.drawProbability * 100)}%`;
                return (
                  <CardBar
                    key={`player-${entry.card.arenaId}`}
                    hoverId={`player-${entry.card.arenaId}`}
                    card={entry.card}
                    context="match"
                    rightText={`×${entry.remainingCount}`}
                    rightSubtext={entry.remainingCount > 0 ? pctText : "0%"}
                    remainingCount={entry.remainingCount}
                    depleted={entry.remainingCount === 0}
                    justChanged={entry.justChanged}
                  />
                );
              })
            )}
          </div>
          {overflowing && (
            <Hotzone
              id="match-deck-scroll"
              className="absolute right-0 top-0 h-full w-4"
              onWheel={(event) => {
                scrollRef.current?.scrollBy({ top: event.deltaY });
              }}
            />
          )}
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
