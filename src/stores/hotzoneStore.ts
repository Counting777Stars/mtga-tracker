import { setInteractiveHotzones } from "@/lib/tauri";
import type { InteractiveHotzone, LogicalRect } from "@/types/tracker";

const HOTZONES = new Map<string, LogicalRect>();
let flushTimer: number | null = null;

type ResyncListener = () => void;
const resyncListeners = new Set<ResyncListener>();
let resyncScheduled = false;

function flushToBackend() {
  flushTimer = null;
  const payload: InteractiveHotzone[] = Array.from(HOTZONES.entries()).map(
    ([id, rect]) => ({ id, rect })
  );
  try {
    void setInteractiveHotzones(payload).catch((error) => {
      // F4：后端 sanitize 拒收时不再静默吞错，保留上一次成功列表并暴露日志。
      console.warn("[hotzone] 同步热区失败（已保留上一次成功列表）", error);
    });
  } catch (error) {
    console.warn("[hotzone] 同步热区异常（已保留上一次成功列表）", error);
  }
}

function scheduleFlush() {
  if (typeof window === "undefined") {
    return;
  }
  if (flushTimer !== null) {
    window.clearTimeout(flushTimer);
  }
  flushTimer = window.setTimeout(flushToBackend, 16);
}

/**
 * D-R4：折叠区展开/收起、面板内容变化会推移同面板内的兄弟热区，
 * 而它们自身宽高不变（ResizeObserver 不触发）。这里提供全局坐标重同步：
 * 下一帧把所有已挂载的 <Hotzone> 重新测一次 getBoundingClientRect。
 */
export function requestHotzoneResync() {
  if (typeof window === "undefined" || resyncScheduled) {
    return;
  }
  resyncScheduled = true;
  window.requestAnimationFrame(() => {
    resyncScheduled = false;
    for (const listener of resyncListeners) {
      listener();
    }
  });
}

export function subscribeHotzoneResync(listener: ResyncListener): () => void {
  resyncListeners.add(listener);
  return () => {
    resyncListeners.delete(listener);
  };
}

export function upsertHotzoneRect(id: string, rect: LogicalRect) {
  if (rect.width <= 0 || rect.height <= 0) {
    HOTZONES.delete(id);
  } else {
    HOTZONES.set(id, rect);
  }
  scheduleFlush();
}

export function removeHotzoneRect(id: string) {
  if (HOTZONES.delete(id)) {
    scheduleFlush();
  }
}

export function getRegisteredHotzonesSnapshot(): InteractiveHotzone[] {
  return Array.from(HOTZONES.entries()).map(([id, rect]) => ({ id, rect }));
}
