import { useState } from "react";
import { Database, Image as ImageIcon, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { StatTile } from "@/components/dashboard/StatTile";
import {
  getDbStats,
  normalizeAppError,
  syncLocalAndMtgch,
} from "@/lib/tauri";
import { useMatchStore } from "@/stores/matchStore";
import type { AppError, DbStats, SyncSummary } from "@/types/tracker";

export interface SyncPanelProps {
  dbStats: DbStats | null;
  onDbStatsChange: (stats: DbStats) => void;
  onErrorStateChange: (error: AppError | null) => void;
}

export function SyncPanel({
  dbStats,
  onDbStatsChange,
  onErrorStateChange,
}: SyncPanelProps) {
  const { t } = useTranslation();

  const [setCodeInput, setSetCodeInput] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [syncSummary, setSyncSummary] = useState<SyncSummary | null>(null);
  const [retryingImages, setRetryingImages] = useState(false);
  const [retriedImages, setRetriedImages] = useState<number | null>(null);

  const handleSync = async () => {
    setSyncing(true);
    onErrorStateChange(null);
    try {
      const summary = await syncLocalAndMtgch(setCodeInput);
      setSyncSummary(summary);
      const stats = await getDbStats();
      onDbStatsChange(stats);
    } catch (err) {
      onErrorStateChange(normalizeAppError(err));
    } finally {
      setSyncing(false);
    }
  };

  const handleRetryImages = async () => {
    setRetryingImages(true);
    onErrorStateChange(null);
    try {
      const count = await useMatchStore.getState().retryMissingImages();
      setRetriedImages(count);
    } catch (err) {
      onErrorStateChange(normalizeAppError(err));
    } finally {
      setRetryingImages(false);
    }
  };

  return (
    <section className="rounded-xl border border-hairline bg-surface p-4 space-y-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Database className="h-4 w-4 text-accent-pro" />
          <h2 className="text-sm font-semibold">{t("sync.title")}</h2>
        </div>
        {dbStats && (
          <span className="rounded-full border border-hairline bg-card-bar px-2.5 py-0.5 text-xs tabular-nums text-text-secondary">
            {t("sync.schemaVersion")} v{dbStats.schemaVersion}
          </span>
        )}
      </div>

      {dbStats && (
        <div className="grid grid-cols-3 gap-3">
          <StatTile label={t("sync.setsCount")} value={dbStats.setsCount} />
          <StatTile
            label={t("sync.cardsCount")}
            value={dbStats.cardsCount}
          />
          <StatTile
            label={t("sync.altMappings")}
            value={dbStats.altMappingsCount}
          />
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2 pt-1">
        <input
          type="text"
          value={setCodeInput}
          onChange={(e) => setSetCodeInput(e.target.value)}
          placeholder={t("sync.setPlaceholder")}
          className="flex-1 min-w-[180px] rounded-lg border border-hairline bg-card-bar px-3 py-2 text-xs text-text-primary placeholder:text-text-secondary focus:border-accent-trick focus:outline-none"
        />
        <button
          type="button"
          disabled={syncing}
          onClick={() => void handleSync()}
          className="flex items-center gap-2 rounded-lg bg-accent-pro px-4 py-2 text-xs font-semibold text-black transition duration-180 ease-hdt-ease hover:brightness-110 disabled:opacity-50"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
          />
          <span>{syncing ? t("sync.syncing") : t("sync.runSync")}</span>
        </button>
        <button
          type="button"
          disabled={retryingImages}
          onClick={() => void handleRetryImages()}
          title={t("sync.retryImages")}
          className="flex items-center gap-2 rounded-lg border border-hairline bg-card-bar px-3 py-2 text-xs font-medium text-text-secondary transition-colors hover:text-text-primary disabled:opacity-50"
        >
          <ImageIcon className="h-3.5 w-3.5" />
          <span>
            {retryingImages ? t("sync.retryingImages") : t("sync.retryImages")}
          </span>
        </button>
      </div>

      {retriedImages !== null && (
        <p className="text-xs text-text-secondary tabular-nums">
          {retriedImages > 0
            ? t("sync.retryImagesDone", { count: retriedImages })
            : t("sync.retryImagesNone")}
        </p>
      )}

      {syncSummary && (
        <div className="rounded-lg border border-accent-picked/30 bg-accent-picked/10 p-3 text-xs text-text-primary tabular-nums space-y-1">
          <div>
            Sets: {syncSummary.setsSynced} · Local .mtga:{" "}
            {syncSummary.localCardsLoaded} · Alt:{" "}
            {syncSummary.altMappingsLoaded} · mtgch:{" "}
            {syncSummary.mtgchCardsSynced}
          </div>
          {syncSummary.warnings.length > 0 && (
            <div className="text-threat-A">
              {syncSummary.warnings
                .map((w) => {
                  const msg = t(`warnings.${w.code}`, {
                    defaultValue: t("warnings.UNKNOWN"),
                  });
                  return w.target ? `${msg} (${w.target})` : msg;
                })
                .join(" · ")}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
