/**
 * Issue #91：回放阶段/步骤枚举 → 本地化文案。
 *
 * GRE `turnInfo` 使用英文枚举（`Phase_Combat` / `Step_DeclareAttack`），
 * 未知枚举原样回退显示（不报错），空值由调用方决定兜底。
 */
export type ReplayPhaseTranslate = (
  key: string,
  options?: { defaultValue?: string }
) => string;

const PHASE_KEYS: Record<string, string> = {
  Phase_Beginning: "devtools.replay.phase.beginning",
  Phase_Main1: "devtools.replay.phase.main1",
  Phase_Combat: "devtools.replay.phase.combat",
  Phase_Main2: "devtools.replay.phase.main2",
  Phase_Ending: "devtools.replay.phase.ending",
};

const STEP_KEYS: Record<string, string> = {
  Step_Untap: "devtools.replay.step.untap",
  Step_Upkeep: "devtools.replay.step.upkeep",
  Step_Draw: "devtools.replay.step.draw",
  Step_BeginCombat: "devtools.replay.step.beginCombat",
  Step_DeclareAttack: "devtools.replay.step.declareAttack",
  Step_DeclareBlock: "devtools.replay.step.declareBlock",
  Step_FirstStrikeDamage: "devtools.replay.step.firstStrikeDamage",
  Step_CombatDamage: "devtools.replay.step.combatDamage",
  Step_EndCombat: "devtools.replay.step.endCombat",
  Step_End: "devtools.replay.step.end",
  Step_Cleanup: "devtools.replay.step.cleanup",
};

const EVENT_FALLBACK_KEYS: Record<string, string> = {
  MatchCompleted: "devtools.replay.matchEnded",
};

function localized(
  mapping: Record<string, string>,
  value: string | null | undefined,
  t: ReplayPhaseTranslate
): string {
  const raw = (value ?? "").trim();
  if (!raw) {
    return "";
  }
  const key = mapping[raw];
  return key ? t(key) : raw;
}

/** 返回「战斗阶段 · 宣告攻击者」/「第一主阶段」；无阶段返回空串。 */
export function replayPhaseLabel(
  phase: string | null | undefined,
  step: string | null | undefined,
  t: ReplayPhaseTranslate
): string {
  const phaseText = localized(PHASE_KEYS, phase, t);
  const stepText = localized(STEP_KEYS, step, t);
  if (phaseText && stepText) {
    return `${phaseText} · ${stepText}`;
  }
  return phaseText || stepText;
}

/** 阶段为空时按帧事件兜底（如 MatchCompleted → 对局结束，其余 → —）。 */
export function replayPhaseOrFallback(
  phase: string | null | undefined,
  step: string | null | undefined,
  frameLabel: string | null | undefined,
  t: ReplayPhaseTranslate
): string {
  const label = replayPhaseLabel(phase, step, t);
  if (label) {
    return label;
  }
  const fallbackKey = EVENT_FALLBACK_KEYS[frameLabel ?? ""];
  if (fallbackKey) {
    return t(fallbackKey);
  }
  return t("devtools.replay.phaseUnknown");
}
