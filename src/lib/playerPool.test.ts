import { describe, expect, it } from "vitest";
import { arenaText, basicName, groups, poolEntries } from "./playerPool";
import type { CardMeta } from "@/types/tracker";

const make=(nameEn:string,cmc:number,colors:string[],types=["Creature"])=>({nameEn,cmc,colors,types} as CardMeta);
const cards:Record<number,CardMeta>={
  1:{...make("Alpha",5,["W"]),nameZh:"示例甲"},
  2:make("Beta",2,["G"]),
  3:make("Alpha",5,["W"]),
  4:make("Nonbasic",0,[],["Land"]),
  5:make("Trick",1,["W"],["Instant"]),
};
const deck={main:poolEntries([1,2,1,4],cards),basics:[{color:"W",nameEn:"Plains",count:3}],sideboard:poolEntries([5],cards)};
describe("player pool",()=>{
  it("groups by type then cost across colors and folds different printings without mutating the input",()=>{
    const entries=poolEntries([1,3,2,4,5],cards);
    const result=groups(entries,cards);
    expect(result.map(r=>r.type)).toEqual(["creature","instant","land"]);
    expect(result[0].entries.map(e=>[e.arenaId,e.count])).toEqual([[2,1],[1,2]]);
    expect(entries[0].count).toBe(1);
  });
  it("retains duplicates, basics, nonbasic lands and sideboard in Arena sections",()=>{
    expect(arenaText(deck,cards,"en")).toBe("Deck\n2 Alpha\n1 Beta\n1 Nonbasic\n3 Plains\n\nSideboard\n1 Trick");
    expect(arenaText(deck,cards,"zh")).toBe("Deck\n2 示例甲\n1 Beta\n1 Nonbasic\n3 平原\n\nSideboard\n1 Trick");
  });
  it("keeps English MTGA code independent from localized UI basic land display",()=>{
    expect(arenaText(deck,cards,"en")).toBe("Deck\n2 Alpha\n1 Beta\n1 Nonbasic\n3 Plains\n\nSideboard\n1 Trick");
    expect(basicName("Plains","zh")).toBe("平原");
  });
  it("does not silently omit missing card names",()=>{
    expect(arenaText({...deck,sideboard:poolEntries([99],cards)},cards,"zh")).toBeNull();
    expect(arenaText({...deck,sideboard:poolEntries([99],cards)},cards,"en")).toBeNull();
  });
});
