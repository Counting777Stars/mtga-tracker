/**
 * Phase 4B-3：原型候选条的乐观选中态推导（纯逻辑，便于单测）。
 *
 * - `undefined`：没有本地乐观状态，以 Rust 广播为准；
 * - `null`：玩家刚点「同一候选」解锁，立即回退到自动 Top-1 高亮；
 * - `string`：玩家刚点某个候选，立即显示为手动锁定。
 */
export type OptimisticArchetypeSelection = string | null | undefined;

export interface ResolvedArchetypeSelection {
  id: string | undefined;
  locked: boolean;
}

export function resolveArchetypeSelection(
  optimistic: OptimisticArchetypeSelection,
  backendId: string | undefined,
  backendLocked: boolean | undefined
): ResolvedArchetypeSelection {
  if (optimistic === null) {
    return { id: backendId, locked: false };
  }
  if (optimistic !== undefined) {
    return { id: optimistic, locked: true };
  }
  return { id: backendId, locked: backendLocked === true };
}

/**
 * 点击候选后的下一状态：未锁定时点任何候选都锁定；已锁定同候选才解锁回自动。
 */
export function nextArchetypeSelection(
  clickedId: string,
  effectiveId: string | undefined,
  effectiveLocked: boolean
): string | null {
  return effectiveLocked && effectiveId === clickedId ? null : clickedId;
}
