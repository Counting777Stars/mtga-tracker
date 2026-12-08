import { describe, expect, it } from "vitest";
import type { CardMeta } from "@/types/tracker";
import {
  compareDeckCards,
  deckCategory,
  sortDeckEntries,
} from "./deckSort";

function card(
  overrides: Partial<CardMeta> & { arenaId: number; nameEn: string }
): CardMeta {
  return {
    setCode: "TST",
    nameZh: null,
    manaCost: "",
    cmc: 0,
    colors: [],
    types: [],
    typeLineZh: null,
    rarity: "common",
    orderMythic: 0,
    orderColor: 0,
    enText: "",
    zhText: "",
    isDfc: false,
    backZhName: null,
    backZhText: null,
    localArtCropPath: null,
    localFrontImgPath: null,
    localBackImgPath: null,
    frontImgLang: "en",
    ...overrides,
  } as CardMeta;
}

describe("deckCategory", () => {
  it("复合类型按 生物 > 地 > 瞬间 > 法术 > 其他 归类", () => {
    expect(deckCategory(card({ arenaId: 1, nameEn: "A", types: ["Artifact", "Creature"] }))).toBe("creature");
    expect(deckCategory(card({ arenaId: 2, nameEn: "B", types: ["Land", "Creature"] }))).toBe("creature");
    expect(deckCategory(card({ arenaId: 3, nameEn: "C", types: ["Land"] }))).toBe("land");
    expect(deckCategory(card({ arenaId: 4, nameEn: "D", types: ["Instant"] }))).toBe("instant");
    expect(deckCategory(card({ arenaId: 5, nameEn: "E", types: ["Sorcery"] }))).toBe("sorcery");
    expect(deckCategory(card({ arenaId: 6, nameEn: "F", types: ["Artifact"] }))).toBe("other");
  });
});

describe("compareDeckCards", () => {
  it("CMC 升序 → 颜色序 W/U/B/R/G → 多色 → 无色 → 名称", () => {
    const white = card({ arenaId: 10, nameEn: "W", cmc: 1, colors: ["W"] });
    const blue = card({ arenaId: 11, nameEn: "U", cmc: 1, colors: ["U"] });
    const gold = card({ arenaId: 12, nameEn: "G", cmc: 1, colors: ["W", "U"] });
    const colorless = card({ arenaId: 13, nameEn: "C", cmc: 1, colors: [] });
    const result = [colorless, gold, blue, white].sort((a, b) =>
      compareDeckCards(a, b, true)
    );
    expect(result.map((entry) => entry.nameEn)).toEqual(["W", "U", "G", "C"]);
  });

  it("全量视图地牌置底", () => {
    const land = card({ arenaId: 20, nameEn: "Land", cmc: 0, types: ["Land"] });
    const spell = card({ arenaId: 21, nameEn: "Spell", cmc: 5, types: ["Sorcery"] });
    expect([land, spell].sort((a, b) => compareDeckCards(a, b, true))[0].nameEn).toBe(
      "Spell"
    );
    expect([land, spell].sort((a, b) => compareDeckCards(a, b, false))[0].nameEn).toBe(
      "Land"
    );
  });
});

describe("sortDeckEntries", () => {
  it("不修改原数组且返回稳定顺序", () => {
    const entries = [
      { card: card({ arenaId: 31, nameEn: "Threat", cmc: 3, types: ["Creature"] }) },
      { card: card({ arenaId: 30, nameEn: "Cheap", cmc: 1, types: ["Instant"] }) },
    ];
    const sorted = sortDeckEntries(entries);
    expect(sorted[0].card.nameEn).toBe("Cheap");
    expect(entries[0].card.nameEn).toBe("Threat");
  });
});
