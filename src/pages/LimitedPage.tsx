import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Sparkles } from "lucide-react";
import { DraftTransfer } from "@/components/dashboard/DraftTransfer";
import { PoolBrowser, action } from "@/components/dashboard/PoolBrowser";
import { PoolGroups } from "@/components/dashboard/PoolGroups";
import { useDeckCards } from "@/components/dashboard/PlayerCards";
import { LimitedDeckActions } from "@/components/dashboard/LimitedDeckActions";
import { LimitedGuide } from "@/components/dashboard/LimitedGuide";
import { useLocalCards } from "@/lib/useLocalCards";
import { useSettingsStore } from "@/stores/settingsStore";
import { useMatchStore } from "@/stores/matchStore";
import { moveDeckEntry } from "@/lib/limitedDeck";
import { limitedDeckWorkbenchSourceKey } from "@/lib/limitedDeckSource";
import { amount, arenaText, basicName, poolEntries } from "@/lib/playerPool";
import { isLandCard } from "@/lib/deckSort";
import {
  buildLimitedDeck, publishLimitedDeck, resolveLimitedPoolText, setLimitedDeckPanelVisible,
  toggleOverlayWindow, recomputeLimitedLands, saveExportFile, type HistorySession,
} from "@/lib/tauri";
import type { BuiltLimitedDeck, LimitedDeckEntry, ResolveLimitedPoolResult } from "@/types/tracker";

