import { create } from "zustand";
import type { HoverTargetPayload, LogicalRect } from "@/types/tracker";

interface RegisteredTarget {
  el: HTMLElement;
  payload: HoverTargetPayload;
}

export interface ActiveHoverState {
  payload: HoverTargetPayload;
  anchorRect: LogicalRect;
}

const TARGET_REGISTRY = new Map<string, RegisteredTarget>();
let lastCursorPoint: { x: number; y: number } | null = null;

const CONTEXT_PRIORITY: Record<HoverTargetPayload["context"], number> = {
  trick: 3,
  threat: 2,
  draft: 1,
  match: 1,
};

interface HoverStoreState {
  activeHover: ActiveHoverState | null;
  setActiveHoverDirect: (hover: ActiveHoverState | null) => void;
  clearHover: () => void;
  clearHoverSession: () => void;
}

export const useHoverStore = create<HoverStoreState>((set) => ({
  activeHover: null,
  setActiveHoverDirect: (activeHover) => set({ activeHover }),
  clearHover: () => set({ activeHover: null }),
  clearHoverSession: () => {
    lastCursorPoint = null;
    set({ activeHover: null });
  },
}));

function rectToLogical(r: DOMRect): LogicalRect {
  return {
    x: r.left,
    y: r.top,
    width: r.width,
    height: r.height,
  };
}

export function registerHoverTarget(id: string, el: HTMLElement, payload: HoverTargetPayload) {
  TARGET_REGISTRY.set(id, { el, payload });
  const cur = useHoverStore.getState().activeHover;
  if (cur?.payload.id === id) {
    const r = el.getBoundingClientRect();
    useHoverStore.getState().setActiveHoverDirect({
      payload,
      anchorRect: r.width > 0 && r.height > 0 ? rectToLogical(r) : cur.anchorRect,
    });
    return;
  }
  if (!cur && lastCursorPoint !== null) {
    hitTestHoverAtPoint(lastCursorPoint.x, lastCursorPoint.y);
  }
}

export function unregisterHoverTarget(id: string) {
  TARGET_REGISTRY.delete(id);
  queueMicrotask(() => {
    // Only clear if the target did not immediately re-register in the same React commit.
    if (TARGET_REGISTRY.has(id)) {
      return;
    }
    const cur = useHoverStore.getState().activeHover;
    if (cur?.payload.id === id) {
      if (lastCursorPoint !== null) {
        hitTestHoverAtPoint(lastCursorPoint.x, lastCursorPoint.y);
      } else {
        useHoverStore.getState().clearHover();
      }
    }
  });
}

export function hitTestHoverAtPoint(x: number, y: number) {
  lastCursorPoint = { x, y };
  let winner: ActiveHoverState | null = null;
  let winnerPriority = -1;

  for (const { el, payload } of TARGET_REGISTRY.values()) {
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) {
      continue;
    }
    if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
      // 滚出推荐列表的卡条仍有 DOM 矩形，不能在标题或面板外触发预览。
      const clip = el.closest?.("[data-hover-clip]")?.getBoundingClientRect();
      if (clip && (x < clip.left || x > clip.right || y < clip.top || y > clip.bottom)) {
        continue;
      }
      const prio = CONTEXT_PRIORITY[payload.context];
      if (prio >= winnerPriority) {
        winnerPriority = prio;
        winner = {
          payload,
          anchorRect: rectToLogical(r),
        };
      }
    }
  }

  const current = useHoverStore.getState().activeHover;
  if (!winner && !current) {
    return;
  }
  if (
    winner &&
    current &&
    winner.payload.id === current.payload.id &&
    winner.payload.card === current.payload.card
  ) {
    return;
  }
  useHoverStore.getState().setActiveHoverDirect(winner);
}
