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
import { useLayoutStore } from "@/stores/layoutStore";
import { useOverlayMatchView, useOverlaySnapshot } from "@/lib/overlayView";
import { useReplayActive } from "@/stores/replayStore";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { mergeOpponentCards } from "@/lib/opponentCards";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";
import { ReplayOpponentHandSection } from "./ReplayHandSections";
import { ReplayOpponentZones } from "./ReplayZoneSections";
import { ThreatTricksSection } from "./ThreatTricksSection";
import { ArchetypeCandidatesSection } from "./ArchetypeCandidatesSection";

export function OpponentPanel() {
  const { t } = useTranslation();
  const match = useOverlayMatchView();
  const overlaySnapshot = useOverlaySnapshot();
  const isReplay = useReplayActive();
  const opponentHandCount = overlaySnapshot?.opponentHandCount ?? 0;
  const isLimited = match.formatCategory === "limited";
  const [category, setCategory] = useState<DeckFilterCategory>("all");
  // Issue #69：外层不再整块折叠；牌库信息子区独立折叠，威胁区由 ThreatTricksSection 自己管理。
  const [deckCollapsed, setDeckCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage).opponentDeck
  );
  const panelWidth = useAppearanceStore((s) => s.appearance.panelWidth);
  const isEditMode = useLayoutStore((s) => s.isEditMode);

  const toggleDeckCollapsed = () => {
    if (isEditMode) {
      // 编辑态整条 Header 让给拖拽，避免误折叠。
      return;
    }
    const next = !deckCollapsed;
    setDeckCollapsed(next);
    savePanelCollapseState(
      "opponentDeck",
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
    // 折叠会卸载筛选栏/列表/滚动条热区，必须立刻重同步。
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
  // P1（Neon #90）：`opponentDeck` 子区可折叠，滚动容器会卸载重建，使用 callback ref state
  // 才能在每次展开后重新建立 ResizeObserver/溢出状态（否则锁定态滚轮热区永久失效）。
  const [opponentScrollEl, setOpponentScrollEl] = useState<HTMLDivElement | null>(
    null
  );
  const [opponentOverflowing, setOpponentOverflowing] = useState(false);
  useEffect(() => {
    if (!opponentScrollEl) {
      setOpponentOverflowing(false);
      return;
    }
    const sync = () => {
      setOpponentOverflowing(
        opponentScrollEl.scrollHeight > opponentScrollEl.clientHeight + 2
      );
    };
    const rafId = window.requestAnimationFrame(sync);
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
    observer?.observe(opponentScrollEl);
    return () => {
      window.cancelAnimationFrame(rafId);
      observer?.disconnect();
    };
  }, [opponentScrollEl, visibleCards.length]);
  // 面板内容高度变化会把同面板热区推移，主动重同步一次。
  // 必须放 useEffect：渲染阶段调用副作用会违反 React 纯函数约束（Phase 3f P3-2）。
  useEffect(() => {
    requestHotzoneResync();
  }, [resyncKey, opponentOverflowing]);

  return (
    <DraggableOverlayPanel
      panelKey="opponent"
      title={t("overlay.opponentDeckTitle")}
      widthPx={panelWidth}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* 固定外层 Header：不做整块折叠（#69） */}
        <div className="flex items-center justify-between border-b border-hairline px-1 pb-1.5">
          <span className="min-w-0 truncate text-xs font-semibold text-text-primary">
            {t("overlay.opponentDeckTitle")}
          </span>
          <div className="flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-text-secondary">
              {t("overlay.cardCount", { count: visibleCards.length })}
            </span>
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-text-secondary">
              {t("overlay.opponentHandCount", { count: opponentHandCount })}
            </span>
          </div>
        </div>

        {/* 区块 1：限制赛威胁/互动；非限制赛只保留基本对手套牌识别。 */}
        {isLimited && <ThreatTricksSection />}
        {!isLimited && <ArchetypeCandidatesSection />}

        {/* 回放专属：对手手牌变化区（仅回放模式挂载） */}
        {isReplay && <ReplayOpponentHandSection />}

        {/* 回放专属：对手战场/坟场/放逐紧凑列表 */}
        {isReplay && <ReplayOpponentZones />}

        {/* 区块 2：牌库信息（筛选 + 明牌列表，独立折叠） */}
        <div className="space-y-2 border-t border-hairline pt-2">
          <Hotzone
            id="opponent-deck-header"
            className="flex items-center justify-between gap-2 px-1"
          >
            <button
              type="button"
              aria-expanded={!deckCollapsed}
              aria-label={t(
                deckCollapsed ? "overlay.panelExpand" : "overlay.panelCollapse"
              )}
              onClick={toggleDeckCollapsed}
              className={`flex w-full min-w-0 items-center justify-between gap-2 text-left ${
                isEditMode ? "pointer-events-none" : ""
              }`}
            >
              <span className="min-w-0 truncate text-[10px] font-semibold text-text-secondary">
                {t("overlay.opponentDeckInfo")}
              </span>
              <span className="flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
                <span className="rounded-full bg-white/10 px-1.5 py-0.5 text-text-secondary">
                  {t("overlay.cardCount", { count: visibleCards.length })}
                </span>
                {deckCollapsed ? (
                  <ChevronDown className="h-3 w-3 text-text-secondary" />
                ) : (
                  <ChevronUp className="h-3 w-3 text-text-secondary" />
                )}
              </span>
            </button>
          </Hotzone>

          {!deckCollapsed && (
            <>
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

              {visibleCards.length === 0 ? (
                <div className="rounded-lg border border-dashed border-hairline px-2 py-3 text-center text-[10px] text-text-secondary">
                  {t("overlay.opponentDeckEmpty")}
                </div>
              ) : (
                <Hotzone id="opponent-deck-scroll" enabled={opponentOverflowing}>
                  <div
                    ref={setOpponentScrollEl}
                    className="overlay-scroll max-h-[280px] space-y-1 overflow-y-auto pr-0.5"
                  >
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
                </Hotzone>
              )}
            </>
          )}
        </div>
      </div>
    </DraggableOverlayPanel>
  );
}
