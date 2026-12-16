import { BookOpen, ChevronDown } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { ManaCost } from "@/components/card/ManaCost";
import { limitedGuide, type GuideCard } from "@/lib/limitedGuide";
import { useMatchStore } from "@/stores/matchStore";
import type { BuiltLimitedDeck } from "@/types/tracker";
import { PreviewTarget } from "./DashboardPreview";
import { DeckCurve } from "./PlayerCards";

function Example({ row, slot }: { row: GuideCard; slot: string }) {
  return <PreviewTarget card={row.card}>
    <CardBar card={row.card} hoverId={`guide-${slot}-${row.card.arenaId}`}
      context="match" rightText={`×${row.count}`} />
  </PreviewTarget>;
}

export function LimitedGuide({ deck }: { deck: BuiltLimitedDeck }) {
  const { t } = useTranslation();
  const cache = useMatchStore(s => s.cardCache);
  const guide = limitedGuide(deck, cache);
  return (
    <details className="group rounded-xl border border-accent-trick/30 bg-surface text-xs">
      <summary className="flex cursor-pointer list-none flex-wrap items-center gap-2 p-3 focus-visible:outline-accent-trick">
        <BookOpen size={16} className="text-accent-trick" />
        <b className="text-sm">{t("deckGuide.title")}</b>
        <span className="text-text-secondary">{t("deckGuide.source")}</span>
        {guide.state === "ready" && <ManaCost manaCost={guide.colors.map(c => `{${c}}`).join("")} />}
        {guide.state === "adjust" && <span role="status" className="text-amber-300">
          {t("deckGuide.adjust", { total: guide.total })}
        </span>}
        <ChevronDown size={16} className="ml-auto group-open:rotate-180" />
      </summary>
      {guide.state !== "ready" ? (
        <p className="px-3 pb-3 text-text-secondary">{t(guide.state === "adjust" ? "deckGuide.pause" : "deckGuide.missing")}</p>
      ) : (
        <div className="grid gap-4 border-t border-hairline p-3 leading-relaxed text-text-secondary lg:grid-cols-3">
          <section className="min-w-0 space-y-2">
            <h3 className="font-semibold text-accent-trick">{t("deckGuide.opening")}</h3>
            <p>{t("deckGuide.start", { lands: guide.lands, early: guide.earlyCount })}</p>
            <p>{t(guide.earlyCard ? "deckGuide.mulligan" : "deckGuide.noEarly")}</p>
            {guide.earlyCard && <Example row={guide.earlyCard} slot="early" />}
          </section>
          <section className="min-w-0 space-y-2">
            <h3 className="font-semibold text-accent-trick">{t("deckGuide.pace")}</h3>
            <p>{t("deckGuide.summary", { spells: guide.spells, creatures: guide.creatures, late: guide.lateCount })}</p>
            <DeckCurve bins={guide.curve} />
            {guide.lateCard && <><p>{t("deckGuide.late")}</p><Example row={guide.lateCard} slot="late" /></>}
          </section>
          <section className="min-w-0 space-y-2">
            <h3 className="font-semibold text-accent-trick">{t("deckGuide.board")}</h3>
            {guide.faster && <><p>{t("deckGuide.fast")}</p><Example row={guide.faster} slot="fast" /></>}
            {guide.slower && <><p>{t("deckGuide.slow")}</p><Example row={guide.slower} slot="slow" /></>}
            <p>{t(guide.faster || guide.slower ? "deckGuide.check" : "deckGuide.skip")}</p>
          </section>
        </div>
      )}
    </details>
  );
}
