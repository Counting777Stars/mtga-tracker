import { useEffect } from "react";

import {
  onReplayControl,
  onReplayForceStop,
  onReplayFrame,
  replayControlState,
  replayCurrentFrame,
} from "@/lib/tauri";
import { collectSnapshotArenaIds, useMatchStore } from "@/stores/matchStore";
import { useReplayStore } from "@/stores/replayStore";

/**
 * Issue #82 PR 82-2：悬浮窗回放事件桥。
 *
 * 独立 Hook 以控制 `OverlayApp.tsx` 体积（SIZE 上限），并保证：
 * - `syncOverlay=false` 时悬浮窗完全不进入回放态（保持 live）；
 * - 真实对局抢占（`replay_force_stop`）立即清空回放；
 * - WebView 晚挂载时从后端补拉当前帧/控制态。
 */
export function useReplayOverlayBridge(): void {
  useEffect(() => {
    const unlisteners = [
      onReplayFrame((frame) => {
        if (!frame.syncOverlay) {
          useReplayStore.getState().clear();
          return;
        }
        useReplayStore.getState().applyFrame(frame);
        useMatchStore
          .getState()
          .ensureCards(collectSnapshotArenaIds(frame.snapshot));
      }),
      onReplayControl((control) => {
        if (!control.syncOverlay) {
          useReplayStore.getState().clear();
          return;
        }
        useReplayStore.getState().applyControl(control);
      }),
      onReplayForceStop(() => {
        useReplayStore.getState().clear();
      }),
    ];

    // 启动竞态兜底：Dashboard 可能在本 WebView 挂载前已开始回放。
    void replayControlState()
      .then((control) => {
        useReplayStore.getState().applyControl(control);
        if (!control.active || !control.syncOverlay) {
          return null;
        }
        return replayCurrentFrame();
      })
      .then((frame) => {
        if (!frame) {
          return;
        }
        useReplayStore.getState().applyFrame(frame);
        useMatchStore
          .getState()
          .ensureCards(collectSnapshotArenaIds(frame.snapshot));
      })
      .catch(() => undefined);

    return () => {
      for (const pending of unlisteners) {
        void pending.then((unlisten) => unlisten());
      }
    };
  }, []);
}
