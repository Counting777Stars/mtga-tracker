import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import {
  formatLifeDelta,
  formatTurnLifeRange,
  summarizeTurnLife,
  type Play,
} from "@/lib/matchTimeline";
import { useLocalCards } from "@/lib/useLocalCards";
import { PreviewTarget } from "./DashboardPreview";

const filters = {
  all: () => true,
  played: (p: Play) => p.kind === "cast" || p.kind === "land",
  entered: (p: Play) => p.kind === "enter" || p.kind === "token",
  left: (p: Play) => p.kind === "leave",
  life: (p: Play) => p.kind === "life",
  other: (p: Play) => ["transform", "move", "countered"].includes(p.kind),
};
type Category = keyof typeof filters;
const button =
  "rounded-md border border-hairline px-2 py-1.5 hover:border-accent-trick aria-pressed:border-accent-trick aria-pressed:text-accent-trick disabled:opacity-40";

function Turns({ events }: { events: Play[] }) {
  const { t } = useTranslation();
  const [index, setIndex] = useState(0);
  const [category, filter] = useState<Category>("all");
  const turns = useMemo(() => [...new Set(events.map((e) => e.turn))], [events]);
  const plays = useMemo(
    () => events.filter((e) => e.turn === turns[index]),
    [events, index, turns]
  );
  const cards = useLocalCards(
    useMemo(
      () => plays.filter((e) => e.arenaId > 0).map((e) => e.arenaId),
      [plays]
    ),
    true
  );
  const life = useMemo(() => summarizeTurnLife(plays), [plays]);
  const myLifeText = formatTurnLifeRange(life.myStart, life.myEnd);
  const oppLifeText = formatTurnLifeRange(life.oppStart, life.oppEnd);

  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <button
          className={button}
          disabled={!index}
          onClick={() => setIndex(index - 1)}
        >
          ← {t("turns.prev")}
        </button>
        <select
          aria-label={t("turns.title")}
          className="rounded bg-card-bar p-2"
          value={index}
          onChange={(e) => setIndex(Number(e.target.value))}
        >
          {turns.map((turn, i) => (
            <option key={turn} value={i}>
              {t("turns.turn", { n: turn })}
            </option>
          ))}
        </select>
        <button
          className={button}
          disabled={index + 1 === turns.length}
          onClick={() => setIndex(index + 1)}
        >
          {t("turns.next")} →
        </button>
        <b className="text-accent-trick">
          {t(plays[0].activeMine ? "turns.mine" : "turns.theirs")}
        </b>
        {(myLifeText || oppLifeText) && (
          <span className="ml-auto rounded-full border border-hairline bg-card-bar/70 px-2.5 py-0.5 text-xs tabular-nums text-text-secondary">
            {t("turns.lifeSummary", {
              mine: myLifeText ?? "—",
              opp: oppLifeText ?? "—",
            })}
          </span>
        )}
      </div>
      <div className="flex flex-wrap gap-1">
        {(Object.keys(filters) as Category[]).map((key) => (
          <button
            className={button}
            key={key}
            aria-pressed={key === category}
            onClick={() => filter(key)}
          >
            {t("turns." + key)}
          </button>
        ))}
      </div>
      <div className="grid items-start gap-3 xl:grid-cols-2">
        {[true, false].map((mine) => {
          const rows = plays
            .map((p, i) => ({ p, i }))
            .filter(({ p }) => p.mine === mine && filters[category](p));
          const colLife = mine ? myLifeText : oppLifeText;
          const colDelta = mine
            ? life.myStart != null && life.myEnd != null
              ? life.myEnd - life.myStart
              : 0
            : life.oppStart != null && life.oppEnd != null
              ? life.oppEnd - life.oppStart
              : 0;
          const colLifeTone =
            colDelta < 0
              ? "text-rose-300"
              : colDelta > 0
                ? "text-emerald-300"
                : "text-text-secondary";

          return (
            <section key={String(mine)} className="min-w-0 space-y-2">
              <h4 className="flex items-center justify-between gap-2 border-b border-hairline pb-1 font-semibold">
                <span>{t(mine ? "turns.us" : "turns.them")}</span>
                {colLife && (
                  <span className={`text-xs font-medium tabular-nums ${colLifeTone}`}>
                    {t("turns.lifeBadge", { value: colLife })}
                  </span>
                )}
              </h4>
              {!rows.length && (
                <p className="text-text-secondary">{t("turns.none")}</p>
              )}
              {rows.map(({ p, i }) => {
                if (p.kind === "life") {
                  const delta = p.lifeDelta ?? 0;
                  const deltaTone =
                    delta < 0 ? "text-rose-300" : "text-emerald-300";
                  return (
                    <div key={p.turn + "-" + i} className="space-y-1">
                      <p className="flex flex-wrap items-center gap-1 text-text-secondary">
                        <span className="tabular-nums text-accent-trick">
                          #{i + 1}
                        </span>
                        {t("turns.lifeChange")}
                      </p>
                      <div className="flex items-center justify-between rounded-md border border-hairline/80 bg-card-bar/70 px-3 py-1.5 text-xs tabular-nums">
                        <span className={`font-semibold ${deltaTone}`}>
                          {formatLifeDelta(delta)}
                        </span>
                        <span className="text-text-primary">
                          → {p.lifeTotal ?? "—"}
                        </span>
                      </div>
                    </div>
                  );
                }

                const card = cards[p.arenaId];
                return (
                  <div key={p.turn + "-" + i} className="space-y-1">
                    <p className="flex flex-wrap items-center gap-1 text-text-secondary">
                      <span className="tabular-nums text-accent-trick">
                        #{i + 1}
                      </span>
                      {t("turns." + p.kind)}
                      {p.destination && (
                        <span>→ {t("turns." + p.destination)}</span>
                      )}
                      {p.token && p.kind !== "token" && (
                        <span>· {t("turns.tokenLabel")}</span>
                      )}
                      {p.mine !== p.activeMine &&
                        (p.kind === "cast" || p.kind === "land") && (
                          <span className="text-amber-300">
                            {t("turns.response")}
                          </span>
                        )}
                    </p>
                    {card ? (
                      <PreviewTarget card={card}>
                        <CardBar
                          context="match"
                          card={card}
                          hoverId={"timeline-" + p.turn + "-" + i}
                          rightText=""
                        />
                      </PreviewTarget>
                    ) : (
                      <p className="rounded bg-white/5 p-2">
                        {t("trace.missing")}
                      </p>
                    )}
                  </div>
                );
              })}
            </section>
          );
        })}
      </div>
      <p className="leading-5 text-text-secondary">{t("turns.note")}</p>
    </section>
  );
}

export function MatchTimeline({ id }: { id: string }) {
  const { t } = useTranslation();
  const [events, load] = useState<Play[] | null>();
  useEffect(() => {
    let stale = false;
    void invoke<Play[] | null>("player_match_timeline", { id })
      .then((rows) => {
        if (!stale) load(rows);
      })
      .catch(() => {
        if (!stale) load(null);
      });
    return () => {
      stale = true;
    };
  }, [id]);
  if (events === undefined) return <p aria-busy>{t("turns.loading")}</p>;
  return events?.length ? (
    <Turns events={events} />
  ) : (
    <p className="rounded-lg border border-dashed border-hairline p-4 leading-6 text-text-secondary">
      {t("turns.missing")}
    </p>
  );
}
