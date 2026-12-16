import { ModelReload } from "../ModelReload";
import { MatchHistory } from "./MatchHistory";
import { ArrowUpRight, Layers, Sparkles, Swords } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { draftScore, hasPackScores } from "@/lib/draftScore";
import { PreviewTarget } from "./DashboardPreview";
import { useDraftStore } from "@/stores/draftStore";

import { useEffect, useState } from "react";
import { useMatchStore } from "@/stores/matchStore";
import { getOverlayLimitedDeck } from "@/lib/tauri";
import type { BuiltLimitedDeck } from "@/types/tracker";
import { AssistantArt } from "./AssistantArt";
import { PoolBrowser } from "./PoolBrowser";
import type { HistorySession } from "@/lib/tauri";

export type LimitedView = "picks" | "build";
type Navigation = { onOpen: (target: LimitedView) => void };

function useLivePack(live: boolean) {
  const snapshot = useDraftStore((s) => s.liveSnapshot);
  const candidates = useDraftStore((s) => s.draftState.packCandidates);
  const mode = useDraftStore((s) => s.dataMode);
  const { t } = useTranslation();
  if (!live || mode !== "live" || !snapshot?.active) return null;
  const aiRecommended = hasPackScores(snapshot);
  return {
    progress: t("playerHub.progress", {
      set: snapshot.setCode, pack: snapshot.packNumber, pick: snapshot.pickNumber,
    }),
    source: snapshot.ratingsSource,
    aiRecommended,
    cards: aiRecommended
      ? [...candidates].sort((a, b) => a.rank - b.rank)
      : [...candidates],
  };
}

interface EntryProps extends Navigation {
  live: boolean;
  openMatch: (id:string) => void;
  choose: (row: HistorySession) => void;
  onTracker: () => void;
}

export function PlayerEntries({ live, onTracker, onOpen, choose, openMatch }: EntryProps) {
  const { t } = useTranslation();
  const pack = useLivePack(live);

  const match = useMatchStore((s) => s.dataMode === "live" ? s.matchState : null);
  const cache = useMatchStore((s) => s.cardCache);
  const [deck, setDeck] = useState<BuiltLimitedDeck | null>(null);
  useEffect(() => {
    let active = true;
    void getOverlayLimitedDeck().then((result) => {
      if (active && result) {
        setDeck(result);
        useMatchStore.getState().ensureCards(result.main.slice(0,3).map(e => e.arenaId));
      }
    }).catch(() => undefined);
    return () => { active = false; };
  }, []);
  const entries = [
    { title: t("playerHub.tracker"), Icon: Swords, action: onTracker,
      rows: match?.inMatch ? match.playerDeck.slice(0,3).map(e => ({card:e.card, value:"×"+e.remainingCount})) : [],
      detail: t("playerHub.trackerHint") },
    { title: t("playerHub.picks"), Icon: Sparkles, action: () => onOpen("picks"),
      rows: (pack?.aiRecommended ? pack.cards.slice(0,3) : []).map(e => ({
        card: e.card,
        value: "#"+e.rank,
      })),
      detail: pack?.progress ?? t("playerHub.waiting") },
    { title: t("playerHub.build"), Icon: Layers, action: () => onOpen("build"),
      rows: deck?.main.slice(0,3).flatMap(e => cache[e.arenaId] ? [{card:cache[e.arenaId],value:"×"+e.count}] : []) ?? [],
      detail: t("playerHub.import") },
  ];
  return <>
    <h2 className="text-xl font-semibold">{t("playerHub.assist")}</h2>
    <section className="grid gap-3 md:grid-cols-3">
      {entries.map(({ title, Icon, detail, action, rows }, i) => (
        <div key={title} className="group relative min-w-0 overflow-hidden rounded-xl border border-hairline bg-surface transition-colors hover:border-accent-trick focus-within:border-accent-trick">
          <AssistantArt kind={i} rows={rows} />
          <button type="button" onClick={action} className="w-full p-4 text-left after:absolute after:inset-0">
            <span className="flex items-center gap-2 font-semibold">
              <Icon size={18} className="text-accent-trick" />{title}
              <ArrowUpRight size={16} className="ml-auto text-text-secondary group-hover:text-accent-trick" />
            </span>
            <span className="mt-2 block text-xs text-text-secondary">{detail}</span>
          </button>
        </div>
      ))}
    </section>
    <section className="grid gap-4 text-sm md:grid-cols-2">
      <div className="rounded-xl border border-hairline bg-surface p-4">
        <h3 className="mb-4 font-semibold">{t("playerHub.recent")}</h3>
        <PoolBrowser recent choose={choose} />
      </div>
      <div className="rounded-xl border border-hairline bg-surface p-4">
        <h3 className="mb-4 font-semibold">{t("home.recentTitle")}</h3>
        <MatchHistory open={openMatch}/>
      </div>
    </section>
  </>;
}

export function LimitedSwitcher({ view, onOpen }: Navigation & { view: LimitedView }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center gap-2">
      {(["picks", "build"] as const).map((key) => (
        <button key={key} type="button" aria-pressed={view === key} onClick={() => onOpen(key)}
          className="rounded-lg border border-hairline px-3 py-2 text-sm hover:text-accent-trick aria-pressed:border-accent-trick aria-pressed:text-accent-trick">
          {t(`playerHub.${key}`)}
        </button>
      ))}
      {view === "build" && <p className="text-xs text-text-secondary">{t("playerHub.sessions")}</p>}
    </div>
  );
}

const sources: Record<string, string> = {
  ai_draftbot: "overlay.draftSourceAiDraftBot",
  ai_synergy: "overlay.draftSourceAiSynergy",
  "17lands": "overlay.draftSource17lands",
  mixed: "overlay.threatSection.mixed",
  local_heuristic: "overlay.draftSourceLocal",
};

export function DraftPicks({ live }: { live: boolean }) {
  const { t } = useTranslation();
  const pack = useLivePack(live);
  return (
    <section className="space-y-3 rounded-xl border border-hairline bg-surface/70 p-5">
      <h2 className="flex items-center gap-2 text-sm font-semibold" aria-live="polite">
        <Sparkles size={16} className="text-accent-trick" />
        {pack?.progress ?? t("playerHub.waiting")}
      </h2>
      <p className="text-xs text-text-secondary">
        {!pack ? t("playerHub.hint") : pack.aiRecommended
          ? t(sources[pack.source] ?? "playerHub.unknown") + " · " + t("overlay.draftScoreGuide")
          : t("overlay.draftGradeGuide")}
      </p>
      {pack && <ModelReload />}
      {pack?.cards.length === 0 && <p>{t("playerHub.next")}</p>}
      <div className="grid gap-1 lg:grid-cols-2">
        {pack?.cards.map((candidate) => (
          <PreviewTarget key={candidate.card.arenaId + "-" + candidate.gridIndex} card={candidate.card}>
            <CardBar hoverId={`dashboard-pick-${candidate.gridIndex}`}
              context="draft" card={candidate.card} draftCandidate={candidate}
              rightText={pack.aiRecommended ? `#${candidate.rank}` : draftScore(candidate, false)}
              rightSubtext={pack.aiRecommended ? draftScore(candidate, true) : undefined} />
          </PreviewTarget>
        ))}
      </div>
    </section>
  );
}
