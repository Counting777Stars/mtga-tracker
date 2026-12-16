import { describe, expect, it } from "vitest";
import { MOCK_CARDS } from "../mock/mockData";
import { draftGrade, draftScore, hasPackScores, pickReasons } from "./draftScore";

const card = { ...MOCK_CARDS.brigid,
  limitedRating: { grade: "B-", gihWr: 0.58, iwd: null, alsa: null } };
const reason = { key: "overlay.draftReasons.ai" };
const item = { arenaId: 1, score: 60.2, rank: 1, reasons: [reason] };
const pack = { ratingsSource: "ai_draftbot", packCandidates: [item] };

describe("draft score mode", () => {
  it("never substitutes a grade or win rate for a valid AI score", () => {
    expect(hasPackScores(pack)).toBe(true);
    expect(draftScore({ card, score: 60.2 }, true)).toBe("AI 60.20");
    expect(draftScore({ card, score: 0 }, true)).toBe("AI 0.00");
    expect(draftScore({ card, score: NaN }, true)).toBe("—");
  });

  it("uses grades alone while offline, including when only win rate exists", () => {
    for (const ratingsSource of ["17lands", "local_heuristic", "mixed", ""]) {
      expect(hasPackScores({ ...pack, ratingsSource })).toBe(false);
    }
    expect(draftScore({ card, score: 99 }, false)).toBe("B-");
    expect(draftGrade({ limitedRating: { ...card.limitedRating, grade: null } })).toBe("—");
    expect(draftGrade({})).toBe("—");
  });

  it("requires full per-card evidence for the current engine", () => {
    expect(hasPackScores(null)).toBe(false);
    expect(hasPackScores({ ...pack, packCandidates: [] })).toBe(false);
    for (const other of [{ ...item, reasons: [] }, { ...item, score: Infinity }]) {
      expect(hasPackScores({ ...pack, packCandidates: [item, other] })).toBe(false);
    }
    const synergy = { ...pack, ratingsSource: "ai_synergy" };
    expect(hasPackScores(synergy)).toBe(false);
    expect(hasPackScores({ ...synergy, packCandidates: [
      { ...item, reasons: [{ key: "overlay.draftReasons.aiSynergy" }] },
    ] })).toBe(true);
  });

  it("retains pick context without showing a second scoring system", () => {
    const fit = { key: "overlay.draftReasons.colorFit" };
    expect(pickReasons([reason, { key: "overlay.draftReasons.fusion", value: 88 },
      { key: "overlay.draftReasons.gih" }, fit])).toEqual([reason, fit]);
  });
});
