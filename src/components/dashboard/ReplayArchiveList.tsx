import { useTranslation } from "react-i18next";
import { Play, Trash2 } from "lucide-react";

import type {
  ReplayArchiveEntry,
  ReplayArchiveOverview,
  ReplayImportOverview,
} from "@/types/tracker";

export function formatArchiveBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(0)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatArchiveTime(millis: number): string {
  if (!millis) {
    return "—";
  }
  const date = new Date(millis);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate()
  )} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function replayResultText(
  t: (key: string) => string,
  result: string
): string {
  if (result === "win") {
    return t("devtools.replay.resultWin");
  }
  if (result === "loss") {
    return t("devtools.replay.resultLoss");
  }
  if (result === "draw") {
    return t("devtools.replay.resultDraw");
  }
  return t("devtools.replay.resultUnknown");
}

interface ReplayArchiveListProps {
  overview: ReplayArchiveOverview | null;
  importInfo: ReplayImportOverview | null;
  pageEntries: ReplayArchiveEntry[];
  totalEntries: number;
  currentPage: number;
  pageCount: number;
  onPageChange: (page: number) => void;
  onStartArchive: (fileName: string) => void;
  onDeleteEntry: (fileName: string) => void;
  onChooseLog: () => void;
  onStartImport: (matchIndex: number) => void;
}

/** 调试台回放 Tab：归档列表（分页）+ 外部日志导入（Issue #87 拆出控制行数）。 */
export function ReplayArchiveList({
  overview,
  importInfo,
  pageEntries,
  totalEntries,
  currentPage,
  pageCount,
  onPageChange,
  onStartArchive,
  onDeleteEntry,
  onChooseLog,
  onStartImport,
}: ReplayArchiveListProps) {
  const { t } = useTranslation();
  const resultText = (result: string) => replayResultText(t, result);

  return (
    <section className="rounded-xl border border-hairline bg-surface/70 p-4">
      <h4 className="text-xs font-semibold text-text-primary">
        {t("devtools.replay.archive")}
      </h4>
      {!overview || overview.entries.length === 0 ? (
        <p className="mt-2 text-[11px] text-text-secondary">
          {t("devtools.replay.empty")}
        </p>
      ) : (
        <div className="mt-2 divide-y divide-hairline overflow-hidden rounded-lg border border-hairline">
          {pageEntries.map((entry) => (
            <div
              key={entry.fileName}
              className="flex flex-wrap items-center gap-2 px-2 py-1.5 text-[11px] text-text-secondary"
            >
              <span className="min-w-0 flex-1 truncate text-text-primary">
                {entry.eventName} · {resultText(entry.result)} · T{entry.turns}
              </span>
              <span className="tabular-nums">
                {formatArchiveBytes(entry.bytes)}
              </span>
              <span className="tabular-nums">
                {formatArchiveTime(entry.createdAt)}
              </span>
              <button
                type="button"
                onClick={() => onStartArchive(entry.fileName)}
                className="inline-flex items-center gap-1 rounded border border-accent-trick/40 bg-accent-trick/10 px-2 py-0.5 text-accent-trick"
              >
                <Play className="h-3 w-3" />
                {t("devtools.replay.start")}
              </button>
              <button
                type="button"
                aria-label={t("devtools.replay.delete")}
                onClick={() => onDeleteEntry(entry.fileName)}
                className="rounded border border-hairline p-0.5 hover:text-threat-A"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            </div>
          ))}
        </div>
      )}

      {totalEntries > 0 && (
        <div className="mt-2 flex flex-wrap items-center gap-2 text-[11px] text-text-secondary">
          <span className="tabular-nums">
            {t("devtools.replay.pageInfo", {
              page: currentPage,
              pages: pageCount,
              count: totalEntries,
            })}
          </span>
          {pageCount > 1 && (
            <>
              <button
                type="button"
                disabled={currentPage <= 1}
                onClick={() => onPageChange(Math.max(1, currentPage - 1))}
                className="rounded border border-hairline px-2 py-0.5 hover:text-text-primary disabled:opacity-40"
              >
                {t("devtools.replay.prevPage")}
              </button>
              <button
                type="button"
                disabled={currentPage >= pageCount}
                onClick={() => onPageChange(Math.min(pageCount, currentPage + 1))}
                className="rounded border border-hairline px-2 py-0.5 hover:text-text-primary disabled:opacity-40"
              >
                {t("devtools.replay.nextPage")}
              </button>
            </>
          )}
        </div>
      )}

      <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-hairline pt-3">
        <button
          type="button"
          onClick={onChooseLog}
          className="rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          {t("devtools.replay.import")}
        </button>
        {importInfo && importInfo.matches.length === 0 && (
          <span className="text-[11px] text-threat-A">
            {t("devtools.replay.noMatches")}
          </span>
        )}
        {importInfo?.matches.map((match) => (
          <span
            key={`${importInfo.source}-${match.index}`}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar/50 px-2 py-1 text-[11px] text-text-secondary"
          >
            #{match.index + 1} {match.eventName} · {resultText(match.result)} ·
            T{match.turns}
            <button
              type="button"
              onClick={() => onStartImport(match.index)}
              className="inline-flex items-center gap-1 rounded border border-accent-trick/40 bg-accent-trick/10 px-1.5 py-0.5 text-accent-trick"
            >
              <Play className="h-3 w-3" />
              {t("devtools.replay.start")}
            </button>
          </span>
        ))}
      </div>
    </section>
  );
}
