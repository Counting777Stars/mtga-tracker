/** Issue #72：互动 trick 功能标签（key 与后端 `overlay.threatReasons.*` 同源）。 */
export const TRICK_FUNCTIONAL_TAG_ORDER = [
  "counter",
  "removal",
  "bounce",
  "protection",
  "combatTrick",
  "tapControl",
  "cardDraw",
  "flash",
] as const;

export type TrickFunctionalTag = (typeof TRICK_FUNCTIONAL_TAG_ORDER)[number];

/** 暗色 pill 色板（AA 对比度；文字仍表达完整语义）。 */
export const TRICK_TAG_CLASS: Record<TrickFunctionalTag, string> = {
  counter: "border-sky-400/30 bg-sky-500/15 text-sky-300",
  removal: "border-rose-400/30 bg-rose-500/15 text-rose-300",
  bounce: "border-cyan-400/30 bg-cyan-500/15 text-cyan-300",
  protection: "border-amber-400/30 bg-amber-500/15 text-amber-300",
  combatTrick: "border-emerald-400/30 bg-emerald-500/15 text-emerald-300",
  tapControl: "border-violet-400/30 bg-violet-500/15 text-violet-300",
  cardDraw: "border-indigo-400/30 bg-indigo-500/15 text-indigo-300",
  flash: "border-slate-400/30 bg-slate-400/15 text-slate-200",
};

const REASON_PREFIX = "overlay.threatReasons.";

function shortKey(reasonKey: string): string {
  return reasonKey.startsWith(REASON_PREFIX)
    ? reasonKey.slice(REASON_PREFIX.length)
    : reasonKey;
}

/** 行内 pill 只取第一个命中的功能类 key；仅 rating / 无命中返回 null（不渲染无信息量标签）。 */
export function primaryTrickTag(
  reasonKeys: string[] | undefined
): { key: TrickFunctionalTag; className: string } | null {
  if (!reasonKeys || reasonKeys.length === 0) {
    return null;
  }
  const normalized = new Set(reasonKeys.map(shortKey));
  for (const key of TRICK_FUNCTIONAL_TAG_ORDER) {
    if (normalized.has(key)) {
      return { key, className: TRICK_TAG_CLASS[key] };
    }
  }
  return null;
}
