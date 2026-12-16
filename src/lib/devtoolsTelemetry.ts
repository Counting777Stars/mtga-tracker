/**
 * Phase A2：调试台内存事件流（Issue #28 Mutual Go）。
 *
 * - 纯内存环形缓冲区（上限 200 条），**严禁落盘**；
 * - 仅 `developerMode === true` 时记录（关闭时 `recordDevtoolsEvent` 直接短路，零开销）；
 * - 显式插桩（公共控制条操作 + `toggleOverlayWindow` / `dispatchOverlayMockControl` /
 *   `applyMatchUpdate` 边界），不 monkey-patch `invoke`。
 */

export type DevtoolsEventCategory = "overlay" | "ipc" | "match" | "error";

export interface DevtoolsEvent {
  id: number;
  /** epoch ms */
  time: number;
  category: DevtoolsEventCategory;
  action: string;
  detail?: string;
}

const MAX_EVENTS = 200;

let enabled = false;
let seq = 0;
let events: DevtoolsEvent[] = [];
const listeners = new Set<() => void>();

function notify(): void {
  for (const listener of listeners) {
    listener();
  }
}

/** settingsStore 在 developerMode 变化时调用；关闭时清空并停止记录。 */
export function setDevtoolsTelemetryEnabled(value: boolean): void {
  enabled = value;
  if (!value) {
    events = [];
  }
  notify();
}

export function isDevtoolsTelemetryEnabled(): boolean {
  return enabled;
}

export function recordDevtoolsEvent(
  category: DevtoolsEventCategory,
  action: string,
  detail?: string
): void {
  if (!enabled) {
    return;
  }
  seq += 1;
  const entry: DevtoolsEvent = {
    id: seq,
    time: Date.now(),
    category,
    action,
    detail: detail && detail.length > 200 ? `${detail.slice(0, 200)}…` : detail,
  };
  // 必须生成新数组，React setState 才能感知变化（P1-2）。
  events = [entry, ...events].slice(0, MAX_EVENTS);
  notify();
}

export function getDevtoolsEvents(): DevtoolsEvent[] {
  return events;
}

export function clearDevtoolsEvents(): void {
  events = [];
  notify();
}

export function subscribeDevtoolsEvents(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
