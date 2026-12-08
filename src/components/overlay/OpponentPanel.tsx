import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import {
  DECK_FILTER_OPTIONS,
  deckCategory,
  sortDeckEntries,
  type DeckCategory,
} from "@/lib/deckSort";
import { useMatchStore } from "@/stores/matchStore";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import type { CardMeta, ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";

const MANA_COLORS: { color: ManaColor; bg: string }[] = [
  { color: "W", bg: "bg-mana-W text-black" },
  { color: "U", bg: "bg-mana-U text-white" },
  { color: "B", bg: "bg-mana-B text-white" },
  { color: "R", bg: "bg-mana-R text-white" },
  { color: "G", bg: "bg-mana-G text-white" },
];

interface MergedCard {
  card: CardMeta;
  count: number;
  justChanged?: "drawn" | "added" | "played";
}

export function OpponentPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const isLimited = match.formatCategory === "limited";
  const [category, setCategory] = useState<DeckCategory>("all");
  const openMana = match.opponentOpenMana;

  // F4：对方不再按坟场/放逐/手牌/战场拆区，所有已暴露明牌按 arenaId 去重合并数量。
  const mergedCards = useMemo<MergedCard[]>(() => {
    const byArenaId = new Map<number, MergedCard>();
    const add = (
      card: CardMeta,
      count: number,
      justChanged?: MergedCard["justChanged"]
    ) => {
      const previous = byArenaId.get(card.arenaId);
      if (previous) {
        previous.count += count;
        previous.justChanged = previous.justChanged ?? justChanged;
        return;
      }
      byArenaId.set(card.arenaId, { card, count, justChanged });
    };

    for (const entry of match.opponentPlayed) {
      add(entry.card, entry.remainingCount, entry.justChanged);
    }
    for (const slot of match.opponentHandSlots) {
      if (slot.revealedCard) {
        add(slot.revealedCard, 1);
      }
    }
    for (const threat of match.opponentThreats) {
      // 威胁通常是 opponentPlayed 的子集（同一张已出牌生物）；只有尚未收录时才补一条，
      // 避免 Phase 4 接入真实威胁数据后按 arenaId 重复 +1。
      if (!byArenaId.has(threat.card.arenaId)) {
        add(threat.card, 1);
      }
    }
    return Array.from(byArenaId.values());
  }, [match.opponentPlayed, match.opponentHandSlots, match.opponentThreats]);

  // H4：对方牌库与己方共用默认排序（CMC → 颜色 → 名称）。
  const sortedCards = useMemo(() => sortDeckEntries(mergedCards), [mergedCards]);

  const categoryCounts = useMemo(() => {
    const counts = new Map<DeckCategory, number>([["all", sortedCards.length]]);
    for (const entry of sortedCards) {
      const key = deckCategory(entry.card);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return counts;
  }, [sortedCards]);
  const visibleCards = useMemo(
    () =>
      category === "all"
        ? sortedCards
        : sortedCards.filter((entry) => deckCategory(entry.card) === category),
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
      widthPx={270}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-hairline px-1 pb-1.5">
          <span className="text-xs font-semibold text-text-primary">
            {t("overlay.opponentDeckTitle")}
          </span>
          <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary tabular-nums">
            {t("overlay.cardCount", { count: visibleCards.length })}
          </span>
        </div>

        {/* 限制赛开放费用行；非限制赛完全不渲染 */}
        {isLimited && (
          <div className="flex items-center justify-between rounded-lg bg-black/35 px-2 py-1 text-[10px] text-text-secondary tabular-nums">
            <span className="truncate">
              {t("overlay.openManaLabel", { total: openMana.totalOpenMana })}
            </span>
            <span className="flex shrink-0 items-center gap-0.5">
              {MANA_COLORS.map(({ color, bg }) => {
                const count = openMana.availableColors[color] ?? 0;
                return (
                  <span
                    key={color}
                    className={`flex h-3.5 w-3.5 items-center justify-center rounded-full text-[8px] font-semibold tabular-nums ${bg} ${
                      count > 0 ? "" : "opacity-25"
                    }`}
                  >
                    {count}
                  </span>
                );
              })}
            </span>
          </div>
        )}

        {/* 对方牌库筛选（与己方一致，Phase 3g 后续） */}
        <Hotzone
          id="opp-deck-type-filter"
          className="flex flex-wrap items-center gap-0.5 rounded px-0.5 py-0.5 text-[10px]"
        >
          {DECK_FILTER_OPTIONS.map((option) => (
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

        {/* 对方牌库：所有已暴露明牌统一列表 */}
        <div className="space-y-1 border-t border-hairline pt-2">
          <div className="px-0.5 text-[10px] font-medium text-text-secondary">
            {t("overlay.opponentDeckTitle")}
          </div>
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
      </div>
    </DraggableOverlayPanel>
  );
}