const empty:number[]=[];
export function LimitedPage({active,incoming,consume}:{
  active:boolean; incoming:HistorySession|null; consume:()=>void;
}) {
  const {t}=useTranslation();
  const lang=useSettingsStore(s=>s.preferredArtLang);
  const [session,setSession]=useState<HistorySession|null>(null);
  const [pending,queue]=useState<HistorySession|null>(null);
  const [manual,setManual]=useState("");
  const [resolution,resolve]=useState<ResolveLimitedPoolResult|null>(null);
  const [deck,setDeck]=useState<BuiltLimitedDeck|null>(null);
  const [preview,showPool]=useState(true);
  const [busy,setBusy]=useState(false);
  const [notice,notify]=useState("");
  const seq=useRef(0);
  const ids=session?.pool??resolution?.arenaIds??empty;
  const cards=useLocalCards(ids,true);
  const deckCards=useMatchStore(s=>s.cardCache);
  useDeckCards(deck);
  const rows=useMemo(()=>poolEntries(ids,cards),[ids,cards]);
  const code=session ? arenaText({main:rows,basics:[],sideboard:[]},cards,"en") : manual;
  const missing=ids.some(id=>!cards[id]);
  const invalid=!!resolution?.unresolved.length;
  const setCode=session?.setCode || resolution?.detectedSetCode || cards[ids[0]]?.setCode;
  const ready=ids.length>0 && !missing && !invalid && (!session || session.hasFinalPool);
  const dirty=!!manual.trim() || !!deck;
  const replacement=incoming??pending;
  const blocked=busy||!!replacement;
  const cancel=useCallback(()=>{queue(null);consume()},[consume]);
  const reset=useCallback((next:HistorySession|null,text:string)=>{
    ++seq.current;
    setSession(next);
    setManual(text);
    resolve(null);
    setDeck(null);
    showPool(true);
    notify("");
  },[]);
  const accept=useCallback(()=>{
    if(!replacement||busy||!active)return;
    reset(replacement,"");
    cancel();
  },[replacement,busy,active,reset,cancel]);
  useEffect(()=>{
    if(!manual.trim()||session)return;
    const token=seq.current;
    let stale=false;
    const timeout=setTimeout(()=>{
      void resolveLimitedPoolText({text:manual}).then(result=>{
        if(!stale && token===seq.current)resolve(result);
      }).catch(()=>{if(!stale && token===seq.current)notify("work.invalid")});
    },300);
    return ()=>{stale=true;clearTimeout(timeout)};
  },[manual,session]);
  useEffect(()=>()=>{++seq.current},[]);
  useEffect(()=>{
    if(!notice)return;
    const timer=setTimeout(()=>notify(""),5000);
    return ()=>clearTimeout(timer);
  },[notice]);

  async function run(task:(current:()=>boolean)=>Promise<void>,failure:string) {
    if(blocked)return;
    const token=++seq.current;
    const current=()=>token===seq.current;
    setBusy(true);
    notify("");
    try{await task(current)}
    catch{if(current())notify(failure)}
    finally{if(current())setBusy(false)}
  }
  function generate(){
    if(!ready)return;
    void run(async current=>{
      const result=await buildLimitedDeck({draftId:session?.draftId??null,poolArenaIds:session?null:ids,setCode});
      if(!current())return;
      setDeck(result);
      showPool(false);
    },"work.failed");
  }
  function move(entry:LimitedDeckEntry,toSide:boolean){
    if(!deck)return;
    void run(async current=>{
      const moved=moveDeckEntry(deck.main,deck.sideboard,entry.arenaId,toSide);
      const lands=moved.main.filter(e=>isLandCard(cards[e.arenaId]));
      const nonbasicLandCount=amount(lands);
      const basics=await recomputeLimitedLands({
        mainSpellIds:moved.main.filter(e=>!lands.includes(e)).flatMap(e=>Array(e.count).fill(e.arenaId)),
        landCount:deck.landCount,nonbasicLandCount,setCode:setCode??"",
      });
      if(!current())return;
      setDeck({...deck,...moved,basics,landCount:amount(basics)+nonbasicLandCount,
        spellCount:amount(moved.main)-nonbasicLandCount});
    },"work.failed");
  }
  function output(kind:"overlay"|"copy"|"file"){
    if(!deck)return;
    void run(async current=>{
      if(kind==="overlay"){
        await publishLimitedDeck(deck);
        await setLimitedDeckPanelVisible(true);
        await toggleOverlayWindow(true);
        if(current())notify("work.shown");
        return;
      }
      const text=arenaText(deck,{...cards,...deckCards},"en");
      if(!text)throw Error();
      if(kind==="copy")await navigator.clipboard.writeText(text);
      else if(!await saveExportFile("limited-deck.txt",text))return;
      if(current())notify(kind==="copy"?"limited.workbench.copied":"work.saved");
    },"work.outputFailed");
  }
  const total=deck?amount(deck.main)+amount(deck.basics):0;
  const result=deck&&!preview;
  return <section className="space-y-3 text-sm">
    <DraftTransfer incoming={replacement} busy={busy} active={active} accept={accept} consume={cancel}
      dirty={dirty} source={null}/>
    <div className="grid items-start gap-4 md:grid-cols-[minmax(15rem,30%)_minmax(0,1fr)]">
      <aside className="min-w-0 space-y-3 rounded-xl border border-hairline bg-surface p-3">
        <h3 className="font-semibold">{t("trace.history")}</h3>
        <PoolBrowser active={active} selected={session?.draftId} choose={queue} disabled={blocked}/>
        {!result && <>
          <label className="block text-xs">{t("work.input")}
            <textarea value={code??""} placeholder={t("work.paste")} disabled={blocked||!!session&&!code}
              onChange={e=>reset(null,e.target.value)} spellCheck={false}
              className="mt-2 block h-36 w-full resize-y rounded-lg border border-hairline bg-black/30 p-2 font-mono leading-5"/>
          </label>
          {session && <button className={action} disabled={blocked} onClick={()=>reset(null,"")}>{t("work.clear")}</button>}
          {invalid && <p role="alert" className="break-words text-xs text-amber-300">{t("work.invalid")} {resolution?.unresolved.map(r=>r.name).join(" · ")}</p>}
          {!!resolution?.basicLandsSkipped && <p className="text-xs">{t("work.skipped",{n:resolution.basicLandsSkipped})}</p>}
          <button disabled={blocked||!ready} onClick={generate}
            className="flex w-full items-center justify-center gap-2 rounded-lg bg-accent-trick p-2 font-semibold text-black disabled:opacity-40">
            <Sparkles size={16}/>{t(busy?"limited.workbench.building":"limited.workbench.build")}
          </button>
        </>}
        <div className="space-y-1 text-xs leading-5 text-text-secondary">
          <p>{t(limitedDeckWorkbenchSourceKey(deck?.engineSource))}</p>
          {deck?.modelId && (
            <p className="font-mono text-[11px] text-text-primary/80">
              {t("work.modelIdLabel")}: {deck.modelId}
            </p>
          )}
        </div>
      </aside>
      <div className="min-w-0 space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <button className={action} aria-pressed={preview} onClick={()=>showPool(true)}>
            {t(session&&!session.hasFinalPool?"trace.partial":"work.pool")} · {ids.length}
          </button>
          {deck && <button className={action} aria-pressed={!preview} onClick={()=>showPool(false)}>{t("work.result")} · {total}/40</button>}
          {session && <span className="text-xs text-text-secondary">{session.setCode} · {new Date(session.startedAt*1000).toLocaleString()}</span>}
        </div>
        {notice && <p role="status" className="rounded bg-white/5 p-2 text-xs">{t(notice)}</p>}
        {!result || !deck ? <div className="space-y-4 rounded-xl border border-hairline bg-surface p-4">
          {session&&!session.hasFinalPool && <p className="text-amber-300">{t("work.partial")}</p>}
          {missing && <p className="text-amber-300">{t("trace.missing")}</p>}
          {!ids.length && <p className="py-10 text-center text-text-secondary">{t(session||resolution?"work.empty":"work.choose")}</p>}
          <PoolGroups rows={rows} cards={cards}/>
        </div> : <>
          <LimitedDeckActions hasDeck={!blocked&&total===40} onShowOverlay={()=>output("overlay")}
            onCopy={()=>output("copy")} onExport={()=>output("file")}/>
          <p className="text-xs text-text-secondary">{t("work.manual")}</p>
          <LimitedGuide deck={deck}/>
          <div className="grid items-start gap-3 xl:grid-cols-2">
            {[true,false].map(main=><section key={String(main)} className="min-w-0 space-y-3 rounded-xl border border-hairline bg-surface p-3">
              <h3 className="font-semibold">{t(main?"limited.workbench.main":"limited.workbench.sideboard")} · {main?total:amount(deck.sideboard)}</h3>
              <PoolGroups rows={main?deck.main:deck.sideboard} cards={cards} main={main} disabled={blocked||missing} move={move}/>
              {main && deck.basics.map(b=><p key={b.color} className="flex justify-between rounded bg-white/5 px-2 py-1">
                {basicName(b.nameEn,lang)}<span>×{b.count}</span>
              </p>)}
            </section>)}
          </div>
        </>}
      </div>
    </div>
  </section>;
}
