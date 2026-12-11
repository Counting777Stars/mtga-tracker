import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import {
  DECK_FILTER_OPTIONS,
  matchesDeckFilter,
  sortDeckEntries,
  type DeckFilterCategory,
} from "@/lib/deckSort";
import {
  loadPanelCollapseState,
  savePanelCollapseState,
} from "@/lib/panelCollapse";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useOverlayMatchView } from "@/lib/overlayView";
import { useReplayActive } from "@/stores/replayStore";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";
import { ReplayPlayerHandSection } from "./ReplayHandSections";
import { ReplayPlayerZones } from "./ReplayZoneSections";

export function PlayerDeckPanel() {
  const { t } = useTranslation();
  const match = useOverlayMatchView();
  const isReplay = useReplayActive();
  const safeHeight = useLayoutStore((s) => s.gameRect.safeViewport.height);
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const panelWidth = useAppearanceStore((s) => s.appearance.panelWidth);

  const [category, setCategory] = useState<DeckFilterCategory>("all");
  const [collapsed, setCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage).playerDeck
  );
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [overflowing, setOverflowing] = useState(false);

  const toggleCollapsed = () => {
    if (isEditMode) {
      // 编辑态整块 Header 让给拖拽，避免一拖就误折叠。
      return;
    }
    const next = !collapsed;
    setCollapsed(next);
    savePanelCollapseState(
      "playerDeck",
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
    // 折叠会卸载筛选/滚动条热区，必须立刻重同步，避免旧坐标残留。
    requestHotzoneResync();
  };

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
        {/* Panel Header */}
        <div className="space-y-1 border-b border-hairline px-1 pb-2">
          <Hotzone
            id="player-deck-header"
            className="flex items-center justify-between gap-2"
          >
            <button
              type="button"
              aria-expanded={!collapsed}
              aria-label={t(
                collapsed ? "overlay.panelExpand" : "overlay.panelCollapse"
              )}
              onClick={toggleCollapsed}
              className={`flex w-full min-w-0 items-center justify-between gap-2 text-left ${
                isEditMode ? "pointer-events-none" : ""
              }`}
            >
              <span className="min-w-0 truncate text-xs font-semibold text-text-primary">
                {t("overlay.playerDeckTitle")}
              </span>
              <span className="flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
                <span className="rounded-full bg-white/10 px-1.5 py-0.5 font-semibold text-text-primary">
                  {t("overlay.libraryCount", { count: lib })}
                </span>
                {collapsed ? (
                  <ChevronDown className="h-3 w-3 text-text-secondary" />
                ) : (
                  <ChevronUp className="h-3 w-3 text-text-secondary" />
                )}
              </span>
            </button>
          </Hotzone>

          {!collapsed && (
            <>
              <div className="flex items-center justify-between text-[10px] tabular-nums text-text-secondary">
                <span className="rounded-full bg-white/10 px-1.5 py-0.5">
                  {t("overlay.turn", { turn: match.turnNumber })}
                </span>
                {match.onPlay !== null && (
                  <span className="rounded-full bg-accent-trick/15 px-1.5 py-0.5 text-accent-trick">
                    {match.onPlay ? t("overlay.onPlay") : t("overlay.onDraw")}
                  </span>
                )}
              </div>

              <div className="flex items-center justify-between text-[11px] text-text-secondary tabular-nums">
                <span className="truncate">{match.formatLabel}</span>
              </div>
            </>
          )}

          {!collapsed && (
            <>
              <div className="flex items-center justify-between rounded-lg bg-black/35 px-2 py-1 text-[10px] text-text-secondary tabular-nums">
                <span>
                  {t("overlay.landRatio", {
                    lands: match.playerLandsRemaining,
                    pct: landPct,
                  })}
                </span>
                <span>{t("overlay.spellRatio", { pct: spellPct })}</span>
              </div>

              {/* UX-2：3×2 等宽网格分类栏（无横向滚动条，高度约 46–50px，锁定态可直接点） */}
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
            </>
          )}
        </div>

        {/* 回放专属：己方手牌变化区（独立卡片区块，与下方牌库列表区分） */}
        {isReplay && <ReplayPlayerHandSection />}
        {isReplay && (
          <div className="flex items-center justify-between border-t border-hairline px-1 pt-2 text-[10px] font-semibold text-text-secondary">
            <span>{t("overlay.replay.deckSection", { count: lib })}</span>
            <span className="tabular-nums">
              {t("overlay.libraryCount", { count: lib })}
            </span>
          </div>
        )}

        {/* Deck Card Bars + 溢出时的滚动条热区（16px） */}
        {!collapsed && (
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
        )}

        {/* 回放专属：己方战场/坟场/放逐紧凑列表 */}
        {isReplay && <ReplayPlayerZones />}
      </div>
    </DraggableOverlayPanel>
  );
}
