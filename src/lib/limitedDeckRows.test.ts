import { describe, expect, it } from "vitest";
import type { CardMeta, LimitedBasicLand } from "@/types/tracker";
import { limitedDeckRows } from "./limitedDeckRows";

const basics: LimitedBasicLand[] = [
  { color: "G", nameEn: "Forest", count: 7 },
  { color: "U", nameEn: "Island", count: 10 },
];

function card(arenaId: number, nameEn: string, cmc = 0): CardMeta {
  return {
    arenaId, nameEn, cmc, nameZh: null, setCode: "TST", manaCost: "", colors: [],
    types: ["Land"], typeLineZh: null, rarity: "common", orderMythic: 0, orderColor: 0,
    enText: "", zhText: "", isDfc: false, backZhName: null, backZhText: null,
    localArtCropPath: null, localFrontImgPath: null, localBackImgPath: null, frontImgLang: "en",
  };
}

describe("recommended deck rows", () => {
  it("uses deck ordering and preserves counts and missing metadata", () => {
    const main = [1, 2, 3, 4, 5].map((arenaId) => ({ arenaId, count: arenaId, nameEn: 'Test ' + arenaId }));
    const cache: Record<number, CardMeta> = {
      1: card(1, "Land"),
      2: { ...card(2, "Expensive", 5), types: ["Creature"] },
      3: { ...card(3, "Red", 2), types: ["Instant"], colors: ["R"] },
      4: { ...card(4, "Blue", 2), types: ["Creature"], colors: ["U"] },
    };
    const rows = limitedDeckRows({ main, basics }, cache, "en");
    expect(rows.map((r) => r.count)).toEqual([4, 3, 2, 1, 5, 10, 7]);
    expect(rows[4].name).toBe("Test 5");
    expect(rows[4].card).toBeUndefined();
  });

  it("localizes uncached lands without inventing a hover target", () => {
    const deck = { main: [], basics };
    const zh = limitedDeckRows(deck, {}, "zh");
    expect(zh.map((r) => [r.name, r.colors, r.card])).toEqual([
      ["海岛", ["U"], undefined], ["树林", ["G"], undefined],
    ]);
    expect(limitedDeckRows(deck, {}, "en").map((r) => r.name)).toEqual(["Island", "Forest"]);
  });

  it("prefers real cached art without mutating the shared metadata", () => {
    const art = { ...card(2, "Island"), localArtCropPath: "island.jpg" };
    const rows = limitedDeckRows({ main: [], basics }, { 1: card(1, "Island"), 2: art }, "zh");
    expect(rows[0].card).toMatchObject({ arenaId: 2, colors: ["U"], nameZh: "海岛" });
    expect(art.colors).toEqual([]);
    expect(art.nameZh).toBeNull();
  });
});
