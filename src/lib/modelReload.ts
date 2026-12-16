import type { ReloadStatus } from "@/lib/tauri";

export const IDLE_RELOAD_STATUS: ReloadStatus = { revision: 0, phase: "idle" };

/** Keep only newer reload revisions so out-of-order events never overwrite fresh status. */
export function mergeReloadStatus(prev: ReloadStatus, next: ReloadStatus): ReloadStatus {
  return next.revision > prev.revision ? next : prev;
}

export function clearExpiredReloadStatus(
  prev: ReloadStatus,
  expiredRevision: number,
): ReloadStatus {
  return prev.revision === expiredRevision ? { ...prev, phase: "idle" } : prev;
}
