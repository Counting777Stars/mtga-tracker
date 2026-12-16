import { useId } from "react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import type { CardMeta } from "@/types/tracker";
import { CardImageSlot } from "./CardImageSlot";
import { getDisplayFrontName } from "@/components/card/colorStyle";
import { useSettingsStore } from "@/stores/settingsStore";

function Landscape({ tone }: { tone: number }) {
  const id = useId();
  const color = ["#66d9ee", "#fec560", "#53dcaa"][tone];
  return <svg aria-hidden="true" viewBox="0 0 100 140" preserveAspectRatio="xMidYMid slice" className="h-full w-full">
    <defs>
      <radialGradient id={id} cx=".52" cy=".48" r=".78">
        <stop stopColor={color}/><stop offset=".5" stopColor={["#23527a","#85412c","#14615c"][tone]}/>
        <stop offset="1" stopColor="#0b1326"/>
      </radialGradient>
    </defs>
    <path fill={`url(#${id})`} d="M0 0h100v140H0z"/>
    <g fill="none" stroke="#fff6cf" strokeWidth=".6">
      <circle cx="50" cy="54" r="26"/><circle cx="50" cy="54" r="29" opacity=".45"/>
      <path d="M50 12v84M10 54h80M50 22l20 32-20 32-20-32z"/>
    </g>
    <path fill="#fff8d8" d="M50 31l9 23-9 18-9-18z"/>
    <path fill={color} d="M50 31v41l9-18z"/>
    <path fill="#152238" opacity=".69" d="M0 58l27 30 7-9 22 17 18-21 6 5 20-24v84H0z"/>
    <path fill="#0a1324" d="M0 79l19 17 9-2 20 18 21-17 6 2 25-17v60H0z"/>
    <path stroke={color} fill="none" opacity=".55" d="M0 110h100m-64 5h28m-19 5h10"/>
  </svg>;
}

export function AssistantArt({ kind, rows }: {
  kind: number; rows: {card: CardMeta; value: string}[];
}) {
  const { t } = useTranslation();
  const lang = useSettingsStore((s) => s.preferredArtLang);
  return <div className="relative flex h-44 items-center justify-center overflow-hidden border-b border-hairline bg-[radial-gradient(ellipse_at_top,#24445a,#0d131e)]">
    {!rows.length && kind !== 1 ? (
      <div className="w-[88%] space-y-1.5 rounded-xl border border-white/15 bg-black/40 p-2">
        <div className="flex items-center justify-between text-xs font-semibold">
          {t(kind === 0 ? "playerHub.tracker" : "playerHub.build")}
          <span className={kind === 0 ? "text-accent-trick" : "text-accent-pro"}>◆</span>
        </div>
        {[0,1,2].map(i => <div key={i} className="relative flex h-7 items-center overflow-hidden rounded bg-gradient-to-r from-slate-800 to-black/60">
          <div className="h-full w-1/3"><Landscape tone={(kind+i)%3} /></div>
          <span className="ml-2 h-1 rounded-full bg-slate-400/40" style={{width: [28,38,22][i]+"%"}} />
          <i className="ml-auto mr-2 h-3 w-3 rounded-full border border-white/30 bg-white/15" />
        </div>)}
      </div>
    ) : rows.length && kind !== 1 ? <div className="w-full space-y-1 px-3">
      {rows.map(({card,value},i) => <CardBar key={i} card={card} rightText={value}
        context="match" hoverId={`home-${kind}-${i}`} />)}
    </div> : <div className="flex w-full items-center justify-center gap-2 px-3">
      {(rows.length ? rows : [null,null,null]).map((row,i) => {
        const first = row ? i === 0 : i === 1;
        return <div key={i} className="relative w-[29%] max-w-[86px]" style={{transform:`translateY(${first ? -4 : 5}px)`}}>
          <div className={`aspect-[5/7] overflow-hidden rounded-lg border shadow-lg ${first ? "border-accent-pro shadow-amber-500/20" : "border-accent-trick shadow-sky-500/20"}`}>
            {row ? <CardImageSlot localPath={row.card.localFrontImgPath ?? row.card.localArtCropPath}
              colors={row.card.colors} alt={getDisplayFrontName(row.card,lang)}
              emptyLabel={getDisplayFrontName(row.card,lang)} aspectClass="h-full w-full" /> :
              <Landscape tone={(kind+i)%3} />}
          </div>
          {row && <b className="absolute -top-2 left-1/2 -translate-x-1/2 rounded-full bg-black/90 px-2 text-xs">{row.value}</b>}
        </div>;
      })}
    </div>}
    {!rows.length && <span className="absolute bottom-2 right-2 rounded bg-black/65 px-2 py-0.5 text-[11px] text-slate-300">{t("playerHub.example")}</span>}
  </div>;
}
