import { ClipboardCopy, Download, Layers } from "lucide-react";
import { useTranslation } from "react-i18next";

export function LimitedDeckActions({
  hasDeck,
  onShowOverlay,
  onCopy,
  onExport,
}: {
  hasDeck: boolean;
  onShowOverlay: () => void;
  onCopy: () => void;
  onExport: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap gap-1.5">
      <button
        type="button"
        disabled={!hasDeck}
        onClick={onShowOverlay}
        className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-accent-pro/40 bg-accent-pro/10 px-2 py-1 text-[10px] text-accent-pro hover:bg-accent-pro/20 disabled:opacity-40"
      >
        <Layers className="h-3 w-3" />
        {t("limited.workbench.showOverlay")}
      </button>
      <button
        type="button"
        disabled={!hasDeck}
        onClick={onCopy}
        className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-hairline bg-card-bar px-2 py-1 text-[10px] text-text-secondary hover:text-text-primary disabled:opacity-40"
      >
        <ClipboardCopy className="h-3 w-3" />
        {t("limited.workbench.copy")}
      </button>
      <button
        type="button"
        disabled={!hasDeck}
        onClick={onExport}
        className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-hairline bg-card-bar px-2 py-1 text-[10px] text-text-secondary hover:text-text-primary disabled:opacity-40"
      >
        <Download className="h-3 w-3" />
        {t("limited.workbench.export")}
      </button>
    </div>
  );
}
