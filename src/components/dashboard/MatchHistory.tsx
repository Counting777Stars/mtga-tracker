import { MatchTimeline } from "./MatchTimeline";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ManaCost } from "@/components/card/ManaCost";
import { CardBar } from "@/components/card/CardBar";
import { sortEntriesWithCards } from "@/lib/deckSort";
import { playerMatchesPage, type MatchSummary } from "@/lib/tauri";
import { useLocalCards } from "@/lib/useLocalCards";
import { PreviewTarget } from "./DashboardPreview";
import {
  DeckBannerShell,
  resolveDeckDisplayTitle,
  usePreferredArtLang,
} from "./MatchDeckBanner";
import { MatchDeckGroups } from "./MatchDeckGroups";

type Page = { index: number; total: number; rows: MatchSummary[] };
type Counts = Record<number, number> | null;
type Details = { main: Counts; sideboard: Counts; commander: number[]; opponent: Counts };
const control = "rounded-lg border border-hairline bg-card-bar px-2 py-2 text-xs disabled:opacity-40 aria-pressed:border-accent-trick aria-pressed:text-accent-trick";
function Colors({ value }: { value: string | null }) {
  return value ? <ManaCost manaCost={Array.from(value, (c) => `{${c}}`).join("")} /> : <>—</>;
}
function SummaryLine({ row, title }: { row: MatchSummary; title?: string }) {
  const { t, i18n } = useTranslation();
  const formatText = t(`format.${row.format.replace(/^format\./, "")}`, {
    defaultValue: t("records.unknown"),
  });
  return (
    <span className="block space-y-1">
      <span className="flex flex-wrap items-center justify-between gap-1">
        <span className="flex min-w-0 items-center gap-1.5">
          <b className={row.result === "win" ? "text-emerald-300" : row.result === "loss" ? "text-rose-300" : "text-text-secondary"}>
            {t("records." + row.result)}
          </b>
          {title && <span className="truncate font-medium text-text-primary">· {title}</span>}
        </span>
        <span className="shrink-0 text-[11px] text-text-secondary">{formatText}</span>
      </span>
      <span className="flex flex-wrap items-center gap-2">
        <Colors value={row.colors} /> vs <Colors value={row.opponentColors} />
      </span>
      <span className="block text-text-secondary">
        {new Date(row.playedAt * 1000).toLocaleString(i18n.language)}
      </span>
    </span>
  );
}
function CardLists({data}:{data:Details}){
  const {t}=useTranslation();
  const lists=useMemo(()=>({
    main:data.main,sideboard:data.sideboard,
    commander:Object.fromEntries(data.commander.map(id=>[id,1])),opponent:data.opponent,
  }),[data]);
  const ids=useMemo(()=>Object.values(lists).flatMap(list=>Object.keys(list??{}).map(Number)),[lists]);
  const cards=useLocalCards(ids,true);
  function section(key:keyof typeof lists){
    const list=lists[key];
    const rawEntries=Object.entries(list??{}).map(([id,count])=>({arenaId:Number(id),count}));
    if(list&&!rawEntries.length&&(key==="sideboard"||key==="commander"))return null;
    const entries=sortEntriesWithCards(rawEntries,cards);
    return <section className="min-w-0 space-y-1">
      <h4 className="mb-2 font-semibold">{t("records."+key)}</h4>
      {!entries.length && <p className="text-text-secondary">{t("records.absent")}</p>}
      {entries.map(({arenaId,count,card})=>{
        return card?<PreviewTarget key={arenaId} card={card}>
          <CardBar card={card} hoverId={"record-"+key+arenaId} context="match" rightText={"×"+count}/>
        </PreviewTarget>:<p className="rounded bg-white/5 p-2" key={arenaId}>{t("trace.missing")} ×{count}</p>
      })}
    </section>;
  }
  return <div className="grid items-start gap-4 xl:grid-cols-2">
    <div className="min-w-0 space-y-4">{section("commander")}{section("main")}{section("sideboard")}</div>
    <div className="min-w-0 space-y-3">{section("opponent")}<p className="text-text-secondary">{t("records.known")}</p></div>
  </div>;
}
function Detail({ row }: { row: MatchSummary }) {
  const {t}=useTranslation();
  const [timeline,show]=useState(false);
  const [data,setData]=useState<Details>();
  const [failed,fail]=useState(false);
  useEffect(()=>{
    let stale=false;
    void invoke<Details>("player_match_cards",{id:row.id}).then(d=>{if(!stale)setData(d)})
      .catch(()=>{if(!stale)fail(true)});
    return ()=>{stale=true};
  },[row.id]);
  return <div className="min-w-0 space-y-4 rounded-xl border border-hairline bg-black/15 p-3">
    <SummaryLine row={row}/>
    <p className="flex flex-wrap gap-3">
      {t(row.onPlay===null?"records.noStart":row.onPlay?"records.play":"records.draw")}
      {!!row.turns && <span>{t("records.turns",{n:row.turns})}</span>}
      {!!row.duration && <span>{Math.floor(row.duration/60)}:{String(row.duration%60).padStart(2,"0")}</span>}
    </p>
    <div className="flex flex-wrap gap-2 border-t border-hairline pt-2">
      {[false,true].map(value=><button className={control+" aria-pressed:border-accent-trick aria-pressed:text-accent-trick"}
        aria-pressed={value===timeline} key={String(value)} onClick={()=>show(value)}>
        {t(value?"turns.title":"turns.cards")}
      </button>)}
    </div>
    {timeline?<MatchTimeline id={row.id}/>:<>
    {failed?<p role="alert">{t("records.failed")}</p>:data?<CardLists data={data}/>:<p aria-busy>…</p>}</>}
  </div>;
}

