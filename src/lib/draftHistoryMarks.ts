import type { DraftHistoryDetail, DraftHistoryStepScore } from "@/lib/tauri";

export type StepMarkBadge =
  | { kind: "actual"; className: string }
  | { kind: "latest"; rank: 1 | 2 | 3; className: string }
  | { kind: "historical"; className: string };

export interface CardStepMarks {
  frameClass: string;
  badges: StepMarkBadge[];
}

type Step = DraftHistoryDetail["steps"][number];

export function isAiDraftSource(source?: string | null): boolean {
  return source === "ai_draftbot" || source === "ai_synergy";
}

function resolveLatestRank(
  latestStep?: DraftHistoryStepScore | null,
  arenaId?: number,
): 1 | 2 | 3 | null {
  if (
    !latestStep?.available ||
    !isAiDraftSource(latestStep.engineSource) ||
    !latestStep.candidates.length ||
    arenaId === undefined
  ) {
    return null;
  }
  const idx = latestStep.candidates.findIndex((c) => c.arenaId === arenaId);
  if (idx === 0) return 1;
  if (idx === 1) return 2;
  if (idx === 2) return 3;
  return null;
}

export function resolveCardStepMarks(
  arenaId: number,
  step: Step,
  latestStep?: DraftHistoryStepScore | null,
): CardStepMarks {
  const isPicked = step.picked.includes(arenaId);
  const latestRank = resolveLatestRank(latestStep, arenaId);
  const histSourceValid = Boolean(
    step.historicalTop3 && isAiDraftSource(step.historicalTop3.engineSource),
  );
  const histTop1 = histSourceValid
    ? step.historicalTop3?.candidates.find((c) => c.rank === 1) ??
      step.historicalTop3?.candidates[0]
    : undefined;
  const isHistTop1 = histTop1?.arenaId === arenaId;

  const badges: StepMarkBadge[] = [];
  if (isPicked) {
    badges.push({
      kind: "actual",
      className: "border-emerald-400/75 bg-emerald-500/20 text-emerald-200",
    });
  }
  if (latestRank !== null) {
    badges.push({
      kind: "latest",
      rank: latestRank,
      className:
        latestRank === 1
          ? "border-sky-400/80 bg-sky-500/20 text-sky-200"
          : "border-sky-400/50 bg-sky-500/10 text-sky-300",
    });
  }
  if (isHistTop1) {
    badges.push({
      kind: "historical",
      className: "border-amber-400/80 bg-amber-500/20 text-amber-200",
    });
  }

  let frameClass = "";
  if (isPicked) {
    frameClass = "border-2 border-emerald-400";
    if (latestRank !== null) frameClass += " ring-1 ring-inset ring-sky-400/80";
    else if (isHistTop1) frameClass += " ring-1 ring-inset ring-amber-400/80";
  } else if (latestRank === 1) {
    frameClass = "border-2 border-sky-400";
    if (isHistTop1) frameClass += " ring-1 ring-inset ring-amber-400/80";
  } else if (latestRank === 2 || latestRank === 3) {
    frameClass = "border-2 border-dashed border-sky-400/75";
    if (isHistTop1) frameClass += " ring-1 ring-inset ring-amber-400/80";
  } else if (isHistTop1) {
    frameClass = "border-2 border-amber-400";
  }

  return { frameClass, badges };
}

export function draftSourceLabelKey(source?: string | null): string {
  switch (source) {
    case "ai_draftbot":
    case "draftbot":
      return "trace.sourceDraftBot";
    case "ai_synergy":
    case "cloud_synergy":
      return "trace.sourceSynergy";
    case "local":
      return "trace.sourceLocal";
    default:
      return "trace.sourceFallback";
  }
}
