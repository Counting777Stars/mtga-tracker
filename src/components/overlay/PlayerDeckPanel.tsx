import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { CardBar } from "@/components/card/CardBar";
import {
  DECK_FILTER_OPTIONS,
  matchesDeckFilter,
  sortDeckEntries,
  type DeckFilterCategory,
} from "@/lib/deckSort";
import { useOverlayMatchView } from "@/lib/overlayView";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useReplayActive } from "@/stores/replayStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";
import { OverlaySection } from "./OverlaySection";
import { ReplayPlayerHandSection } from "./ReplayHandSections";
import { ReplayPlayerZones } from "./ReplayZoneSections";

/**
 * 己方牌库面板（Issue #89 重构）：
 * - 外层主 Header 固定显示概览，不再折叠整块内容；
 * - 「己方手牌 / 牌库 / 战场 / 坟场 / 放逐」各自通过 `OverlaySection` 独立折叠并持久化；
 * - 仅牌库列表保留滚动，锁定态滚轮热区覆盖整个可滚动列表（不再只有右侧 16px 细条）。
 */
export function PlayerDeckPanel() {
  const { t } = useTranslation();
  const match = useOverlayMatchView();
  const isReplay = useReplayActive();
  const safeHeight = useLayoutStore((s) => s.gameRect.safeViewport.height);

  const panelWidth = useAppearanceStore((s) => s.appearance.panelWidth);

  const [category, setCategory] = useState<DeckFilterCategory>("all");
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [overflowing, setOverflowing] = useState(false);

  // UX-1：统一默认排序（非地 CMC → 颜色序 → 名称；地牌置底且基本地按 平原→…→荒野 殿后）。
  const sortedDeck = useMemo(
    () => sortDeckEntries(match.playerDeck),
    [match.playerDeck]
  );
  const categoryCounts = useMemo(() => {
    const counts = {} as Record<DeckFilterCategory, number>;
    for (const option of DECK_FILTER_OPTIONS) {
      counts[option.key] = 0;
    }
    for (const entry of sortedDeck) {
      for (const option of DECK_FILTER_OPTIONS) {
        if (matchesDeckFilter(entry.card, option.key)) {
          counts[option.key] += entry.remainingCount;
        }
      }
    }
    return counts;
  }, [sortedDeck]);
  const visibleDeck = useMemo(
    () => sortedDeck.filter((entry) => matchesDeckFilter(entry.card, category)),
    [sortedDeck, category]
  );

  const lib = Math.max(0, match.playerLibraryCount);
  const landPct = lib > 0 ? Math.round((match.playerLandsRemaining / lib) * 100) : 0;
  const spellPct = lib > 0 ? Math.max(0, 100 - landPct) : 0;
  const listMaxHeight = Math.max(240, Math.round((safeHeight || 1080) - 200));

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
    // 筛选项/列表行数变化会推移滚动条热区，主动重同步一次坐标。
    requestHotzoneResync();
  }, [visibleDeck.length, overflowing, category]);

  return (
    <DraggableOverlayPanel
      panelKey="playerDeck"
      title={t("overlay.playerDeckTitle")}
      widthPx={panelWidth}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* 固定外层 Header：只显示概览，不折叠整块内容 */}
        <div className="flex items-center justify-between border-b border-hairline px-1 pb-1.5">
          <span className="min-w-0 truncate text-xs font-semibold text-text-primary">
            {t("overlay.playerDeckTitle")}
          </span>
          <div className="flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
            <span className="rounded-full bg-white/10 px-1.5 py-0.5 font-semibold text-text-primary">
              {t("overlay.libraryCount", { count: lib })}
            </span>
            <span className="rounded-full bg-white/10 px-1.5 py-0.5 text-text-secondary">
              {t("overlay.turn", { turn: match.turnNumber })}
            </span>
          </div>
        </div>

        {/* 回放专属：己方手牌（独立折叠，自然高度不滚动） */}
        {isReplay && <ReplayPlayerHandSection />}

        {/* 牌库子区：独立折叠（沿用既有 playerDeck 键），仅此列表保留滚动 */}
        <OverlaySection
          panelKey="playerDeck"
          title={t("overlay.playerDeckTitle")}
          count={lib}
        >
          <div className="space-y-2">
            <div className="flex items-center justify-between text-[10px] tabular-nums text-text-secondary">
              <span className="rounded-full bg-white/10 px-1.5 py-0.5">
                {t("overlay.turn", { turn: match.turnNumber })}
              </span>
              {match.onPlay !== null && (
                <span className="rounded-full bg-accent-trick/15 px-1.5 py-0.5 text-accent-trick">
                  {match.onPlay ? t("overlay.onPlay") : t("overlay.onDraw")}
                </span>
              )}
              <span className="truncate">{match.formatLabel}</span>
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

            {/* UX-2：3×2 等宽网格分类栏（锁定态可直接点） */}
            <Hotzone
              id="deck-type-filter"
              className="grid grid-cols-3 gap-1 rounded-lg border border-white/5 bg-black/30 p-1 text-[10px]"
            >
              {DECK_FILTER_OPTIONS.map((option) => (
                <button
                  key={option.key}
                  type="button"
                  onClick={() => setCategory(option.key)}
                  className={`flex items-center justify-between gap-1 rounded px-1.5 py-0.5 leading-tight transition-colors ${
                    category === option.key
                      ? "bg-accent-trick/20 font-medium text-accent-trick ring-1 ring-inset ring-accent-trick/35"
                      : "text-text-secondary hover:bg-white/5 hover:text-text-primary"
                  }`}
                >
                  <span className="truncate">{t(option.labelKey)}</span>
                  <span
                    className={`text-[9px] tabular-nums ${
                      category === option.key ? "opacity-95" : "opacity-75"
                    }`}
                  >
                    {categoryCounts[option.key]}
                  </span>
                </button>
              ))}
            </Hotzone>

            {/* 牌库列表：唯一的滚动区；锁定态滚轮热区覆盖整个列表 */}
            <Hotzone id="match-deck-scroll" enabled={overflowing}>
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
            </Hotzone>
          </div>
        </OverlaySection>

        {/* 回放专属：己方战场/坟场/放逐（各自独立折叠，默认坟场/放逐折叠） */}
        {isReplay && <ReplayPlayerZones />}
      </div>
    </DraggableOverlayPanel>
  );
}
