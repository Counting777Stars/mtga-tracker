import { describe, expect, it } from "vitest";

import { replayPhaseLabel, replayPhaseOrFallback } from "./replayPhase";

const t = (key: string) =>
  ({
    "devtools.replay.phase.combat": "战斗阶段",
    "devtools.replay.phase.main1": "第一主阶段",
    "devtools.replay.step.declareAttack": "宣告攻击者",
    "devtools.replay.step.draw": "抓牌",
    "devtools.replay.matchEnded": "对局结束",
    "devtools.replay.phaseUnknown": "—",
  })[key] ?? key;

describe("replayPhaseLabel", () => {
  it("joins phase and step", () => {
    expect(replayPhaseLabel("Phase_Combat", "Step_DeclareAttack", t)).toBe(
      "战斗阶段 · 宣告攻击者"
    );
  });

  it("shows phase only when step is empty", () => {
    expect(replayPhaseLabel("Phase_Main1", "", t)).toBe("第一主阶段");
  });

  it("shows step only when phase is empty", () => {
    expect(replayPhaseLabel("", "Step_Draw", t)).toBe("抓牌");
  });

  it("falls back to raw enum for unknown values", () => {
    expect(replayPhaseLabel("Phase_Unknown", "Step_Unknown", t)).toBe(
      "Phase_Unknown · Step_Unknown"
    );
  });

  it("returns empty string when both are empty", () => {
    expect(replayPhaseLabel("", "", t)).toBe("");
  });

  it("falls back to event label for MatchCompleted", () => {
    expect(replayPhaseOrFallback("", "", "MatchCompleted", t)).toBe("对局结束");
    expect(replayPhaseOrFallback("", "", "GameState", t)).toBe("—");
  });
});
