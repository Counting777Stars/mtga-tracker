import { describe, expect, it } from "vitest";
import type {
  CardMeta,
  DeckCardEntry,
  MatchOverlayState,
  ThreatItem,
} from "@/types/tracker";
import { mergeOpponentCards, opponentCardKey } from "./opponentCards";

type HandSlot = MatchOverlayState["opponentHandSlots"][number];

function card(overrides: Partial<CardMeta> & { arenaId: number; nameEn: string }) {
  return {
    setCode: "ANB",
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

function played(count: number, meta: CardMeta): DeckCardEntry {
  return {
    card: meta,
    initialCount: count,
    remainingCount: count,
    drawProbability: 0,
  };
}

function slot(meta: CardMeta): HandSlot {
  return {
    instanceId: meta.arenaId + 10000,
    drawnTurn: 1,
    isOpeningHand: false,
    zone: "hand",
    revealedCard: meta,
  };
}

function threat(meta: CardMeta): ThreatItem {
  return {
    instanceId: meta.arenaId + 20000,
    card: meta,
    zone: "battlefield",
    tier: "A",
    threatScore: 8,
    ptText: "2/2",
    isTapped: false,
    isToken: false,
    count: 1,
    reasons: [],
  };
}

function byName(entries: ReturnType<typeof mergeOpponentCards>) {
  return Object.fromEntries(entries.map((entry) => [entry.card.nameEn, entry.count]));
}

const sanctuaryCat = card({ arenaId: 75458, nameEn: "Sanctuary Cat" });

describe("opponentCardKey", () => {
  it("同名异画合并键为规范化英文名，占位卡回退 arenaId", () => {
    expect(opponentCardKey(sanctuaryCat)).toBe("sanctuary cat");
    expect(
      opponentCardKey(card({ arenaId: 68804, nameEn: "Sanctuary Cat" }))
    ).toBe("sanctuary cat");
    expect(opponentCardKey(card({ arenaId: 12345, nameEn: "Card #12345" }))).toBe(
      "arena:12345"
    );
  });
});

describe("mergeOpponentCards", () => {
  it("1 张回手/亮明的圣堂猫：played 1 + revealed 1 → ×1（不回手 +1）", () => {
    const merged = mergeOpponentCards(
      [played(1, sanctuaryCat)],
      [slot(sanctuaryCat)],
      []
    );
    expect(byName(merged)).toEqual({ "Sanctuary Cat": 1 });
  });

  it("真 2 张同名牌（played 2 + 1 张亮明手牌）→ ×2", () => {
    const merged = mergeOpponentCards(
      [played(2, sanctuaryCat)],
      [slot(sanctuaryCat)],
      []
    );
    expect(byName(merged)).toEqual({ "Sanctuary Cat": 2 });
  });

  it("两张同名牌同时亮明在手（played 2 + handSlots 2）→ ×2", () => {
    const merged = mergeOpponentCards(
      [played(2, sanctuaryCat)],
      [slot(sanctuaryCat), slot(sanctuaryCat)],
      []
    );
    expect(byName(merged)).toEqual({ "Sanctuary Cat": 2 });
  });

  it("仅亮明手牌（played 为空，兜底/mock）→ 按手牌数显示", () => {
    const merged = mergeOpponentCards(
      [],
      [slot(sanctuaryCat), slot(sanctuaryCat)],
      []
    );
    expect(byName(merged)).toEqual({ "Sanctuary Cat": 2 });
  });

  it("同名异画 2 张 + 1 张亮明 → ×2（不额外相加）", () => {
    const alt = card({ arenaId: 68804, nameEn: "Sanctuary Cat", setCode: "ANA" });
    const merged = mergeOpponentCards(
      [played(1, sanctuaryCat), played(1, alt)],
      [slot(sanctuaryCat)],
      []
    );
    expect(byName(merged)).toEqual({ "Sanctuary Cat": 2 });
  });

  it("threat 已在 played / 同名时不再补 +1", () => {
    const other = card({ arenaId: 75455, nameEn: "Loxodon Line Breaker" });
    const merged = mergeOpponentCards(
      [played(1, sanctuaryCat)],
      [],
      [threat(sanctuaryCat), threat(other)]
    );
    expect(byName(merged)).toEqual({
      "Sanctuary Cat": 1,
      "Loxodon Line Breaker": 1,
    });
  });

  it("保留 justChanged 提示", () => {
    const entry = { ...played(1, sanctuaryCat), justChanged: "played" as const };
    const merged = mergeOpponentCards([entry], [], []);
    expect(merged[0].justChanged).toBe("played");
  });
});
