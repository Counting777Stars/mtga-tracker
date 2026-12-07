import { useTranslation } from "react-i18next";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

/**
 * 「等待 MTGA 对局开始」迷你状态条（ruling D7/Q6）。
 *
 * 锁定态纯展示、完全穿透；编辑态（Alt+L）显示拖拽把手，位置持久化在 overlay_layout_config。
 */
export function WaitingStatusBar() {
  const { t } = useTranslation();

  return (
    <DraggableOverlayPanel
      panelKey="waitingStatus"
      title={t("overlay.waitingForMatch")}
      widthPx={220}
      zIndexClass="z-30"
      compactFrame
      zeroPaddingWhenLocked
    >
      <div className="flex items-center gap-2 rounded-full px-3 py-1 text-xs text-text-secondary">
        <span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-accent-trick" />
        <span className="truncate">{t("overlay.waitingForMatch")}</span>
      </div>
    </DraggableOverlayPanel>
  );
}