export function MatchHistory({open,initial,onBackToDraft}:{open?:(id:string)=>void;initial?:string;onBackToDraft?:()=>void}){
  const {t}=useTranslation();
  const preferredArtLang=usePreferredArtLang();
  const recent=!!open;
  const [view,setView]=useState<"decks"|"timeline">(recent||initial?"timeline":"decks");
  const [category,filter]=useState("");
  const [outcome,result]=useState("");
  const [index,jump]=useState(0);
  const [revision,refresh]=useState(0);
  const [selected,select]=useState(initial);
  const focusRef=useRef<string|undefined>(initial);
  const [failed,fail]=useState(false);
  const [page,setPage]=useState<Page>();
  const size=recent?3:8;
  useEffect(()=>{
    focusRef.current=initial;
    if(initial&&!recent)setView("timeline");
  },[initial,recent]);
  useEffect(()=>{
    if(!recent&&view!=="timeline")return;
    let stale=false;
    const target=focusRef.current;
    focusRef.current=undefined;
    setPage(undefined);
    fail(false);
    void playerMatchesPage({
      index,size,category:category||null,outcome:outcome||null,focusId:target||null,
    })
      .then(p=>{if(!stale){setPage(p);select(id=>p.rows.find(r=>r.id===(target||id))?.id??p.rows[0]?.id)}})
      .catch(()=>{if(!stale)fail(true)});
    return ()=>{stale=true};
  },[recent,view,index,size,category,outcome,revision,initial]);
  const coverIds=useMemo(
    ()=>(page?.rows??[]).map(r=>r.coverArenaId).filter((id):id is number=>Boolean(id)),
    [page],
  );
  const coverCards=useLocalCards(coverIds,true);
  const current=page?.rows.find(r=>r.id===selected);
  const pages=Math.ceil((page?.total??0)/size);
  return <section className="min-w-0 space-y-3 text-xs">
    {!recent && <div className="flex flex-wrap items-center gap-2">
      {onBackToDraft && (
        <button type="button" className={control+" text-accent-trick hover:border-accent-trick"} onClick={onBackToDraft}>
          ‹ {t("records.backToDraft")}
        </button>
      )}
      <h3 className="mr-auto text-sm font-semibold">{t("records.title")}</h3>
      <div className="flex items-center gap-1">
        {(["decks","timeline"] as const).map(mode=>(
          <button key={mode} type="button" className={control} aria-pressed={view===mode} onClick={()=>setView(mode)}>
            {t(mode==="decks"?"records.byDeck":"records.byTimeline")}
          </button>
        ))}
      </div>
      <select className={control} aria-label={t("records.all")} value={category} onChange={e=>{filter(e.target.value);jump(0)}}>
        {["","constructed","brawl","limited","unknown"].map(c=><option value={c} key={c}>{t("records."+(c||"all"))}</option>)}
      </select>
      {view==="timeline" && <select className={control} aria-label={t("records.outcome")} value={outcome} onChange={e=>{result(e.target.value);jump(0)}}>
        {["","win","loss","other"].map(c=><option value={c} key={c}>{t("records."+(c||"outcome"))}</option>)}
      </select>}
      <button className={control} onClick={()=>refresh(v=>v+1)}>{t("records.refresh")}</button>
    </div>}
    {!recent && view==="decks" ? (
      <MatchDeckGroups category={category} revision={revision} renderMatchDetail={row=><Detail key={row.id} row={row}/>}/>
    ) : failed?<p role="alert">{t("records.failed")}</p>:!page?<p aria-busy>…</p>:!page.total?
      <p className="rounded-lg border border-dashed border-hairline p-4 leading-6 text-text-secondary">{t(category||outcome?"records.none":"records.empty")}</p>:
      <div className={recent?"":"grid items-start gap-3 md:grid-cols-[minmax(14rem,28%)_minmax(0,1fr)]"}>
        <div className="min-w-0 space-y-2">
          {pages>1&&!recent&&<div className="flex flex-wrap items-center justify-between gap-1">
            <button className={control} disabled={!page.index} onClick={()=>jump(page.index-1)}>←</button>
            <input className={control+" w-16"} aria-label={t("work.page")} key={page.index} type="number" min={1} max={pages} defaultValue={page.index+1}
              onKeyDown={e=>{if(e.key==="Enter")e.currentTarget.blur()}}
              onBlur={e=>{const n=Number(e.target.value);if(Number.isInteger(n)&&n>0&&n<=pages)jump(n-1);else e.target.value=String(page.index+1)}}/>
            / {pages}<button className={control} disabled={page.index+1>=pages} onClick={()=>jump(page.index+1)}>→</button>
          </div>}
          <div className="max-h-[55vh] space-y-2 overflow-y-auto">
            {page.rows.map(row=>{
              const cover=row.coverArenaId?coverCards[row.coverArenaId]:undefined;
              const formatText=t("format."+row.format.replace(/^format\./,""),{defaultValue:t("records.unknown")});
              const title=resolveDeckDisplayTitle(row.deckName,cover,preferredArtLang,formatText);
              const isSelected=!recent&&current?.id===row.id;
              return <DeckBannerShell key={row.id} coverCard={cover} colors={row.colors} selected={isSelected}>
                <button onClick={()=>open?open(row.id):select(row.id)} aria-pressed={isSelected}
                  className="block w-full p-2 text-left">
                  <SummaryLine row={row} title={cover||row.deckName?title:undefined}/>
                </button>
              </DeckBannerShell>;
            })}
          </div>
        </div>
        {!recent&&current&&<Detail key={current.id} row={current}/>}
      </div>}
  </section>;
}
