import { useTranslation } from "react-i18next";
import { DraggableOverlayPanel } from "@/components/overlay/DraggableOverlayPanel";
import { useMatchStore } from "@/stores/matchStore";

/**
 * Issue #65：大厅/进房同步期的极简状态胶囊。
 *
 * - 复用 `OverlayLayoutConfig.waitingStatus` 锚点（无新字段）；
 * - 锁定态整体 `pointer-events-none`（纯穿透零热区），不会遮挡 MTGA 顶部导航；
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
    >
      <div
        className="pointer-events-none flex h-7 max-w-[240px] items-center gap-1.5 whitespace-nowrap rounded-full frosted-panel px-3 text-[11px] font-medium text-text-secondary shadow-lg"
      >
        <span
          aria-hidden="true"
          className={`h-1.5 w-1.5 shrink-0 rounded-full ${
            syncing ? "bg-accent-trick" : "bg-emerald-400"
          }`}
        />
        <span className="truncate">{label}</span>
      </div>
    </DraggableOverlayPanel>
  );
}
