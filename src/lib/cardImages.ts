import type { CardMeta } from "../types/tracker";

/** 自动退避重试节奏（Issue #57）：新对局/手动重试时重置。 */
export const IMAGE_RETRY_DELAYS_MS = [15_000, 45_000, 120_000] as const;

/** CardBar 用 art crop 渲染；两张都缺才视为「无图」（避免把只有 crop 缺的卡无限重试）。 */
export function cardHasLocalImage(card: CardMeta | null | undefined): boolean {
  if (!card) {
    return false;
  }
  return Boolean(card.localArtCropPath || card.localFrontImgPath);
}

/** 已缓存但无本地图的卡（保持 arenaId 升序，便于稳定测试/去重）。 */
export function missingImageArenaIds(
  cardCache: Record<number, CardMeta>
): number[] {
  return Object.entries(cardCache)
    .filter(([, card]) => !cardHasLocalImage(card))
    .map(([arenaId]) => Number(arenaId))
    .filter((arenaId) => Number.isFinite(arenaId) && arenaId > 0)
    .sort((left, right) => left - right);
}

/** 下一次重试延迟；`attempt` 从 0 开始，超过上限返回 null（停止）。 */
export function imageRetryDelayMs(attempt: number): number | null {
  if (!Number.isFinite(attempt) || attempt < 0) {
    return IMAGE_RETRY_DELAYS_MS[0];
  }
  const index = Math.min(Math.floor(attempt), IMAGE_RETRY_DELAYS_MS.length - 1);
  return attempt >= IMAGE_RETRY_DELAYS_MS.length
    ? null
    : IMAGE_RETRY_DELAYS_MS[index];
}

/** 取出所有已到期的 arenaId（P2 优化：合并成一次批量 IPC）。 */
export function dueImageRetryIds(
  dueAt: ReadonlyMap<number, number>,
  now: number
): number[] {
  const ids: number[] = [];
  for (const [arenaId, dueTime] of dueAt) {
    if (dueTime <= now) {
      ids.push(arenaId);
    }
  }
  return ids.sort((left, right) => left - right);
}
