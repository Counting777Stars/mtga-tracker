import { useTranslation } from "react-i18next";
import {
  ChevronLeft,
  ChevronRight,
  Clock,
  FolderOpen,
  Pause,
  Play,
  RefreshCw,
  Settings2,
  SkipBack,
  SkipForward,
  Square,
  Trash2,
} from "lucide-react";

import { isTauriRuntime } from "@/lib/tauri";
import { useReplayPanel } from "@/lib/useReplayPanel";

interface ReplayPanelProps {
  onEnsureOverlayOpen: () => void | Promise<void>;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(0)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatTime(millis: number): string {
  if (!millis) {
    return "—";
  }
  const date = new Date(millis);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate()
  )} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Issue #82 PR 82-2：调试台「历史回放」Tab（状态/副作用见 `useReplayPanel`）。 */
export function ReplayPanel({ onEnsureOverlayOpen }: ReplayPanelProps) {
  const { t } = useTranslation();
  const model = useReplayPanel(onEnsureOverlayOpen);
  const {
    overview,
    settings,
    importInfo,
    control,
    frame,
    settingsOpen,
    loading,
    notice,
    error,
    frameTotal,
    frameIndex,
    playing,
    syncOverlay,
    handDelta,
  } = model;

  if (!isTauriRuntime()) {
    return (
      <section className="rounded-xl border border-hairline bg-surface/70 p-4 text-xs text-text-secondary">
        {t("devtools.replay.archiveOnly")}
      </section>
    );
  }

  const resultText = (result: string) =>
    result === "win"
      ? t("devtools.replay.resultWin")
      : result === "loss"
        ? t("devtools.replay.resultLoss")
        : result === "draw"
          ? t("devtools.replay.resultDraw")
          : t("devtools.replay.resultUnknown");

  const currentIndex = frameIndex;

  return (
    <div className="space-y-4">
      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
              <Clock className="h-4 w-4 text-accent-trick" />
              {t("devtools.replay.title")}
            </h3>
            <p className="mt-1 text-[11px] text-text-secondary">
              {t("devtools.replay.hint")}
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void model.refresh()}
              className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
            >
              <RefreshCw className="h-3 w-3" />
              {t("devtools.replay.refresh")}
            </button>
            <button
              type="button"
              onClick={() => void model.openDir()}
              className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
            >
              <FolderOpen className="h-3 w-3" />
              {t("devtools.replay.openDir")}
            </button>
            <button
              type="button"
              onClick={() => model.setSettingsOpen(!settingsOpen)}
              className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
            >
              <Settings2 className="h-3 w-3" />
              {t("devtools.replay.settings")}
            </button>
          </div>
        </div>

        {error && <p className="mt-2 text-xs text-threat-A">{error}</p>}
        {notice && <p className="mt-2 text-xs text-accent-picked">{notice}</p>}

        {settingsOpen && settings && (
          <div className="mt-3 space-y-2 rounded-lg border border-hairline bg-card-bar/40 p-3 text-[11px]">
            <label className="flex items-center gap-2 text-text-secondary">
              <input
                type="checkbox"
                checked={settings.autoArchive}
                onChange={(event) =>
                  model.setSettings({
                    ...settings,
                    autoArchive: event.target.checked,
                  })
                }
              />
              {t("devtools.replay.autoArchive")}
            </label>
            <div className="flex flex-wrap items-center gap-2 text-text-secondary">
              <span>{t("devtools.replay.archiveDir")}:</span>
              <code className="max-w-[280px] truncate rounded bg-black/30 px-1.5 py-0.5">
                {settings.archiveDir ?? overview?.dir ?? "—"}
              </code>
              <button
                type="button"
                onClick={() => void model.chooseArchiveDir()}
                className="rounded border border-hairline px-2 py-0.5 hover:text-text-primary"
              >
                {t("devtools.replay.chooseDir")}
              </button>
              <button
                type="button"
                onClick={() => void model.useDefaultDir()}
                className="rounded border border-hairline px-2 py-0.5 hover:text-text-primary"
              >
                {t("devtools.replay.useDefault")}
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-3 text-text-secondary">
              <label className="flex items-center gap-1">
                {t("devtools.replay.maxMatches")}
                <input
                  type="number"
                  min={1}
                  value={settings.maxMatches}
                  onChange={(event) =>
                    model.setSettings({
                      ...settings,
                      maxMatches: Number(event.target.value) || 1,
                    })
                  }
                  className="w-16 rounded border border-hairline bg-black/30 px-1 py-0.5 text-text-primary"
                />
              </label>
              <label className="flex items-center gap-1">
                {t("devtools.replay.maxBytes")}
                <input
                  type="number"
                  min={1}
                  value={Math.max(
                    1,
                    Math.round(settings.maxBytes / (1024 * 1024))
                  )}
                  onChange={(event) =>
                    model.setSettings({
                      ...settings,
                      maxBytes:
                        (Number(event.target.value) || 1) * 1024 * 1024,
                    })
                  }
                  className="w-16 rounded border border-hairline bg-black/30 px-1 py-0.5 text-text-primary"
                />
              </label>
              <button
                type="button"
                onClick={() => void model.saveSettings()}
                className="rounded border border-accent-trick/40 bg-accent-trick/10 px-2 py-0.5 text-accent-trick"
              >
                {t("devtools.replay.saveSettings")}
              </button>
              <button
                type="button"
                onClick={() => void model.clearArchive()}
                className="inline-flex items-center gap-1 rounded border border-threat-A/40 px-2 py-0.5 text-threat-A"
              >
                <Trash2 className="h-3 w-3" />
                {t("devtools.replay.clear")}
              </button>
            </div>
            {overview && (
              <div className="text-text-secondary">
                {t("devtools.replay.usage", {
                  count: overview.count,
                  size: formatBytes(overview.totalBytes),
                })}
              </div>
            )}
          </div>
        )}
      </section>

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
            {overview.entries.map((entry) => (
              <div
                key={entry.fileName}
                className="flex flex-wrap items-center gap-2 px-2 py-1.5 text-[11px] text-text-secondary"
              >
                <span className="min-w-0 flex-1 truncate text-text-primary">
                  {entry.eventName} · {resultText(entry.result)} · T{entry.turns}
                </span>
                <span className="tabular-nums">{formatBytes(entry.bytes)}</span>
                <span className="tabular-nums">
                  {formatTime(entry.createdAt)}
                </span>
                <button
                  type="button"
                  onClick={() => void model.startArchive(entry.fileName)}
                  className="inline-flex items-center gap-1 rounded border border-accent-trick/40 bg-accent-trick/10 px-2 py-0.5 text-accent-trick"
                >
                  <Play className="h-3 w-3" />
                  {t("devtools.replay.start")}
                </button>
                <button
                  type="button"
                  aria-label={t("devtools.replay.delete")}
                  onClick={() => void model.deleteEntry(entry.fileName)}
                  className="rounded border border-hairline p-0.5 hover:text-threat-A"
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </div>
            ))}
          </div>
        )}

        <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-hairline pt-3">
          <button
            type="button"
            onClick={() => void model.chooseLog()}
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
              #{match.index + 1} {match.eventName} · {resultText(match.result)}{" "}
              · T{match.turns}
              <button
                type="button"
                onClick={() => void model.startImport(match.index)}
                className="inline-flex items-center gap-1 rounded border border-accent-trick/40 bg-accent-trick/10 px-1.5 py-0.5 text-accent-trick"
              >
                <Play className="h-3 w-3" />
                {t("devtools.replay.start")}
              </button>
            </span>
          ))}
        </div>
      </section>

      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="truncate text-xs font-semibold text-text-primary">
              {frame?.matchLabel ??
                control?.matchLabel ??
                t("devtools.replay.noFrame")}
            </div>
            <div className="mt-0.5 text-[11px] text-text-secondary tabular-nums">
              {frame
                ? `${t("devtools.replay.turn", {
                    turn: frame.turn,
                  })} · ${t("devtools.replay.eventLabel")}: ${frame.label}`
                : t("devtools.replay.noFrame")}
            </div>
          </div>
          <label className="flex items-center gap-2 text-[11px] text-text-secondary">
            <input
              type="checkbox"
              checked={syncOverlay}
              onChange={(event) => model.setSyncOverlay(event.target.checked)}
            />
            {t("devtools.replay.syncOverlay")}
          </label>
        </div>

        <div className="mt-3 space-y-2">
          <input
            type="range"
            min={0}
            max={Math.max(0, frameTotal - 1)}
            value={Math.min(currentIndex, Math.max(0, frameTotal - 1))}
            onChange={(event) => model.seek(Number(event.target.value))}
            className="w-full accent-accent-trick"
            aria-label={t("devtools.replay.timeline")}
          />
          <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-text-secondary">
            <button
              type="button"
              onClick={() => model.step(-1)}
              className="rounded border border-hairline p-1 hover:text-text-primary"
              title={t("devtools.replay.prevFrame")}
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={model.play}
              className={`rounded border p-1 ${
                playing
                  ? "border-accent-trick/40 bg-accent-trick/10 text-accent-trick"
                  : "border-hairline hover:text-text-primary"
              }`}
              title={t("devtools.replay.play")}
            >
              <Play className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={model.pause}
              className={`rounded border p-1 ${
                !playing
                  ? "border-accent-trick/40 bg-accent-trick/10 text-accent-trick"
                  : "border-hairline hover:text-text-primary"
              }`}
              title={t("devtools.replay.pause")}
            >
              <Pause className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => model.step(1)}
              className="rounded border border-hairline p-1 hover:text-text-primary"
              title={t("devtools.replay.nextFrame")}
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
            <span className="mx-1 h-3 w-px bg-white/15" />
            <button
              type="button"
              onClick={() => model.jumpTurn(-1)}
              className="rounded border border-hairline p-1 hover:text-text-primary"
              title={t("devtools.replay.prevTurn")}
            >
              <SkipBack className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => model.jumpTurn(1)}
              className="rounded border border-hairline p-1 hover:text-text-primary"
              title={t("devtools.replay.nextTurn")}
            >
              <SkipForward className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={model.stop}
              className="inline-flex items-center gap-1 rounded border border-threat-A/40 px-2 py-1 text-threat-A"
              title={t("devtools.replay.exit")}
            >
              <Square className="h-3 w-3" />
              {t("devtools.replay.exit")}
            </button>
            <span className="ml-1 tabular-nums">
              {t("devtools.replay.frame", {
                index: Math.min(currentIndex + 1, Math.max(frameTotal, 1)),
                total: frameTotal,
              })}
            </span>
            <label className="ml-auto flex items-center gap-1">
              {t("devtools.replay.speed")}
              <select
                value={control?.speed ?? 1}
                onChange={(event) => model.setSpeed(Number(event.target.value))}
                className="rounded border border-hairline bg-black/30 px-1 py-0.5 text-text-primary"
              >
                {[0.5, 1, 2, 4].map((speed) => (
                  <option key={speed} value={speed}>
                    {speed}x
                  </option>
                ))}
              </select>
            </label>
          </div>
        </div>

        {frame && (
          <div className="mt-3 grid grid-cols-2 gap-2 text-[11px] text-text-secondary md:grid-cols-4">
            <div className="rounded-lg border border-hairline bg-card-bar/40 px-2 py-1">
              {t("devtools.replay.frameLabel")}: T{frame.turn}
            </div>
            <div className="rounded-lg border border-hairline bg-card-bar/40 px-2 py-1">
              {t("devtools.replay.handDelta")}: +{handDelta.addedPlayer.length} /
              −{handDelta.removedPlayer.length}
            </div>
            <div className="rounded-lg border border-hairline bg-card-bar/40 px-2 py-1">
              {t("devtools.replay.opponentHandDelta", {
                count: frame.snapshot.opponentHandCount,
              })}
              {handDelta.opponentDelta !== 0
                ? ` (${handDelta.opponentDelta > 0 ? "+" : ""}${handDelta.opponentDelta})`
                : ""}
            </div>
            <div className="rounded-lg border border-hairline bg-card-bar/40 px-2 py-1">
              deck {frame.snapshot.playerDeck.length} · lib{" "}
              {frame.snapshot.playerLibraryCount} · mana{" "}
              {frame.snapshot.opponentOpenManaTotal}
            </div>
          </div>
        )}
        {loading && (
          <p className="mt-2 text-[11px] text-text-secondary">
            {t("devtools.replay.loading")}
          </p>
        )}
      </section>
    </div>
  );
}
