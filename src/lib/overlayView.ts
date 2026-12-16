import { useMemo } from "react";

import i18n from "@/i18n";
import {
  adaptLiveSnapshotToOverlayState,
  type MatchAdapterTranslate,
} from "@/lib/matchAdapter";
import { useMatchStore } from "@/stores/matchStore";
import { useReplayStore } from "@/stores/replayStore";
import type { MatchLiveSnapshot, MatchOverlayState } from "@/types/tracker";

const translate: MatchAdapterTranslate = (key, options) =>
  i18n.t(key, { defaultValue: options?.defaultValue, value: options?.value });

/**
 * Issue #82 PR 82-2：悬浮窗唯一取数入口。
 *
 * 回放帧存在 → 用真实 adapt 链路口径渲染回放快照；否则回落到 live `matchState`。
 * 这样 4 个既有面板零 Props 改动即可同时服务 live/回放，且 live store 不被回放数据污染。
 */
export function useOverlayMatchView(): MatchOverlayState {
  const liveMatchState = useMatchStore((state) => state.matchState);
  const cardCache = useMatchStore((state) => state.cardCache);
  const deckView = useMatchStore((state) => state.deckView);
  const replayFrame = useReplayStore((state) => state.frame);

  return useMemo(() => {
    if (!replayFrame) {
      return liveMatchState;
    }
    return adaptLiveSnapshotToOverlayState(
      replayFrame.snapshot,
      cardCache,
      translate,
      deckView
    );
  }, [liveMatchState, cardCache, deckView, replayFrame]);
}

/** 面板需要的原始快照（对手手牌数等）；回放优先于 live。 */
export function useOverlaySnapshot(): MatchLiveSnapshot | null {
  const liveSnapshot = useMatchStore((state) => state.liveSnapshot);
  const replayFrame = useReplayStore((state) => state.frame);
  return replayFrame?.snapshot ?? liveSnapshot;
}
