import { useEffect, useMemo, useState } from "react";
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
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useMatchStore } from "@/stores/matchStore";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { mergeOpponentCards } from "@/lib/opponentCards";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";
import { ThreatTricksSection } from "./ThreatTricksSection";

export function OpponentPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const opponentHandCount = useMatchStore(
    (s) => s.liveSnapshot?.opponentHandCount ?? 0
  );
  const isLimited = match.formatCategory === "limited";
  const [category, setCategory] = useState<DeckFilterCategory>("all");
  const [collapsed, setCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage).opponent
  );
  const panelWidth = useAppearanceStore((s) => s.appearance.panelWidth);

  const toggleCollapsed = () => {
    const next = !collapsed;
    setCollapsed(next);
    savePanelCollapseState(
      "opponent",
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
    // 折叠会卸载 ThreatTricksSection/筛选栏热区，必须立刻重同步。
    requestHotzoneResync();
  };

  // F4：对方不再按坟场/放逐/手牌/战场拆区；FIX-OPP-COUNT：合并口径收敛到
  // `mergeOpponentCards`（revealed hand 与 opponentPlayed 同键取 Math.max，不再相加）。
  const mergedCards = useMemo(
    () =>
      mergeOpponentCards(
        match.opponentPlayed,
        match.opponentHandSlots,
        match.opponentThreats
      ),
    [match.opponentPlayed, match.opponentHandSlots, match.opponentThreats]
  );

  // UX-1：对方牌库与己方共用排序、筛选与计数口径。
  const sortedCards = useMemo(() => sortDeckEntries(mergedCards), [mergedCards]);
  const categoryCounts = useMemo(() => {
    const counts = {} as Record<DeckFilterCategory, number>;
    for (const option of DECK_FILTER_OPTIONS) {
      counts[option.key] = 0;
    }
    for (const entry of sortedCards) {
      for (const option of DECK_FILTER_OPTIONS) {
        if (matchesDeckFilter(entry.card, option.key)) {
          counts[option.key] += 1;
        }
      }
    }
    return counts;
  }, [sortedCards]);
  const visibleCards = useMemo(
    () => sortedCards.filter((entry) => matchesDeckFilter(entry.card, category)),
    [sortedCards, category]
  );

  const resyncKey = visibleCards.map((entry) => entry.card.arenaId).join(",");
  // 面板内容高度变化会把同面板热区推移，主动重同步一次。
  // 必须放 useEffect：渲染阶段调用副作用会违反 React 纯函数约束（Phase 3f P3-2）。
  useEffect(() => {
    requestHotzoneResync();
  }, [resyncKey]);

  return (
    <DraggableOverlayPanel
      panelKey="opponent"
      title={t("overlay.opponentDeckTitle")}
      widthPx={panelWidth}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <Hotzone
          id="opponent-header"
          className="flex items-center justify-between border-b border-hairline px-1 pb-1.5"
        >
          <span className="min-w-0 truncate text-xs font-semibold text-text-primary">
            {t("overlay.opponentDeckTitle")}
          </span>
          <div className="flex shrink-0 items-center gap-1">
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary tabular-nums">
              {t("overlay.cardCount", { count: visibleCards.length })}
            </span>
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary tabular-nums">
              {t("overlay.opponentHandCount", {
                count: opponentHandCount,
              })}
            </span>
            <button
              type="button"
              aria-expanded={!collapsed}
              aria-label={t(
                collapsed ? "overlay.panelExpand" : "overlay.panelCollapse"
              )}
              onClick={toggleCollapsed}
              className="flex h-4 w-4 items-center justify-center rounded text-text-secondary transition-colors hover:bg-white/10 hover:text-text-primary"
            >
              {collapsed ? (
                <ChevronDown className="h-3 w-3" />
              ) : (
                <ChevronUp className="h-3 w-3" />
              )}
            </button>
          </div>
        </Hotzone>

        {!collapsed && (
          <>
        {/* Phase 4A-3：限制赛开放费用 + 威胁互动区（内嵌，无独立挂件/锚点） */}
        {isLimited && <ThreatTricksSection />}

        {/* UX-2：3×2 等宽网格分类栏（与己方一致，无横向滚动条、锁定态可直接点） */}
        <Hotzone
          id="opp-type-filter"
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

        {/* 对方牌库：所有已暴露明牌统一列表 */}
        <div className="space-y-1 border-t border-hairline pt-2">
          {visibleCards.length === 0 ? (
            <div className="rounded-lg border border-dashed border-hairline px-2 py-3 text-center text-[10px] text-text-secondary">
              {t("overlay.opponentDeckEmpty")}
            </div>
          ) : (
            <div className="overlay-scroll max-h-[280px] space-y-1 overflow-y-auto pr-0.5">
              {visibleCards.map((entry) => (
                <CardBar
                  key={`opp-merged-${entry.card.arenaId}`}
                  hoverId={`opp-merged-${entry.card.arenaId}`}
                  card={entry.card}
                  context="match"
                  rightText={`×${entry.count}`}
                  remainingCount={entry.count}
                  justChanged={entry.justChanged}
                />
              ))}
            </div>
          )}
        </div>
        </>
        )}
      </div>
    </DraggableOverlayPanel>
  );
}
