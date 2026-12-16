import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FolderOpen, FolderSearch, RotateCcw } from "lucide-react";
import {
  getExportDir,
  isTauriRuntime,
  openExportDir,
  setExportDir,
} from "@/lib/tauri";
import type { ExportDirInfo } from "@/types/tracker";

/** Issue #31：设置页「导出与文件」分区（默认/自定义导出目录 + 打开文件夹）。 */
export function ExportSettingsSection() {
  const { t } = useTranslation();
  const [info, setInfo] = useState<ExportDirInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const next = await getExportDir();
      setInfo(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const applyDir = async (dir: string | null) => {
    setBusy(true);
    setError(null);
    try {
      const next = await setExportDir(dir);
      setInfo(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleChoose = async () => {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: t("settings.export.chooseTitle"),
      });
      if (typeof picked === "string" && picked.length > 0) {
        await applyDir(picked);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleOpen = async () => {
    try {
      await openExportDir();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <section className="rounded-xl border border-hairline bg-surface/70 p-4">
      <h3 className="mb-1 text-sm font-semibold text-text-primary">
        {t("settings.export.title")}
      </h3>
      <p className="mb-3 text-xs text-text-secondary">
        {t("settings.export.desc")}
      </p>

      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-hairline bg-card-bar/50 px-3 py-2">
        <span
          className={`rounded px-1.5 py-0.5 text-[10px] ${
            info?.isCustom
              ? "bg-accent-pro/15 text-accent-pro"
              : "bg-accent-trick/15 text-accent-trick"
          }`}
        >
          {info?.isCustom
            ? t("settings.export.custom")
            : t("settings.export.default")}
        </span>
        <code className="min-w-0 flex-1 truncate font-mono text-[11px] text-text-primary">
          {info?.path ?? t("settings.export.loading")}
        </code>
      </div>

      <div className="mt-2 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => void handleChoose()}
          disabled={busy || !isTauriRuntime()}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1.5 text-[11px] text-text-primary hover:border-white/20 disabled:opacity-50"
        >
          <FolderSearch className="h-3.5 w-3.5 text-accent-trick" />
          {t("settings.export.choose")}
        </button>
        <button
          type="button"
          onClick={() => void handleOpen()}
          disabled={!isTauriRuntime()}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1.5 text-[11px] text-text-primary hover:border-white/20 disabled:opacity-50"
        >
          <FolderOpen className="h-3.5 w-3.5 text-accent-trick" />
          {t("settings.export.open")}
        </button>
        {info?.isCustom && (
          <button
            type="button"
            onClick={() => void applyDir(null)}
            disabled={busy}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1.5 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            {t("settings.export.reset")}
          </button>
        )}
      </div>

      {error && (
        <p className="mt-2 rounded-lg border border-threat-S/30 bg-threat-S/10 px-2 py-1 text-[11px] text-threat-S">
          {t("settings.export.error")}: {error}
        </p>
      )}
    </section>
  );
}

export default ExportSettingsSection;
