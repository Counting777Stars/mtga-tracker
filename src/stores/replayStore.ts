import { create } from "zustand";

import type {
  MatchLiveSnapshot,
  ReplayControl,
  ReplayFrame,
} from "@/types/tracker";

/**
 * Issue #82 PR 82-2：回放视图状态（与 live `matchStore` 隔离）。
 *
 * - `frame` 只由 `overlay:replay_frame` 写入；退出/抢占立即清空；
 * - 面板通过 `useOverlayMatchView()` 选择回放或 live，绝不影响正式对局落库。
 */
interface ReplayStoreState {
  control: ReplayControl | null;
  frame: ReplayFrame | null;
  /** 上一帧快照：用于手牌/威胁的 +NEW / −N 变化提示（仅回放）。 */
  previousSnapshot: MatchLiveSnapshot | null;
  applyFrame: (frame: ReplayFrame) => void;
  applyControl: (control: ReplayControl) => void;
  clear: () => void;
}

export const useReplayStore = create<ReplayStoreState>((set) => ({
  control: null,
  frame: null,
  previousSnapshot: null,
  applyFrame: (frame) =>
    set((state) => ({
      frame,
      previousSnapshot: state.frame?.snapshot ?? null,
    })),
  applyControl: (control) =>
    set(
      control.active
        ? { control }
        : { control, frame: null, previousSnapshot: null }
    ),
  clear: () => set({ control: null, frame: null, previousSnapshot: null }),
}));

/** 悬浮窗是否处于回放模式（由后端帧驱动，syncOverlay=false 时由监听器忽略）。 */
export function useReplayActive(): boolean {
  return useReplayStore((state) => state.frame !== null);
}
