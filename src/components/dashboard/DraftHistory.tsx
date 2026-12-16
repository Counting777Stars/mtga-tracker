import { useEffect, useMemo, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { ManaCost } from "@/components/card/ManaCost";
import {
  draftSourceLabelKey,
  isAiDraftSource,
  resolveCardStepMarks,
} from "@/lib/draftHistoryMarks";
import { draftGrade } from "@/lib/draftScore";
import { draftTypeToFormatKey } from "@/stores/draftStore";
import { useLocalCards } from "@/lib/useLocalCards";
import { sortEntriesWithCards } from "@/lib/deckSort";
import type { CardMeta } from "@/types/tracker";
import {
  draftHistoryPage,
  draftHistoryDetail,
  draftHistoryScoreStep,
  type HistorySession,
  type DraftHistoryDetail,
  type DraftHistoryStepScore,
} from "@/lib/tauri";
import { PreviewTarget } from "./DashboardPreview";
import { DraftPicks } from "./PlayerHub";

const btn = "rounded-lg border border-hairline px-3 py-2 text-xs hover:border-accent-trick disabled:opacity-40 aria-pressed:bg-accent-trick/15 aria-pressed:text-accent-trick";
type Page = Awaited<ReturnType<typeof draftHistoryPage>>;
type Cards = Record<number, CardMeta>;

function Rows({
  ids,
  cards,
  step,
  latestStep,
}: {
  ids: number[];
  cards: Cards;
  step?: DraftHistoryDetail["steps"][number];
  latestStep?: DraftHistoryStepScore | null;
}) {
  const { t } = useTranslation();
  const key = useId();
  const counts = new Map<number, number>();
  ids.forEach((id) => counts.set(id, (counts.get(id) ?? 0) + 1));
  const rawRows = [...counts].map(([arenaId, count]) => ({ arenaId, count }));
  const rows = step
    ? rawRows.map((entry) => ({ ...entry, card: cards[entry.arenaId] }))
    : sortEntriesWithCards(rawRows, cards);
  return <div className="space-y-1">{rows.map(({ arenaId: id, count, card }) => {
    const marks = step ? resolveCardStepMarks(id, step, latestStep) : null;
    const inlineBadges = marks?.badges.map((badge) => ({
      className: badge.className,
      label: badge.kind === "actual"
        ? t("trace.actualShort")
        : badge.kind === "latest"
          ? t("trace.latestRankShort", { rank: badge.rank })
          : t("trace.histTop1Short"),
    }));
    return <div className="min-w-0" key={id}>
      {card ? <PreviewTarget card={card}><CardBar card={card} context="draft"
        hoverId={`trace-${key}-${id}`}
        rightText={`×${count}`}
        rightSubtext={step ? draftGrade(card) : undefined}
        frameClassName={marks?.frameClass || undefined}
        inlineBadges={inlineBadges} /></PreviewTarget> :
        <p className={`rounded border bg-white/5 px-2 py-1.5 ${marks?.frameClass || "border-hairline"}`}>{t("trace.missing")} ×{count}</p>}
    </div>;
  })}</div>;
}

function SessionList({ page, select }: {page:Page; select:(id:string)=>void}) {
  const { t }=useTranslation();
  const cards=useLocalCards(useMemo(()=>page.rows.flatMap(s=>s.pool),[page]));
  return <div className="grid gap-3 lg:grid-cols-2">{page.rows.map((s,n)=>{
    const sample=[...new Set(s.pool)].filter(id=>cards[id]).slice(0,2);
    const mana=["W","U","B","R","G"].filter(c=>s.pool.some(id=>cards[id]?.colors.some(color=>color===c)));
    return <div key={s.draftId} className="min-w-0 space-y-2 rounded-lg border border-hairline bg-card-bar/40 p-3">
      <button className={btn+" w-full text-left"} onClick={()=>select(s.draftId)}>
        <span className="flex flex-wrap items-center justify-between gap-2">
          <span className="flex flex-wrap items-center gap-2">
            <b className="text-accent-trick">#{page.index*6+n+1} · {s.setCode} · {s.draftType}</b>
            {s.matchCount > 0 && (
              <span className={`rounded border px-1.5 py-0.5 text-[10px] font-semibold tabular-nums ${
                s.wins >= s.losses
                  ? "border-emerald-400/50 bg-emerald-500/15 text-emerald-300"
                  : "border-rose-400/50 bg-rose-500/15 text-rose-300"
              }`}>
                {t("trace.roundRecord", { wins: s.wins, losses: s.losses })}
              </span>
            )}
          </span>
          <ManaCost manaCost={mana.map(c=>`{${c}}`).join("")} />
        </span>
        <span className="mt-2 block">{new Date(s.startedAt*1000).toLocaleString()} · {s.pool.length} · {t(s.hasFinalPool?"trace.final":"trace.partial")} ›</span>
      </button>
      <Rows ids={sample} cards={cards} />
    </div>;
  })}</div>;
}

function Review({ detail, start, initialTab = "picks", remember, back, build, openMatch }: {
  detail:DraftHistoryDetail;start:number;initialTab?:"picks"|"matches";remember:(n:number)=>void;back:()=>void;build:(s:HistorySession)=>void;openMatch?:(id:string)=>void;
}) {
  const {t, i18n}=useTranslation();
  const {session,steps,matches}=detail;
  const [tab, setTab] = useState<"picks" | "matches">(initialTab);
  const [index,setIndex]=useState(Math.max(0,Math.min(start,steps.length-1)));
  const [latestMap, setLatestMap] = useState<Record<string, DraftHistoryStepScore>>({});
  const scoreSeq = useRef(0);
  const step=steps[index];
  const stepKey = step ? `${session.draftId}:${step.packNumber}:${step.pickNumber}` : "";
  const latestStep = stepKey ? latestMap[stepKey] : undefined;

  useEffect(() => {
    if (!step || !stepKey || latestMap[stepKey] || step.gap || !step.pack.length) {
      return;
    }
    const seq = ++scoreSeq.current;
    let stale = false;
    void draftHistoryScoreStep(session.draftId, step.packNumber, step.pickNumber)
      .then((res) => {
        if (!stale && seq === scoreSeq.current) {
          setLatestMap((prev) => ({ ...prev, [stepKey]: res }));
        }
      })
      .catch(() => {
        if (!stale && seq === scoreSeq.current) {
          setLatestMap((prev) => ({
            ...prev,
            [stepKey]: { available: false, engineSource: null, modelId: null, candidates: [] },
          }));
        }
      });
    return () => {
      stale = true;
    };
  }, [session.draftId, step, stepKey, latestMap]);

  const go=(n:number)=>{setIndex(n);remember(n);};
  const through=steps.slice(0,index+1);
  const ids=useMemo(()=>[...session.pool,...steps.flatMap(s=>[...s.pack,...s.picked])],[detail]);
  const cards=useLocalCards(ids, true, draftTypeToFormatKey(session.draftType));
  const hasAiLatest = Boolean(latestStep?.available && isAiDraftSource(latestStep.engineSource));
  const currentEngineText = hasAiLatest && latestStep?.engineSource
    ? t(draftSourceLabelKey(latestStep.engineSource))
    : latestStep
      ? t("trace.aiUnavailableShort")
      : "-";
  const currentModelId = hasAiLatest ? latestStep?.modelId ?? null : null;
  const histSource =
    step?.historicalTop3 && isAiDraftSource(step.historicalTop3.engineSource)
      ? step.historicalTop3
      : null;

  return <>
    <div className="flex flex-wrap items-center gap-2">
      <button className={btn} onClick={back}>‹ {t("trace.history")}</button>
      <b>{session.setCode} · {new Date(session.startedAt*1000).toLocaleString()}</b>
      {session.matchCount > 0 && (
        <span className={`rounded border px-2 py-0.5 text-[11px] font-semibold tabular-nums ${
          session.wins >= session.losses
            ? "border-emerald-400/50 bg-emerald-500/15 text-emerald-300"
            : "border-rose-400/50 bg-rose-500/15 text-rose-300"
        }`}>
          {t("trace.roundRecord", { wins: session.wins, losses: session.losses })}
        </span>
      )}
      <button className={btn} aria-pressed={tab === "picks"} onClick={() => setTab("picks")}>
        {t("trace.pickReplay")}
      </button>
      <button className={btn} aria-pressed={tab === "matches"} onClick={() => setTab("matches")}>
        {t("trace.roundMatches")} ({matches.length})
      </button>
      {session.hasFinalPool && <button className={btn+" ml-auto text-accent-trick"} onClick={()=>build(session)}>{t("trace.build")}</button>}
    </div>
    {tab === "matches" ? (
      matches.length === 0 ? (
        <p className="rounded-lg border border-dashed border-hairline p-4 text-text-secondary">{t("trace.noRoundMatches")}</p>
      ) : (
        <div className="space-y-2">
          {matches.map((m) => (
            <div key={m.id} className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-hairline bg-card-bar/40 px-3 py-2">
              <div className="flex flex-wrap items-center gap-3">
                <b className={m.result === "win" ? "text-emerald-300" : m.result === "loss" ? "text-rose-300" : "text-text-secondary"}>
                  {t(`records.${m.result}`)}
                </b>
                <span className="text-text-secondary">{new Date(m.playedAt * 1000).toLocaleString(i18n.language)}</span>
                <span className="inline-flex items-center gap-1.5">
                  {m.colors ? <ManaCost manaCost={Array.from(m.colors, (c) => `{${c}}`).join("")} /> : "—"}
                  <span className="text-text-secondary">vs</span>
                  {m.opponentColors ? <ManaCost manaCost={Array.from(m.opponentColors, (c) => `{${c}}`).join("")} /> : "—"}
                </span>
                <span className="text-text-secondary">
                  {t(m.onPlay === null ? "records.noStart" : m.onPlay ? "records.play" : "records.draw")}
                  {!!m.turns && ` · ${t("records.turns", { n: m.turns })}`}
                  {!!m.duration && ` · ${Math.floor(m.duration / 60)}:${String(m.duration % 60).padStart(2, "0")}`}
                </span>
              </div>
              {openMatch && (
                <button className={btn + " text-accent-trick"} onClick={() => openMatch(m.id)}>
                  {t("trace.openMatch")} ›
                </button>
              )}
            </div>
          ))}
        </div>
      )
    ) : !step ? <><p>{t(session.hasFinalPool?"trace.poolOnly":"trace.empty")}</p><Rows ids={session.pool} cards={cards}/></> : <>
      <div className="flex flex-wrap items-center gap-2">
        <button className={btn} disabled={!index} onClick={()=>go(index-1)}>← {t("trace.prev")}</button>
        <select className="rounded bg-card-bar p-2" value={index} aria-label={t("trace.history")} onChange={e=>go(Number(e.target.value))}>
          {steps.map((s,i)=><option key={i} value={i}>{t("trace.position",{pack:s.packNumber,pick:s.pickNumber})}</option>)}
        </select>
        <button className={btn} disabled={index+1===steps.length} onClick={()=>go(index+1)}>{t("trace.next")} →</button>
        <span>{index+1} / {steps.length}</span>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 rounded-lg border border-hairline bg-card-bar/30 px-3 py-1.5 text-xs">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <span className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-4 rounded border-2 border-emerald-400" />{t("trace.actualShort")}</span>
          <span className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-4 rounded border-2 border-sky-400" />{t("trace.latestTop1Legend")}</span>
          <span className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-4 rounded border-2 border-dashed border-sky-400/75" />{t("trace.latestTop23Legend")}</span>
          <span className="inline-flex items-center gap-1.5"><span className="inline-block h-2.5 w-4 rounded border-2 border-amber-400" />{t("trace.histTop1Legend")}</span>
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-text-secondary">
          <span>
            {t("trace.currentModelLabel")}: <b className={hasAiLatest ? "text-sky-300" : "text-text-secondary"}>{currentEngineText}</b>
            {currentModelId && <code className="ml-1 rounded bg-white/5 px-1 py-0.5 font-mono text-[10px] text-text-primary">{currentModelId}</code>}
          </span>
          <span>
            {t("trace.playtimeModelLabel")}:{" "}
            {histSource ? (
              <>
                <b className="text-amber-300">{t(draftSourceLabelKey(histSource.engineSource))}</b>
                {histSource.modelId && <code className="ml-1 rounded bg-white/5 px-1 py-0.5 font-mono text-[10px] text-text-primary">{histSource.modelId}</code>}
              </>
            ) : (
              <span>{t("trace.playtimeUnavailable")}</span>
            )}
          </span>
        </div>
      </div>
      {latestStep && !hasAiLatest && <p className="text-text-secondary">{t("trace.aiRequiredForRec")}</p>}
      {!histSource && <p className="text-text-secondary">{t("trace.historicalMissing")}</p>}
      {through.some(s=>s.gap) && <p className="text-amber-300">{t("trace.gap")}</p>}
      <div className="grid gap-4 md:grid-cols-2">
        <div className="min-w-0 space-y-2"><h3>{t("trace.pack")} · {t("overlay.draftHistoryGrade")}</h3>
          {!step.pack.length && <p>{t("trace.packMissing")}</p>}
          <Rows ids={step.pack.length?step.pack:step.picked} cards={cards} step={step} latestStep={latestStep}/>
        </div>
        <div className="min-w-0 space-y-2"><h3>{t("trace.pool")}</h3>
          <Rows ids={through.flatMap(s=>s.picked)} cards={cards}/>
        </div>
      </div>
    </>}
  </>;
}

export function DraftHistory({live,build,positions,openMatch,initialDraft,consumeInitialDraft,historyMode,onHistoryModeChange}:{
  live:boolean;
  build:(s:HistorySession)=>void;
  positions:Map<string,number>;
  openMatch?:(matchId:string,draftId:string)=>void;
  initialDraft?:{id:string;tab:"picks"|"matches"}|null;
  consumeInitialDraft?:()=>void;
  historyMode?:boolean;
  onHistoryModeChange?:(history:boolean)=>void;
}) {
  const {t}=useTranslation();
  const [localHistory,setLocalHistory]=useState(Boolean(initialDraft));
  const history=initialDraft?true:(historyMode??localHistory);
  const setHistory=(next:boolean)=>{
    setLocalHistory(next);
    onHistoryModeChange?.(next);
  };
  const [filter,setFilter]=useState<boolean|null>(null);
  const [index,setIndex]=useState(0);
  const [id,select]=useState<string|null>(initialDraft?.id??null);
  const [reviewTab,setReviewTab]=useState<"picks"|"matches">(initialDraft?.tab??"picks");
  const [page,setPage]=useState<Page|null>(null);
  const [detail,setDetail]=useState<DraftHistoryDetail|null>(null);
  const [failed,setFailed]=useState(false);
  useEffect(()=>{
    if(!initialDraft)return;
    setLocalHistory(true);
    onHistoryModeChange?.(true);
    select(initialDraft.id);
    setReviewTab(initialDraft.tab);
    consumeInitialDraft?.();
  },[initialDraft,consumeInitialDraft,onHistoryModeChange]);
  useEffect(()=>{
    if (!history) return;
    let stale=false;
    setFailed(false);
    setPage(null);
    setDetail(null);
    const request=id ? draftHistoryDetail(id).then(row=>{if(!stale)setDetail(row);}) :
      draftHistoryPage(index,filter).then(rows=>{if(!stale)setPage(rows);});
    void request.catch(()=>{if(!stale)setFailed(true);});
    return ()=>{stale=true};
  },[history,filter,id,index]);
  return <section className="space-y-3 text-xs">
    <div className="flex flex-wrap gap-2">
      <button className={btn} aria-pressed={!history} onClick={()=>setHistory(false)}>{t("trace.live")}</button>
      <button className={btn} aria-pressed={history} onClick={()=>{select(null);setReviewTab("picks");setHistory(true);}}>{t("trace.history")}</button>
    </div>
    {!history?<DraftPicks live={live}/> : failed?<p role="alert">{t("trace.failed")}</p> :
      id ? (detail?.session.draftId===id && <Review key={`${id}:${reviewTab}`} detail={detail} start={positions.get(id)??0} initialTab={reviewTab}
        remember={n=>positions.set(id,n)} back={()=>{select(null);setReviewTab("picks");}} build={build} openMatch={openMatch ? (mId)=>openMatch(mId, detail.session.draftId) : undefined}/>) :
      <><div className="flex flex-wrap items-center gap-2">
        {([null,true,false] as const).map((f,i)=><button className={btn} key={i} aria-pressed={filter===f}
          onClick={()=>{setFilter(f);setIndex(0);}}>{t(["trace.all","trace.final","trace.partial"][i])}</button>)}
        {page && <><button className={btn+" ml-auto"} disabled={!page.index} onClick={()=>setIndex(page.index-1)}>←</button>
          {page.index+1} / {Math.max(1,Math.ceil(page.total/6))}
          <button className={btn} disabled={(page.index+1)*6>=page.total} onClick={()=>setIndex(page.index+1)}>→</button></>}
      </div>
      {page && (page.total?<SessionList page={page} select={draftId=>{setReviewTab("picks");select(draftId);}}/>:<p>{t("trace.empty")}</p>)}</>}
  </section>;
}
