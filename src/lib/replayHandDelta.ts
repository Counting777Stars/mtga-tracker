import type { MatchLiveSnapshot } from "../types/tracker";

export interface ReplayHandDelta {
  addedPlayer: number[];
  removedPlayer: number[];
  opponentDelta: number;
}

/**
 * Issue #82 PR 82-2：对比前后两帧快照，得到手牌 +NEW / 离手与对手手牌张数变化。
 *
 * 纯函数（不依赖 store），便于 vitest 直测。
 */
export function computeHandDelta(
  previous: MatchLiveSnapshot | null | undefined,
  current: MatchLiveSnapshot | null | undefined
): ReplayHandDelta {
  const before = previous?.playerHand ?? [];
  const after = current?.playerHand ?? [];
  const beforeCounts = new Map<number, number>();
  for (const card of before) {
    beforeCounts.set(card.arenaId, (beforeCounts.get(card.arenaId) ?? 0) + 1);
  }
  const afterCounts = new Map<number, number>();
  for (const card of after) {
    afterCounts.set(card.arenaId, (afterCounts.get(card.arenaId) ?? 0) + 1);
  }
  const addedPlayer: number[] = [];
  for (const [arenaId, count] of afterCounts) {
    const previousCount = beforeCounts.get(arenaId) ?? 0;
    for (let index = previousCount; index < count; index += 1) {
      addedPlayer.push(arenaId);
    }
  }
  const removedPlayer: number[] = [];
  for (const [arenaId, count] of beforeCounts) {
    const currentCount = afterCounts.get(arenaId) ?? 0;
    for (let index = currentCount; index < count; index += 1) {
      removedPlayer.push(arenaId);
    }
  }
  const opponentDelta =
    (current?.opponentHandCount ?? 0) - (previous?.opponentHandCount ?? 0);
  return { addedPlayer, removedPlayer, opponentDelta };
}
