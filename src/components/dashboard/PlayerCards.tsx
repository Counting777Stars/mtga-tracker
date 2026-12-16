import { useEffect } from "react";
import { Minus, Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { PreviewTarget } from "./DashboardPreview";
import { getDisplayFrontName } from "@/components/card/colorStyle";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { BuiltLimitedDeck, LimitedDeckEntry } from "@/types/tracker";

export function useDeckCards(deck: BuiltLimitedDeck | null) {
  useEffect(() => {
    if (!deck) return;
    const ids = [...deck.main, ...deck.sideboard].map((entry) => entry.arenaId);
    useMatchStore.setState({ limitedDeckCardIds: ids });
    useMatchStore.getState().ensureCards(ids);
    return () => useMatchStore.setState({ limitedDeckCardIds: [] });
  }, [deck]);
}

export function WorkbenchRow({ entry, main, onMove, disabled }: {
  entry: LimitedDeckEntry; main: boolean; onMove: () => void; disabled?: boolean;
}) {
  const { t } = useTranslation();
  const card = useMatchStore((s) => s.cardCache[entry.arenaId]);
  const lang = useSettingsStore((s) => s.preferredArtLang);
  const name = card ? getDisplayFrontName(card, lang) : entry.nameEn;
  const Icon = main ? Minus : Plus;
  const label = t(main ? "playerHub.remove" : "playerHub.add", { name });
  return (
    <div className="flex min-w-0 items-center gap-1">
      <div className="min-w-0 flex-1">
        {card ? <PreviewTarget card={card}>
          <CardBar hoverId={`builder-${main}-${entry.arenaId}`} card={card}
            context="match" rightText={`×${entry.count}`} />
        </PreviewTarget> :
          <div className="flex gap-2 rounded border-l-4 border-accent-trick bg-gradient-to-r from-sky-950 to-card-bar px-2 py-1 text-xs">
            <span title={name} className="flex-1 truncate">{name}</span>×{entry.count}
          </div>}
      </div>
      <button type="button" aria-label={label} title={label} onClick={onMove} disabled={disabled}
        className="rounded p-1.5 hover:bg-white/10 hover:text-accent-trick disabled:opacity-50"><Icon size={16} /></button>
    </div>
  );
}

export function DeckCurve({ bins }: { bins: number[] }) {
  const peak = Math.max(1, ...bins);
  return (
    <div className="flex items-end gap-1 text-center tabular-nums">
      {bins.map((n,i) => <div key={i} className="flex-1">
        {n}<div className="my-1 rounded-t bg-sky-400/70" style={{height: n * 35 / peak}} />
        <span className="text-text-secondary">{["0–1","2","3","4","5","6+"][i]}</span>
      </div>)}
    </div>
  );
}
