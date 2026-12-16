import type { BuiltLimitedDeck, CardMeta, LimitedDeckEntry } from "@/types/tracker";

type Cache = Record<number,CardMeta>;
type Language = "zh" | "en";
const order = ["creature","planeswalker","instant","sorcery","artifact","enchantment","battle","land","other"];
const basics: Record<string,string> = {Plains:"平原",Island:"海岛",Swamp:"沼泽",Mountain:"山脉",Forest:"树林",Wastes:"荒野"};
export const basicName = (name:string,lang:Language) => lang==="zh" ? basics[name] ?? name : name;
export const amount = (entries:{count:number}[]) => entries.reduce((n,e)=>n+e.count,0);

export function poolEntries(ids:number[], cards:Cache) {
  const counts = new Map<number,number>();
  for (const id of ids) counts.set(id,(counts.get(id)??0)+1);
  return [...counts].map(([arenaId,count])=>({arenaId,count,nameEn:cards[arenaId]?.nameEn??""}));
}

// Keep one real printing as the move target. Recalculate it after each single-card move.
export function groups(rows:LimitedDeckEntry[],cards:Cache) {
  const merged=new Map<string,LimitedDeckEntry>();
  for (const row of rows) {
    const key=cards[row.arenaId]?.nameEn.trim() || row.nameEn.trim() || "#"+row.arenaId;
    const prior=merged.get(key);
    if (prior) prior.count+=row.count;
    else merged.set(key,{...row});
  }
  const result=new Map<string,LimitedDeckEntry[]>();
  for (const row of merged.values()) {
    const types=cards[row.arenaId]?.types.map(t=>t.toLowerCase())??[];
    const type=order.find(k=>types.includes(k))??"other";
    const entries=result.get(type)??[];
    entries.push(row);
    result.set(type,entries);
  }
  return order.filter(type=>result.has(type)).map(type=>({
    type, entries:result.get(type)!.sort((a,b)=>
      (cards[a.arenaId]?.cmc??Infinity)-(cards[b.arenaId]?.cmc??Infinity) || a.nameEn.localeCompare(b.nameEn))
  }));
}

export function arenaText(deck:Pick<BuiltLimitedDeck,"main"|"basics"|"sideboard">, cards:Cache, lang:Language) {
  function lines(rows:LimitedDeckEntry[], includeBasics=false) {
    const names=new Map<string,number>();
    for (const row of rows) {
      const card=cards[row.arenaId];
      const name=(lang==="zh" && card?.nameZh?.trim()) || card?.nameEn.trim() || row.nameEn.trim();
      if (!name) return null;
      names.set(name,(names.get(name)??0)+row.count);
    }
    if (includeBasics) for (const land of deck.basics) {
      const name=basicName(land.nameEn,lang);
      names.set(name,(names.get(name)??0)+land.count);
    }
    return [...names].map(([name,n])=>n+" "+name);
  }
  const main=lines(deck.main,true), side=lines(deck.sideboard);
  if (!main || !side) return null;
  return ["Deck", ...main, ...(side.length?["","Sideboard",...side]:[])].join("\n");
}
