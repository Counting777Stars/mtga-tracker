import { describe, expect, it } from "vitest";
import {
  draftSourceLabelKey,
  isAiDraftSource,
  resolveCardStepMarks,
} from "./draftHistoryMarks";
import type { DraftHistoryDetail } from "./tauri";

type Step = DraftHistoryDetail["steps"][number];

const baseStep: Step = {
  packNumber: 1,
  pickNumber: 1,
  pack: [101, 102, 103, 104],
  picked: [102],
  gap: false,
  localPick: null,
  historicalTop3: {
    engineSource: "ai_draftbot",
    modelId: "TRK-draftbot-20261126-a1b2c3d4",
    candidates: [
      { arenaId: 101, rank: 1, score: 0.91 },
      { arenaId: 103, rank: 2, score: 0.85 },
      { arenaId: 104, rank: 3, score: 0.78 },
    ],
  },
};

describe("draftHistoryMarks", () => {
  it("applies distinct Scheme A frames and inline badges for actual, latest AI top3, and pick-time AI top1", () => {
    expect(isAiDraftSource("ai_draftbot")).toBe(true);
    expect(isAiDraftSource("ai_synergy")).toBe(true);
    expect(isAiDraftSource("17lands")).toBe(false);
    expect(isAiDraftSource("local_heuristic")).toBe(false);
    expect(isAiDraftSource("local")).toBe(false);

    const latestStep = {
      available: true,
      engineSource: "ai_draftbot",
      modelId: "TRK-draftbot-v002-20261215-deadbeef",
      candidates: [
        { arenaId: 101, rank: 1, score: 0.95 },
        { arenaId: 103, rank: 2, score: 0.88 },
        { arenaId: 104, rank: 3, score: 0.72 },
      ],
    };

    const actual = resolveCardStepMarks(102, baseStep, latestStep);
    expect(actual.frameClass).toContain("border-emerald-400");
    expect(actual.badges.map((b) => b.kind)).toEqual(["actual"]);

    const top1Overlap = resolveCardStepMarks(101, baseStep, latestStep);
    expect(top1Overlap.frameClass).toContain("border-sky-400");
    expect(top1Overlap.frameClass).toContain("ring-amber-400");
    expect(top1Overlap.badges.map((b) => b.kind)).toEqual(["latest", "historical"]);

    const latest2 = resolveCardStepMarks(103, baseStep, latestStep);
    expect(latest2.frameClass).toContain("border-dashed");
    expect(latest2.frameClass).toContain("border-sky-400");
    expect(latest2.badges).toMatchObject([{ kind: "latest", rank: 2 }]);
  });

  it("never emits recommendation badges or frames when source is non-AI", () => {
    const legacyNonAiStep: Step = {
      ...baseStep,
      picked: [101],
      localPick: { arenaId: 102, score: 0.9 },
      historicalTop3: {
        engineSource: "17lands",
        modelId: "local-17lands",
        candidates: [{ arenaId: 103, rank: 1, score: 0.9 }],
      },
    };
    const localStep = {
      available: true,
      engineSource: "local",
      modelId: "local-17lands",
      candidates: [{ arenaId: 104, rank: 1, score: 0.88 }],
    };

    // Actual picked card keeps only actual pick mark.
    const picked = resolveCardStepMarks(101, legacyNonAiStep, localStep);
    expect(picked.badges.map((b) => b.kind)).toEqual(["actual"]);
    expect(picked.frameClass).toContain("border-emerald-400");
    expect(picked.frameClass).not.toContain("sky-400");
    expect(picked.frameClass).not.toContain("amber-400");

    // Non-picked cards get zero recommendation marks from local or 17lands.
    expect(resolveCardStepMarks(102, legacyNonAiStep, localStep)).toEqual({ frameClass: "", badges: [] });
    expect(resolveCardStepMarks(103, legacyNonAiStep, localStep)).toEqual({ frameClass: "", badges: [] });
    expect(resolveCardStepMarks(104, legacyNonAiStep, localStep)).toEqual({ frameClass: "", badges: [] });

    expect(draftSourceLabelKey("ai_draftbot")).toBe("trace.sourceDraftBot");
    expect(draftSourceLabelKey("ai_synergy")).toBe("trace.sourceSynergy");
    expect(draftSourceLabelKey("local")).toBe("trace.sourceLocal");
  });
});
