import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { draftHistoryPage, type HistorySession } from "@/lib/tauri";
import { useLocalCards } from "@/lib/useLocalCards";
import { ManaCost } from "@/components/card/ManaCost";
import { CardBar } from "@/components/card/CardBar";
import { PreviewTarget } from "./DashboardPreview";

export const action = "rounded-lg border border-hairline px-3 py-2 text-xs hover:border-accent-trick disabled:opacity-40 aria-pressed:text-accent-trick";
export function PoolBrowser({recent=false,active=true,selected,choose,disabled}:{
  recent?:boolean;active?:boolean;selected?:string;choose:(s:HistorySession)=>void;disabled?:boolean;
}) {
  const {t,i18n}=useTranslation();
  const size=recent?2:4;
  const [index,setIndex]=useState(0);
  const [page,setPage]=useState<Awaited<ReturnType<typeof draftHistoryPage>>>();
  const [failure,fail]=useState(false);
  useEffect(()=>{
    if (!active) return;
    let stale=false;
    fail(false);
    setPage(undefined);
    void draftHistoryPage(index,null,size).then(p=>{if(!stale)setPage(p)}).catch(()=>{if(!stale)fail(true)});
    return ()=>{stale=true};
  },[index,active,size]);
  const ids=useMemo(()=>page?.rows.flatMap(r=>r.pool)??[],[page]);
  const cards=useLocalCards(ids);
  if (failure) return <p role="alert">{t("trace.failed")}</p>;
  if (!page) return <p aria-busy>…</p>;
  if (!page.total) return <p className="text-xs text-text-secondary">{t("playerHub.none")}</p>;
  const pages=Math.ceil(page.total/size);
  return <div className="space-y-2 text-xs">
    {page.rows.map((row,i)=>{
      const colors=["W","U","B","R","G"].filter(c=>row.pool.some(id=>cards[id]?.colors.some(v=>v===c)));
      const sample=row.pool.map(id=>cards[id]).filter(Boolean).sort((a,b)=>
        Number(!!b.localArtCropPath)-Number(!!a.localArtCropPath) || b.cmc-a.cmc)[0];
      return <div key={row.draftId} className={"rounded-lg border bg-card-bar p-2 "+(row.draftId===selected?"border-accent-trick":"border-hairline")}>
        <button disabled={disabled} onClick={()=>choose(row)} aria-pressed={row.draftId===selected}
          className="w-full space-y-1 text-left hover:text-accent-trick disabled:opacity-50">
          <span className="flex flex-wrap items-center justify-between gap-1">
            <span className="flex flex-wrap items-center gap-1.5">
              <b>#{page.index*size+i+1} · {row.setCode} · {t("playerHub.amount",{count:row.pool.length})}</b>
              {row.matchCount > 0 && (
                <span className={`rounded border px-1.5 py-0.5 text-[10px] font-semibold tabular-nums ${
                  row.wins >= row.losses
                    ? "border-emerald-400/50 bg-emerald-500/15 text-emerald-300"
                    : "border-rose-400/50 bg-rose-500/15 text-rose-300"
                }`}>
                  {t("trace.roundRecord", { wins: row.wins, losses: row.losses })}
                </span>
              )}
            </span>
            <ManaCost manaCost={colors.map(c=>"{"+c+"}").join("")}/>
          </span>
          <span className="flex flex-wrap justify-between gap-1 text-text-secondary">
            {new Date(row.startedAt*1000).toLocaleString(i18n.language)}
            <span className={row.hasFinalPool?"text-accent-trick":"text-amber-300"}>{t(row.hasFinalPool?"work.view":"trace.partial")} ›</span>
          </span>
        </button>
        {sample && <div className="mt-1"><PreviewTarget card={sample}><CardBar context="draft" card={sample}
          hoverId={"pool-"+(recent?"home":"list")+i} rightText=""/></PreviewTarget></div>}
      </div>;
    })}
    {!recent && pages>1 && <div className="flex flex-wrap items-center justify-between gap-1">
      <button className={action} disabled={!page.index} onClick={()=>setIndex(page.index-1)}>←</button>
      <input aria-label={t("work.page")} className="w-16 rounded bg-card-bar p-1" type="number" min={1} max={pages}
        key={page.index} defaultValue={page.index+1} onKeyDown={e=>{if(e.key==="Enter")e.currentTarget.blur()}}
        onBlur={e=>{const n=Number(e.target.value);if(Number.isInteger(n)&&n>=1&&n<=pages)setIndex(n-1);else e.target.value=String(page.index+1)}}/>
      / {pages}
      <button className={action} disabled={page.index+1>=pages} onClick={()=>setIndex(page.index+1)}>→</button>
    </div>}
  </div>;
}
