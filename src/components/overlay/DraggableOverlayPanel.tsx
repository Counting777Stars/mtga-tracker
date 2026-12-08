import { useEffect, useRef, useState, type ReactNode } from "react";
import { GripHorizontal } from "lucide-react";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import type { PanelAnchor } from "@/types/tracker";

interface DraggableOverlayPanelProps {
  panelKey:
    | "playerDeck"
    | "opponent"
    | "draftBrief"
    | "waitingStatus";
  title: string;
  widthPx: number;
  zIndexClass?: string;
  compactFrame?: boolean;
  zeroPaddingWhenLocked?: boolean;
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
  onMoved,
  children,
}: DraggableOverlayPanelProps) {
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const anchor = useLayoutStore((s) => s.overlayLayout[panelKey]);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const setPanelAnchor = useLayoutStore((s) => s.setPanelAnchor);
  const persistAllLayout = useLayoutStore((s) => s.persistAllLayout);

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

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isEditMode) {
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

  return (
    <section
      style={{
        left: `${clampedX}px`,
        top: `${clampedY}px`,
        width: `${widthPx}px`,
      }}
      className={`fixed ${zIndexClass} frosted-panel shadow-2xl transition-colors duration-180 ease-hdt-ease ${
        isEditMode
          ? "pointer-events-auto rounded-xl border border-dashed border-edit-mode ring-1 ring-accent-trick/30"
          : zeroPaddingWhenLocked
            ? "pointer-events-none rounded-full"
            : "pointer-events-none rounded-xl"
      } ${!isEditMode && zeroPaddingWhenLocked ? "p-0" : compactFrame ? "p-1" : "p-2"} ${
        dragging ? "opacity-95" : "opacity-100"
      }`}
    >
      {isEditMode && (
        <div
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          className="mb-1 flex cursor-grab items-center justify-between rounded-lg border border-accent-trick/35 bg-accent-trick/10 px-2 py-1 text-[11px] font-medium text-accent-trick active:cursor-grabbing select-none"
        >
          <span className="truncate">{title}</span>
          <GripHorizontal className="h-3.5 w-3.5 shrink-0" />
        </div>
      )}
      {children}
    </section>
  );
}
