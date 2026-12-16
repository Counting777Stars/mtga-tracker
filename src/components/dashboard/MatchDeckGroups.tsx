import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ManaCost } from "@/components/card/ManaCost";
import {
  playerMatchDeckGroups,
  type DeckGroupSummary,
  type MatchSummary,
} from "@/lib/tauri";
import { useLocalCards } from "@/lib/useLocalCards";
import {
  DeckBannerShell,
  resolveDeckDisplayTitle,
  usePreferredArtLang,
} from "./MatchDeckBanner";

function pct(wins: number, total: number): number {
  return total > 0 ? Math.round((wins / total) * 100) : 0;
}

function Colors({ value }: { value: string | null }) {
  return value ? <ManaCost manaCost={Array.from(value, (c) => `{${c}}`).join("")} /> : <>—</>;
}

export function MatchDeckGroups({
  category,
  revision,
  renderMatchDetail,
}: {
  category: string;
  revision: number;
  renderMatchDetail: (row: MatchSummary) => JSX.Element;
}) {
  const { t, i18n } = useTranslation();
  const preferredArtLang = usePreferredArtLang();
  const [groups, setGroups] = useState<DeckGroupSummary[]>();
  const [failed, setFailed] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string>();
  const [selectedMatchId, setSelectedMatchId] = useState<string>();

  useEffect(() => {
    let stale = false;
    setFailed(false);
    setGroups(undefined);
    void playerMatchDeckGroups(category || null, null)
      .then((rows) => {
        if (stale) return;
        setGroups(rows);
        setSelectedKey((prev) => rows.find((g) => g.key === prev)?.key ?? rows[0]?.key);
      })
      .catch(() => {
        if (!stale) setFailed(true);
      });
    return () => {
      stale = true;
    };
  }, [category, revision]);

  const coverIds = useMemo(
    () => (groups ?? []).map((g) => g.coverArenaId).filter((id): id is number => Boolean(id)),
    [groups],
  );
  const cards = useLocalCards(coverIds, true);
  const activeGroup = groups?.find((g) => g.key === selectedKey) ?? groups?.[0];

  useEffect(() => {
    if (!activeGroup) return;
    setSelectedMatchId((prev) =>
      activeGroup.matches.find((m) => m.id === prev)?.id ?? activeGroup.matches[0]?.id,
    );
  }, [activeGroup]);

  if (failed) return <p role="alert">{t("records.failed")}</p>;
  if (!groups) return <p aria-busy>…</p>;
  if (!groups.length) {
    return (
      <p className="rounded-lg border border-dashed border-hairline p-4 leading-6 text-text-secondary">
        {t("records.emptyDecks")}
      </p>
    );
  }

  const activeMatch =
    activeGroup?.matches.find((m) => m.id === selectedMatchId) ?? activeGroup?.matches[0];
  const activeCover = activeGroup?.coverArenaId ? cards[activeGroup.coverArenaId] : undefined;
  const activeFormatText = activeGroup
    ? t(`format.${activeGroup.format.replace(/^format\./, "")}`, {
        defaultValue: t("records.unknown"),
      })
    : "";
  const activeTitle = activeGroup
    ? resolveDeckDisplayTitle(activeGroup.deckName, activeCover, preferredArtLang, activeFormatText)
    : "";

  return (
    <div className="grid items-start gap-3 md:grid-cols-[minmax(15.5rem,32%)_minmax(0,1fr)]">
      <div className="max-h-[65vh] min-w-0 space-y-2 overflow-y-auto pr-0.5">
        {groups.map((g) => {
          const cover = g.coverArenaId ? cards[g.coverArenaId] : undefined;
          const formatText = t(`format.${g.format.replace(/^format\./, "")}`, {
            defaultValue: t("records.unknown"),
          });
          const title = resolveDeckDisplayTitle(g.deckName, cover, preferredArtLang, formatText);
          const decided = g.wins + g.losses;
          const wr = pct(g.wins, decided > 0 ? decided : g.matchCount);
          const selected = g.key === activeGroup?.key;

          return (
            <DeckBannerShell
              key={g.key}
              coverCard={cover}
              colors={g.colors}
              selected={selected}
            >
              <button
                type="button"
                aria-pressed={selected}
                onClick={() => {
                  setSelectedKey(g.key);
                  setSelectedMatchId(g.matches[0]?.id);
                }}
                className="block w-full space-y-1.5 p-2.5 text-left"
              >
                <div className="flex items-start justify-between gap-2">
                  <span className="truncate font-semibold text-text-primary">{title}</span>
                  <span
                    className={`shrink-0 rounded border px-1.5 py-0.5 text-[10px] font-semibold tabular-nums ${
                      g.wins >= g.losses
                        ? "border-emerald-400/50 bg-emerald-500/15 text-emerald-300"
                        : "border-rose-400/50 bg-rose-500/15 text-rose-300"
                    }`}
                  >
                    {g.wins}-{g.losses} · {wr}%
                  </span>
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-text-secondary">
                  <span className="inline-flex flex-wrap items-center gap-1.5">
                    <Colors value={g.colors} />
                    <span>{formatText}</span>
                    {g.kind === "draft" && g.setCode && (
                      <span className="rounded bg-white/10 px-1 py-0.5 text-[10px] text-accent-trick">
                        {t("records.draftBadge", { set: g.setCode })}
                      </span>
                    )}
                  </span>
                  <span className="tabular-nums">{t("records.matchesCount", { count: g.matchCount })}</span>
                </div>
              </button>
            </DeckBannerShell>
          );
        })}
      </div>

      {activeGroup && (
        <div className="min-w-0 space-y-3">
          <DeckBannerShell coverCard={activeCover} colors={activeGroup.colors}>
            <div className="space-y-2 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <h4 className="text-sm font-semibold text-text-primary">{activeTitle}</h4>
                  <Colors value={activeGroup.colors} />
                  <span className="rounded border border-hairline bg-black/30 px-1.5 py-0.5 text-[11px] text-text-secondary">
                    {activeFormatText}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <b className={activeGroup.wins >= activeGroup.losses ? "text-emerald-300" : "text-rose-300"}>
                    {activeGroup.wins}-{activeGroup.losses}
                  </b>
                  <span className="text-text-secondary">
                    {t("records.winrate", {
                      rate: pct(
                        activeGroup.wins,
                        activeGroup.wins + activeGroup.losses || activeGroup.matchCount,
                      ),
                    })}
                  </span>
                </div>
              </div>
              <div className="flex flex-wrap gap-3 text-[11px] text-text-secondary">
                <span>{t("records.matchesCount", { count: activeGroup.matchCount })}</span>
                {activeGroup.onPlayTotal > 0 && (
                  <span>
                    {t("records.onPlayRecord", {
                      wins: activeGroup.onPlayWins,
                      losses: activeGroup.onPlayTotal - activeGroup.onPlayWins,
                      rate: pct(activeGroup.onPlayWins, activeGroup.onPlayTotal),
                    })}
                  </span>
                )}
                {activeGroup.onDrawTotal > 0 && (
                  <span>
                    {t("records.onDrawRecord", {
                      wins: activeGroup.onDrawWins,
                      losses: activeGroup.onDrawTotal - activeGroup.onDrawWins,
                      rate: pct(activeGroup.onDrawWins, activeGroup.onDrawTotal),
                    })}
                  </span>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5 pt-1">
                {activeGroup.matches.map((m) => {
                  const active = m.id === activeMatch?.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setSelectedMatchId(m.id)}
                      className={`inline-flex items-center gap-1.5 rounded border px-2 py-1 text-[11px] transition-colors ${
                        active
                          ? "border-accent-trick bg-accent-trick/15 text-text-primary"
                          : "border-hairline bg-black/30 text-text-secondary hover:border-white/30"
                      }`}
                    >
                      <b
                        className={
                          m.result === "win"
                            ? "text-emerald-300"
                            : m.result === "loss"
                              ? "text-rose-300"
                              : "text-text-secondary"
                        }
                      >
                        {t(`records.${m.result}`)}
                      </b>
                      <span>vs</span>
                      <Colors value={m.opponentColors} />
                      <span>{new Date(m.playedAt * 1000).toLocaleDateString(i18n.language)}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          </DeckBannerShell>

          {activeMatch && renderMatchDetail(activeMatch)}
        </div>
      )}
    </div>
  );
}
