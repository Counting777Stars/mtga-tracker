import { useCallback, useRef, type ReactNode } from "react";
import { createHotzoneTracker } from "@/lib/hotzoneLifecycle";
import {
  removeHotzoneRect,
  requestHotzoneResync,
  subscribeHotzoneResync,
  upsertHotzoneRect,
} from "@/stores/hotzoneStore";

interface HotzoneProps {
  id: string;
  children?: ReactNode;
  className?: string;
  /** 条件热区（如仅内容溢出时才允许滚动）。 */
  enabled?: boolean;
  /** 锁定态 hover 时给一点背景反馈，提示"这里可以直接点"。 */
  hoverHighlight?: boolean;
  onWheel?: (event: React.WheelEvent<HTMLDivElement>) => void;
}

/**
 * 统一微交互热区（Phase 3e / D-R4 / D-R6）。
 *
 * 锁定态 overlay 由 Rust 做 Win32 穿透：只有注册过的 hotzone 矩形才恢复鼠标事件；
 * 而 DOM 层的 `pointer-events-none` 会向下继承，所以热区元素必须同时声明
 * `pointer-events-auto`。本组件用 **callback ref** 管理挂载生命周期：
 * - 元素晚挂载（例如坟场区先空后有牌）时也能注册/注销；
 * - ResizeObserver + window resize + `requestHotzoneResync()` 重同步坐标
 *   （兄弟折叠区展开导致的位置漂移不会被 ResizeObserver 捕获）；
 * - 卸载时清理，避免 Rust 侧遗留僵尸热区。
 */
export function Hotzone({
  id,
  children,
  className = "",
  enabled = true,
  hoverHighlight = true,
  onWheel,
}: HotzoneProps) {
  const cleanupRef = useRef<(() => void) | null>(null);
  const trackerRef = useRef<ReturnType<typeof createHotzoneTracker> | null>(null);

  const attachRef = useCallback(
    (el: HTMLDivElement | null) => {
      cleanupRef.current?.();
      cleanupRef.current = null;
      if (!el || !enabled) {
        trackerRef.current?.detach();
        trackerRef.current = null;
        removeHotzoneRect(id);
        return;
      }

      const tracker = createHotzoneTracker({
        upsert: (rect) =>
          upsertHotzoneRect(id, {
            x: rect.left,
            y: rect.top,
            width: rect.width,
            height: rect.height,
          }),
        remove: () => removeHotzoneRect(id),
      });
      trackerRef.current = tracker;
      tracker.attach(el);

      const unsubscribe = subscribeHotzoneResync(() => tracker.resync());
      const observer =
        typeof ResizeObserver !== "undefined"
          ? new ResizeObserver(() => tracker.resync())
          : null;
      observer?.observe(el);
      if (el.parentElement) {
        observer?.observe(el.parentElement);
      }
      const onWindowResize = () => tracker.resync();
      window.addEventListener("resize", onWindowResize);
      const rafId = window.requestAnimationFrame(() => tracker.resync());
      requestHotzoneResync();

      cleanupRef.current = () => {
        unsubscribe();
        observer?.disconnect();
        window.removeEventListener("resize", onWindowResize);
        window.cancelAnimationFrame(rafId);
        tracker.detach();
        trackerRef.current = null;
      };
    },
    [id, enabled]
  );

  return (
    <div
      ref={attachRef}
      onWheel={onWheel}
      className={`pointer-events-auto ${
        hoverHighlight ? "transition-colors duration-150 hover:bg-white/5" : ""
      } ${className}`}
    >
      {children}
    </div>
  );
}
