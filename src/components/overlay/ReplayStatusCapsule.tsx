import { useTranslation } from "react-i18next";
import {
  ChevronLeft,
  ChevronRight,
  LogOut,
  Pause,
  Play,
} from "lucide-react";

import { DraggableOverlayPanel } from "@/components/overlay/DraggableOverlayPanel";
import { Hotzone } from "@/components/overlay/Hotzone";
import { replayPhaseOrFallback } from "@/lib/replayPhase";
import {
  replayStep,
  replayStop,
  replayTogglePlay,
} from "@/lib/tauri";
import { useReplayStore } from "@/stores/replayStore";

/**
 * Issue #82 PR 82-2：悬浮窗回放胶囊。
 *
 * 复刻 `WaitingStatusCapsule` 的位置/材质，带明确 `REPLAY` 标识、回合/帧进度与迷你播控。
 * 所有按钮只操作回放状态，绝不触碰 live 数据；「退出」等价于 `replay_stop`。
 */
export function ReplayStatusCapsule() {
  const { t } = useTranslation();
  const control = useReplayStore((s) => s.control);
  const frame = useReplayStore((s) => s.frame);
  if (!frame && !control?.active) {
    return null;
  }
  const index = frame?.frameIndex ?? control?.frameIndex ?? 0;
  const total = frame?.frameTotal ?? control?.frameTotal ?? 0;
  const turn = frame?.turn ?? 0;
  const playing = control?.playing ?? frame?.playing ?? false;
  // Issue #91：显示真实阶段/步骤（战斗阶段 · 宣告攻击者），而非泛化的“本帧/GameState”。
  const phaseLabel = frame
    ? replayPhaseOrFallback(frame.phase, frame.step, frame.label, t)
    : t("devtools.replay.phaseUnknown");

  const buttonClass =
    "inline-flex h-5 w-5 items-center justify-center rounded-full text-text-secondary transition-colors hover:bg-white/10 hover:text-text-primary";

  return (
    <DraggableOverlayPanel
      panelKey="waitingStatus"
      title={t("overlay.replay.capsule")}
      widthPx={400}
      zIndexClass="z-20"
      compactFrame
      zeroPaddingWhenLocked
      alwaysDraggable
    >
      <Hotzone
        id="replay-capsule"
        hoverHighlight={false}
        className="flex h-8 items-center gap-1 whitespace-nowrap rounded-full frosted-panel px-2 text-[11px] font-medium text-text-secondary shadow-lg"
      >
        <span className="rounded-full bg-accent-trick/20 px-1.5 py-0.5 text-[9px] font-bold tracking-wide text-accent-trick">
          {t("overlay.replay.capsule")}
        </span>
        <span className="shrink-0 tabular-nums">
          {t("devtools.replay.turn", { turn })}
        </span>
        <span aria-hidden="true" className="shrink-0">
          ·
        </span>
        <span
          className="max-w-[160px] shrink truncate text-text-primary"
          title={phaseLabel}
        >
          {phaseLabel}
        </span>
        <span aria-hidden="true" className="shrink-0">
          ·
        </span>
        <span className="shrink-0 tabular-nums">
          {index + 1}/{Math.max(total, 0)}
        </span>
        <span aria-hidden="true" className="mx-0.5 h-3 w-px bg-white/15" />
        <button
          type="button"
          aria-label={t("devtools.replay.prevFrame")}
          title={t("devtools.replay.prevFrame")}
          className={buttonClass}
          onClick={() => void replayStep(-1)}
        >
          <ChevronLeft className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label={
            playing ? t("devtools.replay.pause") : t("devtools.replay.play")
          }
          title={
            playing ? t("devtools.replay.pause") : t("devtools.replay.play")
          }
          className={buttonClass}
          onClick={() => void replayTogglePlay()}
        >
          {playing ? (
            <Pause className="h-3.5 w-3.5" />
          ) : (
            <Play className="h-3.5 w-3.5" />
          )}
        </button>
        <button
          type="button"
          aria-label={t("devtools.replay.nextFrame")}
          title={t("devtools.replay.nextFrame")}
          className={buttonClass}
          onClick={() => void replayStep(1)}
        >
          <ChevronRight className="h-3.5 w-3.5" />
        </button>
        <span aria-hidden="true" className="mx-0.5 h-3 w-px bg-white/15" />
        <button
          type="button"
          aria-label={t("overlay.replay.exitHint")}
          title={t("overlay.replay.exitHint")}
          className={buttonClass}
          onClick={() => void replayStop()}
        >
          <LogOut className="h-3.5 w-3.5" />
        </button>
      </Hotzone>
    </DraggableOverlayPanel>
  );
}
