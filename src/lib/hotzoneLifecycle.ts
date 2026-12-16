/**
 * 纯逻辑的 Hotzone 生命周期跟踪器（Phase 3e D-R4 / D-R6.4）。
 *
 * 与 React/DOM 解耦，便于在无 jsdom 的环境下做单元测试：
 * - `attach(null)` 后再 `attach(el)`（晚挂载）也能正确注册；
 * - `resync()` 在兄弟元素推移后刷新坐标（ResizeObserver 监听不到自身尺寸不变的情况）。
 */
export interface HotzoneRectLike {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface HotzoneElementLike {
  getBoundingClientRect(): HotzoneRectLike;
}

export interface HotzoneCallbacks {
  upsert(rect: HotzoneRectLike): void;
  remove(): void;
}

export interface HotzoneTracker {
  attach(el: HotzoneElementLike | null): void;
  detach(): void;
  resync(): void;
  isAttached(): boolean;
}

export function createHotzoneTracker(callbacks: HotzoneCallbacks): HotzoneTracker {
  let element: HotzoneElementLike | null = null;

  const sync = () => {
    if (!element) {
      return;
    }
    const rect = element.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      callbacks.remove();
      return;
    }
    callbacks.upsert(rect);
  };

  return {
    attach(el) {
      element = el;
      if (el) {
        sync();
      } else {
        callbacks.remove();
      }
    },
    detach() {
      element = null;
      callbacks.remove();
    },
    resync() {
      sync();
    },
    isAttached() {
      return element !== null;
    },
  };
}
