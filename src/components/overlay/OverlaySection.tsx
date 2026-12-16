import { useEffect, useState, type ReactNode } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";

import { Hotzone } from "@/components/overlay/Hotzone";
import {
  loadPanelCollapseState,
  savePanelCollapseState,
  type CollapsiblePanelKey,
} from "@/lib/panelCollapse";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";

interface OverlaySectionProps {
  panelKey: CollapsiblePanelKey;
  title: string;
  /** 标题右侧数量徽标（张数/条目数）。 */
  count?: number;
  /** 标题右侧额外徽标（如 +NEW / −N / 状态）。 */
  badges?: ReactNode;
  children: ReactNode;
  className?: string;
  bodyClassName?: string;
  /** 是否渲染顶部 hairline 分隔（默认 true，与既有面板子区一致）。 */
  borderTop?: boolean;
}

/**
 * Issue #89：悬浮窗统一可折叠子区。
 *
 * - 整条 Header 是 Hotzone，锁定态可直接点击折叠/展开；
 * - 折叠状态按 `panelCollapse` 持久化（键集见 `panelCollapse.ts`）；
 * - 视觉与 `OpponentPanel` 的「牌库信息」子区一致：标题 + 数量 + Chevron + hairline；
 * - 编辑态按钮让位给拖拽（`pointer-events-none`），避免误折叠。
 */
export function OverlaySection({
  panelKey,
  title,
  count,
  badges,
  children,
  className = "",
  bodyClassName = "",
  borderTop = true,
}: OverlaySectionProps) {
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const [collapsed, setCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage)[panelKey]
  );

  useEffect(() => {
    // 折叠会卸载正文热区，必须立刻重同步，避免 Rust 侧遗留旧坐标。
    requestHotzoneResync();
  }, [collapsed]);

  const toggleCollapsed = () => {
    if (isEditMode) {
      return;
    }
    const next = !collapsed;
    setCollapsed(next);
    savePanelCollapseState(
      panelKey,
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
  };

  return (
    <div
      className={`${borderTop ? "border-t border-hairline pt-2" : ""} ${className}`}
    >
      <Hotzone id={`overlay-section-${panelKey}`} className="px-1">
        <button
          type="button"
          aria-expanded={!collapsed}
          aria-controls={`overlay-section-body-${panelKey}`}
          onClick={toggleCollapsed}
          className={`flex w-full min-w-0 items-center justify-between gap-2 text-left ${
            isEditMode ? "pointer-events-none" : ""
          }`}
        >
          <span className="min-w-0 truncate text-[10px] font-semibold text-text-secondary">
            {title}
          </span>
          <span className="flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
            {badges}
            {typeof count === "number" && (
              <span className="rounded-full bg-white/10 px-1.5 py-0.5 text-text-secondary">
                {count}
              </span>
            )}
            {collapsed ? (
              <ChevronDown className="h-3 w-3 text-text-secondary" />
            ) : (
              <ChevronUp className="h-3 w-3 text-text-secondary" />
            )}
          </span>
        </button>
      </Hotzone>
      {!collapsed && (
        <div
          id={`overlay-section-body-${panelKey}`}
          className={`mt-1 ${bodyClassName}`}
        >
          {children}
        </div>
      )}
    </div>
  );
}
