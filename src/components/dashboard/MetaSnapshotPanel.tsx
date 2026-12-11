import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Cloud,
  Download,
  Link2,
  RefreshCw,
  RotateCcw,
  Save,
  Zap,
} from "lucide-react";
import {
  getMetaSnapshotStatus,
  isTauriRuntime,
  normalizeAppError,
  setMetaSnapshotUrl,
  syncMetaSnapshot,
} from "@/lib/tauri";
import type { MetaSnapshotStatus } from "@/types/tracker";

type MetaQuality = "direct" | "proxy" | "none" | "unknown";

/** `quality` 正常为 direct/proxy/none；空串（旧数据兜底）按 none 处理。 */
function normalizeQuality(value: string): MetaQuality {
  const normalized = value.trim().toLowerCase();
  if (normalized === "direct" || normalized === "proxy") {
    return normalized;
  }
  if (normalized === "none" || normalized === "") {
    return "none";
  }
  return "unknown";
}

const QUALITY_BADGE_CLASS: Record<MetaQuality, string> = {
  direct: "bg-emerald-400/15 text-emerald-300",
  proxy: "bg-amber-400/15 text-amber-300",
  none: "bg-white/10 text-text-secondary",
  unknown: "bg-white/10 text-text-secondary",
};

const COLUMN_WIDTHS = ["13%", "11%", "9%", "18%", "18%", "9%", "22%"];

