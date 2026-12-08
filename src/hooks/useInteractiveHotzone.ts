import { useEffect, useRef } from "react";
import { removeHotzoneRect, upsertHotzoneRect } from "@/stores/hotzoneStore";

/**
 * 统一微交互热区（Phase 3d D-Q2）。
 *
 * 锁定态 overlay 由 Rust 侧做 Win32 穿透，只有注册过的 hotzone 矩形才恢复鼠标事件；
 * 而 DOM 层 `pointer-events-none` 会向下继承，所以热区元素还必须同时声明
 * `pointer-events-auto`（调用方负责）。这里把两件事绑定成一个 hook：
 * ① 通过 ResizeObserver/锚点变化同步注册/注销 Rust hotzone；
 * ② 返回 ref，交给交互元素挂载。
 */
export function useInteractiveHotzone<T extends HTMLElement = HTMLDivElement>(
  id: string,
  enabled = true
) {
  const ref = useRef<T | null>(null);

  useEffect(() => {
    if (!enabled) {
      removeHotzoneRect(id);
      return;
    }
    const el = ref.current;
    if (!el) {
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
    const rafId = window.requestAnimationFrame(sync);
    const observer =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(sync) : null;
    observer?.observe(el);
    return () => {
      window.cancelAnimationFrame(rafId);
      observer?.disconnect();
      removeHotzoneRect(id);
    };
  }, [id, enabled]);

  return ref;
}
