import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { ShieldAlert } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { useMatchStore } from "@/stores/matchStore";
import type { ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { ZoneSection } from "./ZoneSection";
import { requestHotzoneResync } from "@/stores/hotzoneStore";

const MANA_COLORS: { color: ManaColor; bg: string }[] = [
  { color: "W", bg: "bg-mana-W text-black" },
  { color: "U", bg: "bg-mana-U text-white" },
  { color: "B", bg: "bg-mana-B text-white" },
  { color: "R", bg: "bg-mana-R text-white" },
  { color: "G", bg: "bg-mana-G text-white" },
];

export function OpponentPanel() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const isLimited = match.formatCategory === "limited";

  const revealedSlots = match.opponentHandSlots.filter(
    (slot) => slot.revealedCard !== undefined
  );
  const openMana = match.opponentOpenMana;

  useEffect(() => {
    // D-R4 扩展：对手情报内容（明牌/威胁/已出牌/坟场放逐）变化会改变面板高度，
    // 把下方坟场/放逐热区整体推移；ResizeObserver 捕获不到，主动重同步一次。
    requestHotzoneResync();
  }, [
    match.opponentHandSlots.length,
    match.opponentThreats.length,
    match.opponentPlayed.length,
    match.opponentGraveyard.length,
    match.opponentExile.length,
  ]);

  return (
    <DraggableOverlayPanel
      panelKey="opponent"
      title={t("overlay.opponentTitle")}
      widthPx={270}
      zIndexClass="z-10"
    >
      <div className="space-y-2">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-hairline px-1 pb-1.5">
          <span className="text-xs font-semibold text-text-primary">
            {t("overlay.opponentTitle")}
          </span>
          <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary tabular-nums">
            {t("overlay.handCount", { count: match.opponentHandSlots.length })}
          </span>
        </div>

        {/* 3d-2 / D-Q3：限制赛的开放费用合并进对手情报；非限制赛完全不渲染。 */}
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

        {/* Revealed hand cards only (T0 slots removed in 3c-2 / ruling D5). */}
        {revealedSlots.length > 0 && (
          <div className="space-y-1 px-0.5">
            <div className="text-[10px] font-medium text-text-secondary">
              {t("overlay.revealedTitle")}
            </div>
            <div className="space-y-1">
              {revealedSlots.map((slot) => (
                <CardBar
                  key={`revealed-${slot.instanceId}`}
                  hoverId={`revealed-${slot.instanceId}`}
                  card={slot.revealedCard!}
                  context="match"
                />
              ))}
            </div>
          </div>
        )}

        {/* High Threat Monitor (S / A) — Phase 4 数据接入前通常为空 */}
        {match.opponentThreats.length > 0 && (
          <div className="space-y-1 border-t border-hairline pt-2">
            <div className="flex items-center gap-1 px-0.5 text-[10px] font-semibold text-threat-A">
              <ShieldAlert className="h-3 w-3 shrink-0" />
              <span>{t("overlay.threatsTitle")}</span>
            </div>
            <div className="space-y-1">
              {match.opponentThreats.map((threat) => (
                <CardBar
                  key={`threat-${threat.instanceId}`}
                  hoverId={`threat-${threat.instanceId}`}
                  card={threat.card}
                  context="match"
                  rightText={threat.ptText}
                  threatItem={threat}
                />
              ))}
            </div>
          </div>
        )}

        {/* Played cards */}
        {match.opponentPlayed.length > 0 && (
          <div className="space-y-1 border-t border-hairline pt-2">
            <div className="px-0.5 text-[10px] font-medium text-text-secondary">
              {t("overlay.playedTitle")}
            </div>
            <div className="overlay-scroll max-h-[210px] space-y-1 overflow-y-auto pr-0.5">
              {match.opponentPlayed.map((entry) => (
                <CardBar
                  key={`opp-played-${entry.card.arenaId}`}
                  hoverId={`opp-played-${entry.card.arenaId}`}
                  card={entry.card}
                  context="match"
                  rightText={`×${entry.remainingCount}`}
                  justChanged={entry.justChanged}
                  remainingCount={entry.remainingCount}
                />
              ))}
            </div>
          </div>
        )}

        <ZoneSection
          title={t("overlay.opponentGraveyard")}
          entries={match.opponentGraveyard}
          hotzoneId="zone-opponent-graveyard"
        />
        <ZoneSection
          title={t("overlay.opponentExile")}
          entries={match.opponentExile}
          hotzoneId="zone-opponent-exile"
        />
      </div>
    </DraggableOverlayPanel>
  );
}
