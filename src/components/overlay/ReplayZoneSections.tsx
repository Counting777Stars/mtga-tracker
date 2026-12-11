import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp } from "lucide-react";

import { CardBar } from "@/components/card/CardBar";
import { Hotzone } from "@/components/overlay/Hotzone";
import { useOverlaySnapshot } from "@/lib/overlayView";
import { sortDeckEntries } from "@/lib/deckSort";
import { useMatchStore } from "@/stores/matchStore";
import type { CardMeta, MatchLiveCardCount } from "@/types/tracker";

interface ZoneListProps {
  id: string;
  labelKey: string;
  cards: MatchLiveCardCount[] | undefined;
}

/** 回放专属紧凑只读区列表（战场/坟场/放逐）；空区不渲染，避免面板噪音。 */
function ZoneList({ id, labelKey, cards }: ZoneListProps) {
  const { t } = useTranslation();
  const cardCache = useMatchStore((state) => state.cardCache);
  const [collapsed, setCollapsed] = useState(false);

  const entries = useMemo(() => {
    const rows = (cards ?? [])
      .map((entry) => {
        const card = cardCache[entry.arenaId];
        if (!card) {
          return null;
        }
        return {
          card,
          count: Math.max(entry.initialCount, entry.remainingCount),
        };
      })
      .filter((row): row is { card: CardMeta; count: number } => row !== null);
    return sortDeckEntries(rows);
  }, [cards, cardCache]);
  const total = entries.reduce((sum, entry) => sum + entry.count, 0);

  if (total === 0) {
    return null;
  }

  return (
    <div className="space-y-1">
      <Hotzone id={id} className="px-1">
        <button
          type="button"
          onClick={() => setCollapsed((value) => !value)}
          className="flex w-full items-center justify-between gap-2 text-left"
        >
          <span className="text-[10px] font-semibold text-text-secondary">
            {t(labelKey)}
          </span>
          <span className="flex items-center gap-1 text-[10px] tabular-nums">
            <span className="rounded-full bg-white/10 px-1.5 py-0.5 text-text-secondary">
              {total}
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
        <div className="overlay-scroll max-h-[150px] space-y-1 overflow-y-auto pr-0.5">
          {entries.map((entry) => (
            <CardBar
              key={`${id}-${entry.card.arenaId}`}
              hoverId={`${id}-${entry.card.arenaId}`}
              card={entry.card}
              context="match"
              rightText={entry.count > 1 ? `×${entry.count}` : undefined}
            />
          ))}
        </div>
      )}
    </div>
  );
}

/** 回放专属：己方战场/坟场/放逐（挂载在己方牌库面板底部，仅回放模式）。 */
export function ReplayPlayerZones() {
  const snapshot = useOverlaySnapshot();
  return (
    <div className="space-y-1 border-t border-hairline pt-2">
      <ZoneList
        id="replay-player-battlefield"
        labelKey="overlay.replay.battlefield"
        cards={snapshot?.playerBattlefield}
      />
      <ZoneList
        id="replay-player-graveyard"
        labelKey="overlay.replay.graveyard"
        cards={snapshot?.playerGraveyard}
      />
      <ZoneList
        id="replay-player-exile"
        labelKey="overlay.replay.exile"
        cards={snapshot?.playerExile}
      />
    </div>
  );
}

/** 回放专属：对手战场/坟场/放逐（挂载在对手面板，仅回放模式）。 */
export function ReplayOpponentZones() {
  const snapshot = useOverlaySnapshot();
  return (
    <div className="space-y-1 border-t border-hairline pt-2">
      <ZoneList
        id="replay-opponent-battlefield"
        labelKey="overlay.replay.battlefield"
        cards={snapshot?.opponentBattlefield}
      />
      <ZoneList
        id="replay-opponent-graveyard"
        labelKey="overlay.replay.graveyard"
        cards={snapshot?.opponentGraveyard}
      />
      <ZoneList
        id="replay-opponent-exile"
        labelKey="overlay.replay.exile"
        cards={snapshot?.opponentExile}
      />
    </div>
  );
}
