import { useCallback, useRef, type ReactNode } from "react";
import { removeHotzoneRect, upsertHotzoneRect } from "@/stores/hotzoneStore";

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
 * 统一微交互热区（Phase 3e / D-Q2 / R4）。
 *
 * 锁定态 overlay 由 Rust 做 Win32 穿透：只有注册过的 hotzone 矩形才恢复鼠标事件；
 * 而 DOM 层的 `pointer-events-none` 会向下继承，所以热区元素必须同时声明
 * `pointer-events-auto`。本组件用 **callback ref** 管理挂载生命周期：
 * - 元素晚挂载（例如坟场区先空后有牌）时也能注册/注销热区；
 * - ResizeObserver + window resize 重同步坐标；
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

  const attachRef = useCallback(
    (el: HTMLDivElement | null) => {
      cleanupRef.current?.();
      cleanupRef.current = null;
      if (!el || !enabled) {
        removeHotzoneRect(id);
        return;
      }

      const sync = () => {
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) {
          removeHotzoneRect(id);
          return;
        }
        upsertHotzoneRect(id, {
          x: rect.left,
          y: rect.top,
          width: rect.width,
          height: rect.height,
        });
      };

      sync();
      const rafId = window.requestAnimationFrame(sync);
      const observer =
        typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
      observer?.observe(el);
      window.addEventListener("resize", sync);

      cleanupRef.current = () => {
        window.cancelAnimationFrame(rafId);
        window.removeEventListener("resize", sync);
        observer?.disconnect();
        removeHotzoneRect(id);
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
