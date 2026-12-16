import type { CardMeta, DraftLiveSnapshot, DraftPickCandidate, DraftReason } from "../types/tracker";
import { isAiDraftSource } from "./draftHistoryMarks";

// Rust can merge a partial model response into a local ranking. Only matched
// cards receive the model reason. Never present that mixed ranking as AI.
export function hasPackScores(pack?: Pick<DraftLiveSnapshot, "ratingsSource" | "packCandidates"> | null) {
  if (!pack?.packCandidates.length || !isAiDraftSource(pack.ratingsSource)) return false;
  const key = pack.ratingsSource === "ai_synergy"
    ? "overlay.draftReasons.aiSynergy" : "overlay.draftReasons.ai";
  return pack.packCandidates.every(c =>
    Number.isFinite(c.score) && c.reasons.some(reason => reason.key === key));
}

export function draftGrade(card: Pick<CardMeta, "limitedRating">) {
  return card.limitedRating?.grade?.trim() || "—";
}

export function draftScore(candidate: Pick<DraftPickCandidate, "score" | "card">, ai: boolean) {
  if (!ai) return draftGrade(candidate.card);
  return Number.isFinite(candidate.score) ? "AI " + candidate.score.toFixed(2) : "—";
}

export function pickReasons(reasons: DraftReason[]) {
  return reasons.filter(({ key }) =>
    /^overlay\.draftReasons\.(ai|aiSynergy|bomb|removal|evasion|colorFit|colorOpen|offColor|curveTwo|creatureCount|basicLand)$/.test(key));
}
