import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp, Layers, Sparkles } from "lucide-react";

import { CardBar } from "@/components/card/CardBar";
import { Hotzone } from "@/components/overlay/Hotzone";
import { sortDeckEntries } from "@/lib/deckSort";
import { computeHandDelta } from "@/lib/replayHandDelta";
import { useReplayStore } from "@/stores/replayStore";
import { useMatchStore } from "@/stores/matchStore";
import type { CardMeta } from "@/types/tracker";

/**
 * 回放专属：己方手牌区（Issue #87 改为独立卡片区块，与下方牌库列表明显区分）。
 * 标题显示手牌总数，本帧新抓牌标 +NEW，同名多张按 ×N 展示。
 */
export function ReplayPlayerHandSection() {
  const { t } = useTranslation();
  const frame = useReplayStore((s) => s.frame);
  const previousSnapshot = useReplayStore((s) => s.previousSnapshot);
  const cardCache = useMatchStore((s) => s.cardCache);
  const [collapsed, setCollapsed] = useState(false);

  const snapshot = frame?.snapshot;
  const delta = useMemo(
    () => computeHandDelta(previousSnapshot, snapshot),
    [previousSnapshot, snapshot]
  );
  const addedIds = useMemo(
    () => new Set(delta.addedPlayer),
    [delta.addedPlayer]
  );
  const entries = useMemo(() => {
    const rows = (snapshot?.playerHand ?? [])
      .map((entry) => {
        const card = cardCache[entry.arenaId];
        if (!card) {
          return null;
        }
        return {
          card,
          count: Math.max(entry.initialCount, entry.remainingCount, 1),
        };
      })
      .filter((row): row is { card: CardMeta; count: number } => row !== null);
    return sortDeckEntries(rows);
  }, [snapshot, cardCache]);
  const handCount = snapshot?.playerHand?.reduce(
    (sum, card) => sum + Math.max(card.remainingCount, card.initialCount, 1),
    0
  ) ?? 0;

  return (
    <div className="space-y-1.5 rounded-lg border border-accent-trick/30 bg-accent-trick/[0.06] p-1.5">
      <Hotzone id="replay-player-hand-header" hoverHighlight={false}>
        <button
          type="button"
          onClick={() => setCollapsed((value) => !value)}
          className="flex w-full items-center justify-between gap-2 text-left"
        >
          <span className="flex items-center gap-1 text-[10px] font-semibold text-accent-trick">
            <Sparkles className="h-3 w-3" />
            {t("overlay.replay.playerHand")}
            <span className="rounded-full bg-accent-trick/15 px-1.5 py-0.5 tabular-nums">
              {handCount}
            </span>
          </span>
          <span className="flex items-center gap-1 text-[10px] tabular-nums">
            {delta.addedPlayer.length > 0 && (
              <span className="rounded-full bg-accent-picked/20 px-1.5 py-0.5 text-accent-picked">
                +{delta.addedPlayer.length} {t("overlay.replay.newBadge")}
              </span>
            )}
            {delta.removedPlayer.length > 0 && (
              <span className="rounded-full bg-threat-A/20 px-1.5 py-0.5 text-threat-A">
                −{delta.removedPlayer.length}
              </span>
            )}
            {collapsed ? (
              <ChevronDown className="h-3 w-3 text-text-secondary" />
            ) : (
              <ChevronUp className="h-3 w-3 text-text-secondary" />
            )}
          </span>
        </button>
      </Hotzone>
      {!collapsed && (
        <div className="overlay-scroll max-h-[200px] space-y-1 overflow-y-auto pr-0.5">
          {entries.length === 0 ? (
            <div className="rounded-lg border border-dashed border-hairline px-2 py-2 text-center text-[10px] text-text-secondary">
              {t("overlay.replay.noCards")}
            </div>
          ) : (
            entries.map((entry) => (
              <CardBar
                key={`replay-hand-${entry.card.arenaId}`}
                hoverId={`replay-hand-${entry.card.arenaId}`}
                card={entry.card}
                context="match"
                rightText={entry.count > 1 ? `×${entry.count}` : undefined}
                justChanged={
                  addedIds.has(entry.card.arenaId) ? "added" : undefined
                }
              />
            ))
          )}
        </div>
      )}
    </div>
  );
}

/** 回放专属：对手手牌（实时张数 + 本帧增减 + 已明牌 + 暗牌槽）。 */
export function ReplayOpponentHandSection() {
  const { t } = useTranslation();
  const frame = useReplayStore((s) => s.frame);
  const previousSnapshot = useReplayStore((s) => s.previousSnapshot);
  const cardCache = useMatchStore((s) => s.cardCache);
  const [collapsed, setCollapsed] = useState(false);

  const snapshot = frame?.snapshot;
  const count = snapshot?.opponentHandCount ?? 0;
  const delta = computeHandDelta(previousSnapshot, snapshot);
  const revealedCards = (snapshot?.opponentRevealedHandGrpIds ?? [])
    .map((arenaId) => cardCache[arenaId])
    .filter((card): card is CardMeta => Boolean(card));
  const hiddenSlots = Math.max(0, count - revealedCards.length);

  return (
    <div className="space-y-1.5 rounded-lg border border-hairline bg-black/25 p-1.5">
      <Hotzone id="replay-opponent-hand-header" hoverHighlight={false}>
        <button
          type="button"
          onClick={() => setCollapsed((value) => !value)}
          className="flex w-full items-center justify-between gap-2 text-left"
        >
          <span className="flex items-center gap-1 text-[10px] font-semibold text-text-secondary">
            <Layers className="h-3 w-3 text-accent-pick" />
            {t("overlay.replay.opponentHand")}
            <span className="rounded-full bg-white/10 px-1.5 py-0.5 tabular-nums">
              {count}
            </span>
          </span>
          <span className="flex items-center gap-1 text-[10px] tabular-nums">
            {delta.opponentDelta !== 0 && (
              <span
                className={`rounded-full px-1.5 py-0.5 ${
                  delta.opponentDelta > 0
                    ? "bg-accent-trick/20 text-accent-trick"
                    : "bg-threat-A/20 text-threat-A"
                }`}
              >
                {delta.opponentDelta > 0 ? "+" : ""}
                {delta.opponentDelta}
              </span>
            )}
            {collapsed ? (
              <ChevronDown className="h-3 w-3 text-text-secondary" />
            ) : (
              <ChevronUp className="h-3 w-3 text-text-secondary" />
            )}
          </span>
        </button>
      </Hotzone>
      {!collapsed && (
        <div className="space-y-1">
          {revealedCards.length > 0 && (
            <div className="overlay-scroll max-h-[140px] space-y-1 overflow-y-auto pr-0.5">
              {revealedCards.map((card) => (
                <CardBar
                  key={`replay-opp-revealed-${card.arenaId}`}
                  hoverId={`replay-opp-revealed-${card.arenaId}`}
                  card={card}
                  context="match"
                />
              ))}
            </div>
          )}
          {hiddenSlots > 0 && (
            <div className="flex items-center gap-1 rounded-lg bg-black/25 px-2 py-1 text-[10px] text-text-secondary">
              <span className="flex gap-0.5">
                {Array.from({ length: Math.min(hiddenSlots, 7) }).map(
                  (_, index) => (
                    <span
                      key={`hidden-${index}`}
                      className="h-3 w-2 rounded-[1px] border border-white/20 bg-white/10"
                    />
                  )
                )}
              </span>
              <span className="tabular-nums">
                {t("overlay.replay.hiddenSlots", { count: hiddenSlots })}
              </span>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
