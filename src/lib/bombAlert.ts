import type { MatchLiveSnapshot, MatchOverlayState } from "../types/tracker";

/**
 * Phase 4A-2：live 炸弹提示的稳定 key（`arenaId:untilMs`）。
 *
 * 后端在 4.5s 窗口内持续下发同一个 `bombAlert`；前端用这个 key 做「已关闭」
 * 抑制，避免用户在窗口内手动关闭后又被下一帧弹出来。
 */
export function liveBombKey(
  snapshot: MatchLiveSnapshot | null | undefined
): string | null {
  const prediction = snapshot?.threatPrediction;
  const bomb = prediction?.bombAlert;
  if (!bomb) {
    return null;
  }
  return `${bomb.arenaId}:${prediction?.bombAlertUntilMs ?? 0}`;
}

/** live 模式：若当前炸弹已被用户关闭，则从派生状态中隐藏它（不切 dataMode）。 */
export function applyBombDismissal(
  state: MatchOverlayState,
  dataMode: "live" | "mock",
  snapshot: MatchLiveSnapshot | null | undefined,
  dismissedBombKey: string | null
): MatchOverlayState {
  if (dataMode !== "live" || !dismissedBombKey) {
    return state;
  }
  const key = liveBombKey(snapshot);
  if (!key || key !== dismissedBombKey) {
    return state;
  }
  return { ...state, recentBombAlert: null };
}
