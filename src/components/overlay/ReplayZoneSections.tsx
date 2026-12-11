import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { CardBar } from "@/components/card/CardBar";
import { OverlaySection } from "@/components/overlay/OverlaySection";
import { useOverlaySnapshot } from "@/lib/overlayView";
import { sortDeckEntries } from "@/lib/deckSort";
import type { CollapsiblePanelKey } from "@/lib/panelCollapse";
import { useMatchStore } from "@/stores/matchStore";
import type { CardMeta, MatchLiveCardCount } from "@/types/tracker";

interface ZoneListProps {
  panelKey: CollapsiblePanelKey;
  labelKey: string;
  cards: MatchLiveCardCount[] | undefined;
}

/** 回放专属紧凑只读区列表（战场/坟场/放逐）；空区不渲染，避免面板噪音与浪费高度。 */
function ZoneList({ panelKey, labelKey, cards }: ZoneListProps) {
  const { t } = useTranslation();
  const cardCache = useMatchStore((state) => state.cardCache);

  const entries = useMemo(() => {
    const rows = (cards ?? [])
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
  }, [cards, cardCache]);
  const total = entries.reduce((sum, entry) => sum + entry.count, 0);

  if (total === 0) {
    return null;
  }

  return (
    <OverlaySection
      panelKey={panelKey}
      title={t(labelKey)}
      count={total}
      bodyClassName="space-y-1"
    >
      {entries.map((entry) => (
        <CardBar
          key={`${panelKey}-${entry.card.arenaId}`}
          hoverId={`${panelKey}-${entry.card.arenaId}`}
          card={entry.card}
          context="match"
          rightText={entry.count > 1 ? `×${entry.count}` : undefined}
        />
      ))}
    </OverlaySection>
  );
}

/** 回放专属：己方战场/坟场/放逐（挂载在己方牌库面板内，仅回放模式）。 */
export function ReplayPlayerZones() {
  const snapshot = useOverlaySnapshot();
  return (
    <>
      <ZoneList
        panelKey="playerBattlefield"
        labelKey="overlay.replay.battlefield"
        cards={snapshot?.playerBattlefield}
      />
      <ZoneList
        panelKey="playerGraveyard"
        labelKey="overlay.replay.graveyard"
        cards={snapshot?.playerGraveyard}
      />
      <ZoneList
        panelKey="playerExile"
        labelKey="overlay.replay.exile"
        cards={snapshot?.playerExile}
      />
    </>
  );
}

/** 回放专属：对手战场/坟场/放逐（挂载在对手面板，仅回放模式）。 */
export function ReplayOpponentZones() {
  const snapshot = useOverlaySnapshot();
  return (
    <>
      <ZoneList
        panelKey="opponentBattlefield"
        labelKey="overlay.replay.battlefield"
        cards={snapshot?.opponentBattlefield}
      />
      <ZoneList
        panelKey="opponentGraveyard"
        labelKey="overlay.replay.graveyard"
        cards={snapshot?.opponentGraveyard}
      />
      <ZoneList
        panelKey="opponentExile"
        labelKey="overlay.replay.exile"
        cards={snapshot?.opponentExile}
      />
    </>
  );
}
