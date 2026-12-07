import { setInteractiveHotzones } from "@/lib/tauri";
import type { InteractiveHotzone, LogicalRect } from "@/types/tracker";

const HOTZONES = new Map<string, LogicalRect>();
let flushTimer: number | null = null;

function flushToBackend() {
  flushTimer = null;
  const payload: InteractiveHotzone[] = Array.from(HOTZONES.entries()).map(
    ([id, rect]) => ({ id, rect })
  );
  void setInteractiveHotzones(payload);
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
