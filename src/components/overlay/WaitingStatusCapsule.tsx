import { useTranslation } from "react-i18next";
import { DraggableOverlayPanel } from "@/components/overlay/DraggableOverlayPanel";
import { Hotzone } from "@/components/overlay/Hotzone";
import { useMatchStore } from "@/stores/matchStore";

/**
 * Issue #65：大厅/进房同步期的极简状态胶囊。
 *
 * - 复用 `OverlayLayoutConfig.waitingStatus` 锚点（无新字段）；
 * - Issue #87：锁定态下胶囊本身是热区且 `alwaysDraggable`，无需 Alt+L 即可拖动并持久化；
 *   四周仍保持穿透（热区仅覆盖胶囊矩形，且内部控件不拦截拖拽起点以外的点击）。
 * - 编辑态由 `DraggableOverlayPanel` 提供拖拽（Alt+L 可校准位置）。
 */
export function WaitingStatusCapsule() {
  const { t } = useTranslation();
  const liveSnapshot = useMatchStore((s) => s.liveSnapshot);
  const dataMode = useMatchStore((s) => s.dataMode);

  if (dataMode !== "live") {
    return null;
  }
  const inMatch = liveSnapshot?.inMatch === true;
  const hasDeck = (liveSnapshot?.playerDeck.length ?? 0) > 0;
  const syncing = inMatch && !hasDeck;
  const label = syncing
    ? t("overlay.waitingStatus.syncing")
    : t("overlay.waitingStatus.ready");

  return (
    <DraggableOverlayPanel
      panelKey="waitingStatus"
      title={t("overlay.waitingStatus.title")}
      widthPx={240}
      zIndexClass="z-20"
      compactFrame
      zeroPaddingWhenLocked
      alwaysDraggable
    >
      <Hotzone
        id="waiting-status-capsule"
        hoverHighlight={false}
        className="flex h-7 max-w-[240px] items-center gap-1.5 whitespace-nowrap rounded-full frosted-panel px-3 text-[11px] font-medium text-text-secondary shadow-lg"
      >
        <span
          aria-hidden="true"
          className={`h-1.5 w-1.5 shrink-0 rounded-full ${
            syncing ? "bg-accent-trick" : "bg-emerald-400"
          }`}
        />
        <span className="truncate">{label}</span>
      </Hotzone>
    </DraggableOverlayPanel>
  );
}
