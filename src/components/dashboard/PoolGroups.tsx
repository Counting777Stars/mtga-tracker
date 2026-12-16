import type { CardMeta, LimitedDeckEntry } from "@/types/tracker";
import { useTranslation } from "react-i18next";
import { amount, groups } from "@/lib/playerPool";
import { isLandCard } from "@/lib/deckSort";
import { CardBar } from "@/components/card/CardBar";
import { PreviewTarget } from "./DashboardPreview";
import { DeckCurve, WorkbenchRow } from "./PlayerCards";

export function PoolGroups({rows,cards,move,main=false,disabled}:{
  rows:LimitedDeckEntry[]; cards:Record<number,CardMeta>; main?:boolean; disabled?:boolean;
  move?:(row:LimitedDeckEntry,toSide:boolean)=>void;
}){
  const {t}=useTranslation();
  const bins=[0,0,0,0,0,0];
  for(const row of rows) {
    const card=cards[row.arenaId];
    if(card && !isLandCard(card)) bins[Math.min(5,Math.max(0,Math.ceil(card.cmc)-1))]+=row.count;
  }
  return <>
    {!move && rows.length>0 && <DeckCurve bins={bins}/>}
    <div className={move?"space-y-3":"grid items-start gap-4 lg:grid-cols-2"}>
      {groups(rows,cards).map(({type,entries})=><section key={type} className="min-w-0 space-y-1">
        <h4 className="flex justify-between border-b border-hairline pb-1 text-xs text-text-secondary">
          {t("work."+type)}<span>{amount(entries)}</span>
        </h4>
        {entries.map(entry=>{
          const card=cards[entry.arenaId];
          if(move) return <WorkbenchRow key={entry.arenaId} entry={entry} main={main} disabled={disabled} onMove={()=>move(entry,main)}/>;
          return card?<PreviewTarget key={entry.arenaId} card={card}>
            <CardBar hoverId={"full-"+entry.arenaId} card={card} context="draft" rightText={"×"+entry.count}/>
          </PreviewTarget>:<p key={entry.arenaId}>{t("trace.missing")} ×{entry.count}</p>;
        })}
      </section>)}
    </div>
  </>;
}
