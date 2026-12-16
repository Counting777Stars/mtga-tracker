import { useTranslation } from "react-i18next";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

/**
 * Phase 3d D-Q4④：编辑态且无对局时，给主面板画一个可拖的虚线占位骨架，
 * 让用户不开游戏也能先拖好位置/宽度，避免"等待条孤零零一个、面板位置无从下手"。
 */
export function EditPlaceholderPanel({
  panelKey,
  title,
  widthPx,
  heightPx,
}: {
  panelKey: "playerDeck" | "opponent";
  title: string;
  widthPx: number;
  heightPx: number;
}) {
  const { t } = useTranslation();

  return (
    <DraggableOverlayPanel
      panelKey={panelKey}
      title={t(title)}
      widthPx={widthPx}
      zIndexClass="z-10"
    >
      <div
        className="flex items-center justify-center rounded-lg border border-dashed border-edit-mode/60 bg-black/20 text-[10px] text-text-secondary"
        style={{ height: heightPx }}
      >
        {t(title)}
      </div>
    </DraggableOverlayPanel>
  );
}
