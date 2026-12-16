import { describe, expect, it } from "vitest";
import type { CardMeta } from "@/types/tracker";
import {
  compareDeckCards,
  deckCategory,
  isPlaceholderCard,
  matchesDeckFilter,
  sortDeckEntries,
  sortEntriesWithCards,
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

function sortedNames(cards: CardMeta[], landsLast = true): string[] {
  return [...cards]
    .sort((left, right) => compareDeckCards(left, right, landsLast))
    .map((entry) => entry.nameEn);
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

describe("matchesDeckFilter", () => {
  const land = card({ arenaId: 40, nameEn: "Island", types: ["Land"], typeLineZh: "基本地 — 海岛" });
  const creature = card({ arenaId: 41, nameEn: "Bear", types: ["Creature"], cmc: 2 });
  const artifact = card({ arenaId: 42, nameEn: "Rock", types: ["Artifact"], cmc: 2 });

  it("全部 / 非地 / 类型分类互斥口径", () => {
    expect(matchesDeckFilter(land, "all")).toBe(true);
    expect(matchesDeckFilter(creature, "all")).toBe(true);
    expect(matchesDeckFilter(land, "nonland")).toBe(false);
    expect(matchesDeckFilter(creature, "nonland")).toBe(true);
    expect(matchesDeckFilter(artifact, "nonland")).toBe(true);
    expect(matchesDeckFilter(creature, "creature")).toBe(true);
    expect(matchesDeckFilter(land, "creature")).toBe(false);
  });

  it("未水合占位卡按非地/其他计入", () => {
    const placeholder = card({ arenaId: 43, nameEn: "Card #43" });
    expect(isPlaceholderCard(placeholder)).toBe(true);
    expect(matchesDeckFilter(placeholder, "nonland")).toBe(true);
    expect(matchesDeckFilter(placeholder, "other")).toBe(true);
  });
});

describe("compareDeckCards", () => {
  it("CMC 升序 → 颜色序 W/U/B/R/G → 多色 → 无色 → 名称", () => {
    const white = card({ arenaId: 10, nameEn: "W", cmc: 1, colors: ["W"], types: ["Creature"] });
    const blue = card({ arenaId: 11, nameEn: "U", cmc: 1, colors: ["U"], types: ["Creature"] });
    const gold = card({ arenaId: 12, nameEn: "G", cmc: 1, colors: ["W", "U"], types: ["Creature"] });
    const colorless = card({ arenaId: 13, nameEn: "C", cmc: 1, colors: [], types: ["Artifact"] });
    expect(sortedNames([colorless, gold, blue, white])).toEqual(["W", "U", "G", "C"]);
  });

  it("同费多色按色组细分：WU 在 WB 之前", () => {
    const wu = card({ arenaId: 14, nameEn: "WU Card", cmc: 2, colors: ["W", "U"], types: ["Creature"] });
    const wb = card({ arenaId: 15, nameEn: "WB Card", cmc: 2, colors: ["W", "B"], types: ["Creature"] });
    expect(sortedNames([wb, wu])).toEqual(["WU Card", "WB Card"]);
  });

  it("全量视图地牌置底，且占位卡不挤在 0 费顶部", () => {
    const land = card({ arenaId: 20, nameEn: "Land", cmc: 0, types: ["Land"] });
    const spell = card({ arenaId: 21, nameEn: "Spell", cmc: 5, types: ["Sorcery"] });
    const placeholder = card({ arenaId: 22, nameEn: "Card #22", cmc: 0 });
    expect(sortedNames([land, placeholder, spell])).toEqual(["Spell", "Land", "Card #22"]);
    // landsLast=false 时地牌参与费用排序（CMC 0 在最前），占位卡仍最后。
    expect(sortedNames([land, placeholder, spell], false)).toEqual([
      "Land",
      "Spell",
      "Card #22",
    ]);
  });

  it("地组内：非基本地在前，基本地按 平原→海岛→沼泽→山脉→树林→荒野，雪境殿后", () => {
    const mountain = card({ arenaId: 30, nameEn: "Mountain", cmc: 0, types: ["Land"], typeLineZh: "基本地 — 山脉" });
    const forest = card({ arenaId: 31, nameEn: "Forest", cmc: 0, types: ["Land"], typeLineZh: "基本地 — 树林" });
    const snowIsland = card({ arenaId: 32, nameEn: "Snow-Covered Island", cmc: 0, types: ["Land"], typeLineZh: "基本地 — 海岛" });
    const island = card({ arenaId: 33, nameEn: "Island", cmc: 0, types: ["Land"], typeLineZh: "基本地 — 海岛" });
    const triome = card({ arenaId: 34, nameEn: "Triome", cmc: 0, types: ["Land"], typeLineZh: "地 — 平原 海岛 沼泽" });
    expect(sortedNames([mountain, forest, snowIsland, island, triome])).toEqual([
      "Triome",
      "Island",
      "Snow-Covered Island",
      "Mountain",
      "Forest",
    ]);
  });
});

describe("sortDeckEntries", () => {
  it("不修改原数组且返回稳定顺序", () => {
    const entries = [
      { card: card({ arenaId: 51, nameEn: "Threat", cmc: 3, types: ["Creature"] }) },
      { card: card({ arenaId: 50, nameEn: "Cheap", cmc: 1, types: ["Instant"] }) },
    ];
    const sorted = sortDeckEntries(entries);
    expect(sorted[0].card.nameEn).toBe("Cheap");
    expect(entries[0].card.nameEn).toBe("Threat");
  });
});

describe("sortEntriesWithCards", () => {
  it("按记牌器规则排序已水合条目并将缺失卡牌置于末尾", () => {
    const cards = {
      100: card({ arenaId: 100, nameEn: "Emrakul, the Promised End", cmc: 13, types: ["Creature"] }),
      101: card({ arenaId: 101, nameEn: "Island", types: ["Basic", "Land"], nameZh: "海岛" }),
      102: card({ arenaId: 102, nameEn: "Sneak Attack", cmc: 4, colors: ["R"], types: ["Enchantment"] }),
    };
    const rows = [
      { arenaId: 100, count: 3 },
      { arenaId: 999, count: 1 },
      { arenaId: 101, count: 2 },
      { arenaId: 102, count: 4 },
    ];
    const sorted = sortEntriesWithCards(rows, cards);
    expect(sorted.map((item) => item.arenaId)).toEqual([102, 100, 101, 999]);
    expect(sorted[0].card?.nameEn).toBe("Sneak Attack");
    expect(sorted[3].card).toBeUndefined();
  });
});
