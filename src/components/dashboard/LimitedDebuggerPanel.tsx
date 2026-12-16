import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronLeft, ChevronRight, Database, Grid3x3, Play, RefreshCw, RotateCcw, Sparkles, Square, Zap } from "lucide-react";
import {
  dispatchOverlayMockControl,
  getDraftReplaySteps,
  getLimitedRatingsStatus,
  isTauriRuntime,
  normalizeAppError,
  syncLimitedSet,
} from "@/lib/tauri";
import { useLayoutStore } from "@/stores/layoutStore";
import type { DraftLiveSnapshot, LimitedRatingsStatus } from "@/types/tracker";

interface LimitedDebuggerPanelProps {
  onEnsureOverlayOpen: () => void | Promise<void>;
}

/**
 * 限制赛调试台（Issue #28 A1：收编原 P2 MockConsolePanel 的轮抓能力）。
 * 剥离对局相关按钮（模拟抽牌/炸弹/对局重置/对局场景），只保留轮抓场景、
 * 布局模式、框选高亮与重置。
 *
 * Phase 4A-1：占位槽 #1 接入 17Lands 评分缓存状态 + 手动同步（离线观察槽，
 * 不触发对局内威胁评分；威胁引擎/挂件在 4A-2/4A-3）。
 */
export function LimitedDebuggerPanel({
  onEnsureOverlayOpen,
}: LimitedDebuggerPanelProps) {
  const { t } = useTranslation();
  const draftCalibration = useLayoutStore((s) => s.draftCalibration);
  const setActiveScene = useLayoutStore((s) => s.setActiveScene);
  const setDraftLayoutMode = useLayoutStore((s) => s.setDraftLayoutMode);
  const setFrameHighlightMode = useLayoutStore(
    (s) => s.setFrameHighlightMode
  );

  const [setCode, setSetCode] = useState("ECL");
  const [ratingsStatus, setRatingsStatus] = useState<LimitedRatingsStatus | null>(
    null
  );
  const [ratingsBusy, setRatingsBusy] = useState(false);
  const [ratingsError, setRatingsError] = useState<string | null>(null);
  const [ratingsNotice, setRatingsNotice] = useState<string | null>(null);
  const [replaySteps, setReplaySteps] = useState<DraftLiveSnapshot[]>([]);
  const [replayIndex, setReplayIndex] = useState(-1);
  const [replayBusy, setReplayBusy] = useState(false);
  const [replayError, setReplayError] = useState<string | null>(null);

  const refreshRatingsStatus = useCallback(
    async (code: string) => {
      if (!isTauriRuntime()) {
        return;
      }
      try {
        const status = await getLimitedRatingsStatus(code);
        setRatingsStatus(status);
      } catch (error) {
        setRatingsError(normalizeAppError(error).message);
      }
    },
    []
  );

  useEffect(() => {
    void refreshRatingsStatus(setCode);
    // 首次挂载只拉一次状态，输入变化由按钮显式刷新，避免逐键 IPC。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSyncRatings = async (force: boolean) => {
    if (!isTauriRuntime()) {
      setRatingsError(t("devtools.limited.ratingsUnavailable"));
      return;
    }
    setRatingsBusy(true);
    setRatingsError(null);
    setRatingsNotice(null);
    try {
      const result = await syncLimitedSet(setCode, force);
      if (result?.skipped) {
        setRatingsNotice(t("devtools.limited.ratingsSkipped"));
      } else if (result) {
        setRatingsNotice(
          t("devtools.limited.ratingsSynced", {
            formats: result.formatsSynced.length,
            rows: result.rows,
          })
        );
      }
      await refreshRatingsStatus(setCode);
    } catch (error) {
      setRatingsError(normalizeAppError(error).message);
      await refreshRatingsStatus(setCode);
    } finally {
      setRatingsBusy(false);
    }
  };

  const ensureOverlay = async () => {
    await onEnsureOverlayOpen();
  };

  const handleLayoutMode = async (layoutMode: "bottom_deck" | "right_deck") => {
    setDraftLayoutMode(layoutMode);
    setActiveScene("draft");
    await ensureOverlay();
    void dispatchOverlayMockControl({ action: "set_scene", scene: "draft" });
    void dispatchOverlayMockControl({ action: "set_layout_mode", layoutMode });
  };

  const handleFrameMode = (frameMode: "top3" | "top1" | "off") => {
    setFrameHighlightMode(frameMode);
    setActiveScene("draft");
    void dispatchOverlayMockControl({ action: "set_frame_mode", frameMode });
  };

  const handleReset = () => {
    setActiveScene("draft");
    void dispatchOverlayMockControl({ action: "reset_mock" });
  };

  const handleLoadReplay = async () => {
    if (!isTauriRuntime()) {
      setReplayError(t("devtools.limited.ratingsUnavailable"));
      return;
    }
    setReplayBusy(true);
    setReplayError(null);
    try {
      const steps = await getDraftReplaySteps();
      setReplaySteps(steps);
      setReplayIndex(steps.length > 0 ? 0 : -1);
      if (steps.length > 0) {
        await applyReplayStep(steps, 0);
      }
    } catch (error) {
      setReplayError(normalizeAppError(error).message);
    } finally {
      setReplayBusy(false);
    }
  };

  const applyReplayStep = async (steps: DraftLiveSnapshot[], index: number) => {
    const snapshot = steps[index];
    if (!snapshot) return;
    setActiveScene("draft");
    await ensureOverlay();
    await dispatchOverlayMockControl({
      action: "apply_draft_snapshot",
      draftSnapshot: snapshot,
    });
    setReplayIndex(index);
  };

  const handleReplayStep = async (delta: number) => {
    const next = replayIndex + delta;
    if (next < 0 || next >= replaySteps.length) return;
    await applyReplayStep(replaySteps, next);
  };

  const handleExitReplay = async () => {
    setReplayIndex(-1);
    setActiveScene("match");
    await dispatchOverlayMockControl({ action: "reset_mock" });
    await dispatchOverlayMockControl({ action: "set_scene", scene: "match" });
  };

  const placeholders = [
    t("devtools.limited.placeholder2"),
    t("devtools.limited.placeholder3"),
  ];

  const formatTime = (timestamp: number | null): string =>
    timestamp ? new Date(timestamp * 1000).toLocaleString() : "—";

  return (
    <section className="space-y-3 rounded-xl border border-hairline bg-card-bar/40 p-3">
      <div>
        <div className="flex items-center gap-2">
          <Sparkles className="h-4 w-4 text-accent-picked" />
          <h3 className="text-xs font-semibold text-text-primary">
            {t("devtools.limited.title")}
          </h3>
        </div>
        <p className="mt-0.5 text-[11px] leading-relaxed text-text-secondary">
          {t("devtools.limited.desc")}
        </p>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        {(["bottom_deck", "right_deck"] as const).map((mode) => (
          <button
            key={mode}
            type="button"
            onClick={() => void handleLayoutMode(mode)}
            className={`rounded-lg border px-2.5 py-1 text-[11px] ${
              draftCalibration.activeMode === mode
                ? "border-accent-trick/70 bg-accent-trick/10 text-text-primary"
                : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
            }`}
          >
            {mode === "bottom_deck"
              ? t("devtools.limited.layoutBottom")
              : t("devtools.limited.layoutRight")}
          </button>
        ))}
        <span className="mx-1 h-4 w-px bg-hairline" />
        {(["top3", "top1", "off"] as const).map((mode) => (
          <button
            key={mode}
            type="button"
            onClick={() => handleFrameMode(mode)}
            className={`rounded-lg border px-2.5 py-1 text-[11px] ${
              draftCalibration.frameHighlightMode === mode
                ? "border-accent-pro/70 bg-accent-pro/10 text-accent-pro"
                : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
            }`}
          >
            {mode === "top3"
              ? t("devtools.limited.frameTop3")
              : mode === "top1"
                ? t("devtools.limited.frameTop1")
                : t("devtools.limited.frameOff")}
          </button>
        ))}
        <span className="mx-1 h-4 w-px bg-hairline" />
        <button
          type="button"
          onClick={handleReset}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          <RotateCcw className="h-3 w-3" />
          {t("devtools.limited.reset")}
        </button>
      </div>

      {/* Phase 4A-1：17Lands 评分缓存观察槽（只读状态 + 手动同步） */}
      <div className="space-y-2 rounded-lg border border-hairline bg-card-bar/40 p-3">
        <div className="flex flex-wrap items-center gap-2">
          <span className="flex items-center gap-1.5 text-[11px] font-medium text-text-secondary">
            <Database className="h-3 w-3 text-accent-trick" />
            {t("devtools.limited.ratingsTitle")}
          </span>
          {ratingsStatus?.inFlight && (
            <span className="rounded-full bg-accent-trick/15 px-2 py-0.5 text-[10px] text-accent-trick">
              {t("devtools.limited.ratingsInFlight")}
            </span>
          )}
          {!isTauriRuntime() && (
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-text-secondary">
              {t("devtools.limited.ratingsUnavailable")}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <input
            value={setCode}
            onChange={(event) => setSetCode(event.target.value.toUpperCase())}
            maxLength={8}
            spellCheck={false}
            aria-label={t("devtools.limited.ratingsSetCode")}
            className="w-20 rounded-lg border border-hairline bg-black/30 px-2 py-1 text-[11px] uppercase text-text-primary outline-none focus:border-accent-trick/60"
            placeholder={t("devtools.limited.ratingsSetCode")}
          />
          <button
            type="button"
            disabled={ratingsBusy}
            onClick={() => void refreshRatingsStatus(setCode)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
          >
            <RefreshCw className={`h-3 w-3 ${ratingsBusy ? "animate-spin" : ""}`} />
            {t("devtools.limited.ratingsRefresh")}
          </button>
          <button
            type="button"
            disabled={ratingsBusy}
            onClick={() => void handleSyncRatings(false)}
            className="inline-flex items-center gap-1 rounded-lg border border-accent-trick/60 bg-accent-trick/10 px-2.5 py-1 text-[11px] text-text-primary hover:bg-accent-trick/20 disabled:opacity-50"
          >
            <Database className="h-3 w-3" />
            {t("devtools.limited.ratingsSync")}
          </button>
          <button
            type="button"
            disabled={ratingsBusy}
            onClick={() => void handleSyncRatings(true)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-50"
          >
            <Zap className="h-3 w-3" />
            {t("devtools.limited.ratingsForce")}
          </button>
        </div>

        {ratingsStatus && (
          <div className="grid gap-1.5 md:grid-cols-2 xl:grid-cols-3">
            {ratingsStatus.formats.map((format) => (
              <div
                key={format.format}
                className="rounded-lg border border-white/5 bg-black/25 px-2 py-1.5 text-[10px] text-text-secondary"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate font-medium text-text-primary">
                    {format.format}
                  </span>
                  <span
                    className={`shrink-0 rounded-full px-1.5 py-0.5 ${
                      format.cards === 0
                        ? "bg-white/10 text-text-secondary"
                        : format.stale
                          ? "bg-amber-400/15 text-amber-300"
                          : "bg-emerald-400/15 text-emerald-300"
                    }`}
                  >
                    {format.cards === 0
                      ? t("devtools.limited.ratingsEmpty")
                      : format.stale
                        ? t("devtools.limited.ratingsStale")
                        : t("devtools.limited.ratingsFresh")}
                  </span>
                </div>
                <div className="mt-0.5 flex items-center justify-between gap-2 tabular-nums">
                  <span>
                    {t("devtools.limited.ratingsCards", { count: format.cards })}
                  </span>
                  <span className="truncate">
                    {t("devtools.limited.ratingsFetched", {
                      time: formatTime(format.fetchedAt),
                    })}
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}

        {ratingsStatus?.lastError && (
          <p className="text-[10px] leading-relaxed text-amber-300/90">
            {ratingsStatus.lastError}
          </p>
        )}
        {ratingsError && (
          <p className="break-words text-[10px] leading-relaxed text-red-300/90">
            {ratingsError}
          </p>
        )}
        {ratingsNotice && (
          <p className="text-[10px] leading-relaxed text-emerald-300/90">
            {ratingsNotice}
          </p>
        )}
        <p className="text-[10px] leading-relaxed text-text-secondary/80">
          {t("devtools.limited.ratingsHint")}
        </p>
      </div>

      {/* Phase 5A-2b：TRK 脱敏 fixture 只读步进预览 */}
      <div className="space-y-2 rounded-lg border border-hairline bg-card-bar/40 p-3">
        <div className="flex items-center gap-1.5 text-[11px] font-medium text-text-secondary">
          <Play className="h-3 w-3 text-accent-pro" />
          {t("devtools.limited.replayTitle")}
        </div>
        <p className="text-[10px] leading-relaxed text-text-secondary/80">
          {t("devtools.limited.replayHint")}
        </p>
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={replayBusy}
            onClick={() => void handleLoadReplay()}
            className="inline-flex items-center gap-1 rounded-lg border border-accent-pro/60 bg-accent-pro/10 px-2.5 py-1 text-[11px] text-text-primary hover:bg-accent-pro/20 disabled:opacity-50"
          >
            <Play className="h-3 w-3" />
            {t("devtools.limited.replayLoad")}
          </button>
          <button
            type="button"
            disabled={replayIndex <= 0}
            onClick={() => void handleReplayStep(-1)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-40"
          >
            <ChevronLeft className="h-3 w-3" />
            {t("devtools.limited.replayPrev")}
          </button>
          <button
            type="button"
            disabled={replayIndex < 0 || replayIndex >= replaySteps.length - 1}
            onClick={() => void handleReplayStep(1)}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-40"
          >
            {t("devtools.limited.replayNext")}
            <ChevronRight className="h-3 w-3" />
          </button>
          <button
            type="button"
            disabled={replayIndex < 0}
            onClick={() => void handleExitReplay()}
            className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary disabled:opacity-40"
          >
            <Square className="h-3 w-3" />
            {t("devtools.limited.replayExit")}
          </button>
          {replayIndex >= 0 && replaySteps[replayIndex] && (
            <span className="tabular-nums text-[10px] text-accent-trick">
              {t("devtools.limited.replayStep", {
                index: replayIndex + 1,
                total: replaySteps.length,
                pack: replaySteps[replayIndex].packNumber,
                pick: replaySteps[replayIndex].pickNumber,
              })}
            </span>
          )}
        </div>
        {replayError && (
          <p className="break-words text-[10px] leading-relaxed text-red-300/90">
            {replayError}
          </p>
        )}
      </div>

      <div className="grid gap-2 md:grid-cols-2">
        {placeholders.map((label) => (
          <div
            key={label}
            className="rounded-lg border border-dashed border-hairline bg-card-bar/40 p-3"
          >
            <div className="flex items-center gap-1.5 text-[11px] font-medium text-text-secondary">
              <Grid3x3 className="h-3 w-3 text-accent-pro" />
              {label}
            </div>
            <p className="mt-1 text-[10px] leading-relaxed text-text-secondary/80">
              {t("devtools.limited.placeholderHint")}
            </p>
          </div>
        ))}
      </div>
    </section>
  );
}