/** Rust 契约统一 epoch 秒（`checkedAt`/`generatedAt`/`fetchedAt`）；null 显示「—」。 */
function formatLocalTime(timestamp: number | null): string {
  if (timestamp === null || timestamp <= 0) {
    return "—";
  }
  const date = new Date(timestamp * 1000);
  if (Number.isNaN(date.getTime())) {
    return "—";
  }
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours()
  )}:${pad(date.getMinutes())}`;
}

/**
 * Phase 4B-1：构筑 Meta 静态快照状态面板（DevTools 第六个 Tab）。
 *
 * 数据源为 MTGTop8 的离线聚合静态快照（ADR-004 4B-1 修订），默认经
 * jsDelivr `meta-data` 分支分发，自定义 manifest URL 与本地 stale 缓存兜底。
 * 本面板只做只读观察 + 显式触发同步 + 自定义快照 URL 兜底，不进入对局内高频链路。
 */
export function MetaSnapshotPanel() {
  const { t } = useTranslation();
  const tauriAvailable = isTauriRuntime();

  const [status, setStatus] = useState<MetaSnapshotStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [urlBusy, setUrlBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [syncErrors, setSyncErrors] = useState<string[]>([]);
  const [urlInput, setUrlInput] = useState("");

  const loadStatus = useCallback(async (): Promise<MetaSnapshotStatus | null> => {
    if (!isTauriRuntime()) {
      setStatus(null);
      return null;
    }
    try {
      const next = await getMetaSnapshotStatus();
      setStatus(next);
      if (next) {
        setUrlInput(next.customUrl ?? "");
      }
      return next;
    } catch (loadError) {
      setError(
        t("devtools.meta.loadError", {
          message: normalizeAppError(loadError).message,
        })
      );
      return null;
    }
  }, [t]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  // 后端同步（含启动静默检查）进行中时轮询一次状态，完成即自动恢复按钮。
  useEffect(() => {
    if (!status?.inFlight) {
      return;
    }
    const timer = window.setTimeout(() => {
      void loadStatus();
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [status, loadStatus]);

  const inFlight = status?.inFlight === true;
  const actionsDisabled = !tauriAvailable || busy || urlBusy || inFlight;
  const ttlDays =
    status && status.ttlSeconds > 0
      ? Math.max(1, Math.round(status.ttlSeconds / 86_400))
      : null;
  const formats = status?.formats ?? [];

  const handleRefresh = async () => {
    if (!tauriAvailable) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    setSyncErrors([]);
    try {
      await loadStatus();
    } finally {
      setBusy(false);
    }
  };

  const handleSync = async (force: boolean) => {
    if (!tauriAvailable) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    setSyncErrors([]);
    try {
      const result = await syncMetaSnapshot(force ? true : undefined);
      if (result) {
        setNotice(
          result.skipped
            ? t("devtools.meta.skipped")
            : t("devtools.meta.synced", { formats: result.synced.length })
        );
        setSyncErrors(result.errors);
      }
      await loadStatus();
    } catch (syncError) {
      setError(
        t("devtools.meta.syncError", {
          message: normalizeAppError(syncError).message,
        })
      );
    } finally {
      setBusy(false);
    }
  };

  const handleSaveUrl = async (reset: boolean) => {
    if (!tauriAvailable) {
      return;
    }
    const nextUrl = reset ? null : urlInput.trim() || null;
    setUrlBusy(true);
    setError(null);
    setNotice(null);
    setSyncErrors([]);
    try {
      const next = await setMetaSnapshotUrl(nextUrl);
      // 保存后直接用后端返回状态刷新展示，保证 customUrl 与缓存状态同源。
      if (next) {
        setStatus(next);
        setUrlInput(next.customUrl ?? "");
      } else {
        setUrlInput(nextUrl ?? "");
      }
      setNotice(
        nextUrl ? t("devtools.meta.urlSaved") : t("devtools.meta.urlReset")
      );
    } catch (saveError) {
      setError(
        t("devtools.meta.saveUrlError", {
          message: normalizeAppError(saveError).message,
        })
      );
    } finally {
      setUrlBusy(false);
    }
  };

  return (
    <section className="space-y-3 rounded-xl border border-hairline bg-card-bar/40 p-3">
      <div>
        <div className="flex items-center gap-2">
          <Cloud className="h-4 w-4 text-accent-pro" />
          <h3 className="text-xs font-semibold text-text-primary">
            {t("devtools.meta.title")}
          </h3>
        </div>
        <p className="mt-0.5 text-[11px] leading-relaxed text-text-secondary">
          {t("devtools.meta.desc")}
        </p>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          disabled={actionsDisabled}
          onClick={() => void handleRefresh()}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
        >
          <RefreshCw className={`h-3 w-3 ${busy ? "animate-spin" : ""}`} />
          {t("devtools.meta.refresh")}
        </button>
        <button
          type="button"
          disabled={actionsDisabled}
          onClick={() => void handleSync(false)}
          className="inline-flex items-center gap-1 rounded-lg border border-accent-trick/60 bg-accent-trick/10 px-2.5 py-1 text-[11px] text-text-primary hover:bg-accent-trick/20 disabled:opacity-50"
        >
          <Download className="h-3 w-3" />
          {t("devtools.meta.sync")}
        </button>
        <button
          type="button"
          disabled={actionsDisabled}
          onClick={() => void handleSync(true)}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
        >
          <Zap className="h-3 w-3" />
          {t("devtools.meta.force")}
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-2 text-[10px] text-text-secondary">
        {inFlight && (
          <span className="rounded-full bg-amber-400/15 px-2 py-0.5 text-amber-300">
            {t("devtools.meta.inFlight")}
          </span>
        )}
        {!tauriAvailable && (
          <span className="rounded-full bg-white/10 px-2 py-0.5 text-text-secondary">
            {t("devtools.meta.unavailable")}
          </span>
        )}
        {status && (
          <span>
            {t("devtools.meta.checkedAt", {
              time: formatLocalTime(status.checkedAt),
            })}
          </span>
        )}
        {ttlDays !== null && <span>{t("devtools.meta.ttl", { days: ttlDays })}</span>}
      </div>

      {formats.length > 0 ? (
        <div className="overflow-x-auto rounded-lg border border-hairline bg-black/20 p-2">
          <table className="w-full min-w-[720px] table-fixed border-collapse text-left text-[10px]">
            <colgroup>
              {COLUMN_WIDTHS.map((width, index) => (
                <col key={index} style={{ width }} />
              ))}
            </colgroup>
            <thead>
              <tr className="text-text-secondary">
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.format")}
                </th>
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.quality")}
                </th>
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.state")}
                </th>
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.generated")}
                </th>
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.fetched")}
                </th>
                <th className="px-2 pb-1.5 text-right font-medium">
                  {t("devtools.meta.columns.sampleSize")}
                </th>
                <th className="px-2 pb-1.5 font-medium">
                  {t("devtools.meta.columns.sourceUrl")}
                </th>
              </tr>
            </thead>
            <tbody>
              {formats.map((format) => {
                const quality = normalizeQuality(format.quality);
                const hasData = quality === "direct" || quality === "proxy";
                const stateLabel = !hasData
                  ? t("devtools.meta.state.empty")
                  : format.stale
                    ? t("devtools.meta.state.stale")
                    : t("devtools.meta.state.fresh");
                const stateClass = !hasData
                  ? "bg-white/10 text-text-secondary"
                  : format.stale
                    ? "bg-amber-400/15 text-amber-300"
                    : "bg-emerald-400/15 text-emerald-300";
                return (
                  <tr
                    key={format.format}
                    className="border-t border-hairline/60 text-text-secondary"
                  >
                    <td className="truncate px-2 py-1.5 font-medium text-text-primary">
                      {t(`devtools.meta.formats.${format.format}`, {
                        defaultValue: format.format,
                      })}
                    </td>
                    <td className="px-2 py-1.5">
                      <span
                        className={`inline-block rounded-full px-1.5 py-0.5 ${QUALITY_BADGE_CLASS[quality]}`}
                      >
                        {t(`devtools.meta.quality.${quality}`)}
                      </span>
                    </td>
                    <td className="px-2 py-1.5">
                      <span
                        className={`inline-block rounded-full px-1.5 py-0.5 ${stateClass}`}
                      >
                        {stateLabel}
                      </span>
                    </td>
                    <td className="truncate px-2 py-1.5 tabular-nums">
                      {formatLocalTime(format.generatedAt)}
                    </td>
                    <td className="truncate px-2 py-1.5 tabular-nums">
                      {formatLocalTime(format.fetchedAt)}
                    </td>
                    <td className="px-2 py-1.5 text-right tabular-nums">
                      {format.sampleSize}
                    </td>
                    <td className="px-2 py-1.5">
                      {format.sourceUrl ? (
                        <span
                          className="block truncate text-text-secondary"
                          title={format.sourceUrl}
                        >
                          {format.sourceUrl}
                        </span>
                      ) : (
                        "—"
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      ) : (
        <p className="rounded-lg border border-dashed border-hairline bg-card-bar/40 px-3 py-2 text-[10px] leading-relaxed text-text-secondary/80">
          {t("devtools.meta.empty")}
        </p>
      )}

      <div className="space-y-2 rounded-lg border border-hairline bg-card-bar/40 p-3">
        <span className="flex items-center gap-1.5 text-[11px] font-medium text-text-secondary">
          <Link2 className="h-3 w-3 text-accent-trick" />
          {t("devtools.meta.customUrl")}
        </span>
        <div className="flex flex-wrap items-center gap-1.5">
          <input
            value={urlInput}
            onChange={(event) => setUrlInput(event.target.value)}
            disabled={!tauriAvailable || busy || urlBusy}
            spellCheck={false}
            aria-label={t("devtools.meta.customUrl")}
            placeholder={t("devtools.meta.customUrlPlaceholder")}
            className="min-w-[220px] flex-1 rounded-lg border border-hairline bg-black/30 px-2 py-1 text-[11px] text-text-primary outline-none focus:border-accent-trick/60 disabled:opacity-50"
          />
          <button
            type="button"
            disabled={actionsDisabled}
            onClick={() => void handleSaveUrl(false)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
          >
            <Save className="h-3 w-3" />
            {t("devtools.meta.saveUrl")}
          </button>
          <button
            type="button"
            disabled={actionsDisabled}
            onClick={() => void handleSaveUrl(true)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
          >
            <RotateCcw className="h-3 w-3" />
            {t("devtools.meta.resetUrl")}
          </button>
        </div>
        <p className="text-[10px] leading-relaxed text-text-secondary/80">
          {t("devtools.meta.hint")}
        </p>
      </div>

      {status?.lastError && (
        <p className="break-words text-[10px] leading-relaxed text-amber-300/90">
          {t("devtools.meta.lastError", { message: status.lastError })}
        </p>
      )}
      {syncErrors.length > 0 && (
        <p className="break-words text-[10px] leading-relaxed text-red-300/90">
          {t("devtools.meta.syncErrors", {
            count: syncErrors.length,
            errors: syncErrors.join("; "),
          })}
        </p>
      )}
      {error && (
        <p className="break-words text-[10px] leading-relaxed text-red-300/90">
          {error}
        </p>
      )}
      {notice && (
        <p className="text-[10px] leading-relaxed text-emerald-300/90">
          {notice}
        </p>
      )}
    </section>
  );
}
