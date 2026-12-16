import { useEffect, useRef, useState, type ReactNode } from "react";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import type { PanelAnchor } from "@/types/tracker";

interface DraggableOverlayPanelProps {
  panelKey:
    | "playerDeck"
    | "opponent"
    | "draftBrief"
    | "waitingStatus"
    | "limitedDeck";
  title: string;
  widthPx: number;
  zIndexClass?: string;
  compactFrame?: boolean;
  zeroPaddingWhenLocked?: boolean;
  /**
   * Issue #87：锁定态也允许直接拖动（默认 false，保持主面板锁定态防误触）。
   * 用于回放胶囊/等待状态条等小面板，避免必须按 Alt+L 进编辑模式才能挪位置。
   */
  alwaysDraggable?: boolean;
  onMoved?: () => void;
  children: ReactNode;
}

export function DraggableOverlayPanel({
  panelKey,
  title,
  widthPx,
  zIndexClass = "z-10",
  compactFrame = false,
  zeroPaddingWhenLocked = false,
  alwaysDraggable = false,
  onMoved,
  children,
}: DraggableOverlayPanelProps) {
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const anchor = useLayoutStore((s) => s.overlayLayout[panelKey]);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const setPanelAnchor = useLayoutStore((s) => s.setPanelAnchor);
  const persistAllLayout = useLayoutStore((s) => s.persistAllLayout);

  const sectionRef = useRef<HTMLElement | null>(null);
  const dragOriginRef = useRef<{
    startX: number;
    startY: number;
    anchor: PanelAnchor;
  } | null>(null);
  const [dragging, setDragging] = useState(false);

  const clampedX = Math.max(
    8,
    Math.min((gameRect.width || 1280) - widthPx - 8, anchor.x)
  );
  const clampedY = Math.max(
    8,
    Math.min((gameRect.height || 720) - 44, anchor.y)
  );

  // Batch 1：面板用 CSS left/top 定位，位置变化不会触发子 <Hotzone> 的 ResizeObserver；
  // 这里统一在下一帧请求全量坐标重同步，避免拖拽/布局水合后 Rust 热区停在旧位置。
  useEffect(() => {
    const rafId = window.requestAnimationFrame(() => requestHotzoneResync());
    return () => window.cancelAnimationFrame(rafId);
  }, [clampedX, clampedY, widthPx, isEditMode]);

  useEffect(() => {
    const section = sectionRef.current;
    if (!section) return;
    const resizeObs =
      typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(() => requestHotzoneResync())
        : null;
    resizeObs?.observe(section);
    const mutationObs =
      typeof MutationObserver !== "undefined"
        ? new MutationObserver(() => requestHotzoneResync())
        : null;
    mutationObs?.observe(section, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    return () => {
      resizeObs?.disconnect();
      mutationObs?.disconnect();
    };
  }, [panelKey]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((!isEditMode && !alwaysDraggable) || e.button !== 0) {
      return;
    }
    const target = e.target as HTMLElement | null;
    // 编辑态整面板可拖，但交互控件（筛选按钮/滚动条等）仍保持点击语义。
    if (
      target?.closest(
        "button, a, input, select, textarea, [data-no-drag]"
      )
    ) {
      return;
    }
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragOriginRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      anchor: { x: clampedX, y: clampedY },
    };
    setDragging(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const origin = dragOriginRef.current;
    if (!origin) {
      return;
    }
    const dx = e.clientX - origin.startX;
    const dy = e.clientY - origin.startY;
    const nextX = Math.max(
      8,
      Math.min((gameRect.width || 1280) - widthPx - 8, origin.anchor.x + dx)
    );
    const nextY = Math.max(
      8,
      Math.min((gameRect.height || 720) - 44, origin.anchor.y + dy)
    );
    setPanelAnchor(panelKey, { x: Math.round(nextX), y: Math.round(nextY) });
    onMoved?.();
  };

  const handlePointerUp = () => {
    if (!dragOriginRef.current) {
      return;
    }
    dragOriginRef.current = null;
    setDragging(false);
    onMoved?.();
    void persistAllLayout();
  };

  // #49 a11y：编辑态支持方向键微调（Shift 加速），复用与拖拽相同的锚点/持久化路径。
  const handleKeyDown = (e: React.KeyboardEvent<HTMLElement>) => {
    if (!isEditMode) {
      return;
    }
    const step = e.shiftKey ? 10 : 1;
    const delta: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const move = delta[e.key];
    if (!move) {
      return;
    }
    e.preventDefault();
    const nextX = Math.max(
      8,
      Math.min((gameRect.width || 1280) - widthPx - 8, clampedX + move[0])
    );
    const nextY = Math.max(
      8,
      Math.min((gameRect.height || 720) - 44, clampedY + move[1])
    );
    setPanelAnchor(panelKey, {
      x: Math.round(nextX),
      y: Math.round(nextY),
    });
    onMoved?.();
    void persistAllLayout();
  };

  return (
    <section
      ref={sectionRef}
      data-overlay-panel={panelKey}
      role="group"
      aria-label={title}
      tabIndex={isEditMode ? 0 : -1}
      onKeyDown={handleKeyDown}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      onLostPointerCapture={handlePointerUp}
      style={{
        left: `${clampedX}px`,
        top: `${clampedY}px`,
        width: `${widthPx}px`,
      }}
      className={`fixed ${zIndexClass} frosted-panel shadow-2xl transition-colors duration-180 ease-hdt-ease ${
        isEditMode
          ? "pointer-events-auto cursor-grab rounded-xl border border-dashed border-edit-mode ring-1 ring-accent-trick/30 select-none active:cursor-grabbing"
          : alwaysDraggable
            ? `pointer-events-auto cursor-grab select-none active:cursor-grabbing ${
                zeroPaddingWhenLocked ? "rounded-full" : "rounded-xl"
              }`
            : zeroPaddingWhenLocked
              ? "pointer-events-none rounded-full"
              : "pointer-events-none rounded-xl"
      } ${!isEditMode && zeroPaddingWhenLocked ? "p-0" : compactFrame ? "p-1" : "p-2"} ${
        dragging ? "opacity-95" : "opacity-100"
      }`}
    >
      {children}
    </section>
  );
}
