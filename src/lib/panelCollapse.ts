/**
 * Issue #65 / #69：Overlay 面板折叠状态（本地持久化）。
 *
 * - `playerDeck`：玩家侧整块面板折叠（#65 PR-A 行为不变）；
 * - `opponentThreat` / `opponentDeck`：对手侧的威胁分析+互动 / 牌库信息两个独立子区；
 * - 旧版本 `opponent` 键在读取时忽略，零 schema/IPC 变更。
 */
export const PANEL_COLLAPSE_STORAGE_KEY = "mtga_tracker_panel_collapsed_v1";

export type CollapsiblePanelKey =
  | "playerDeck"
  | "opponentThreat"
  | "opponentDeck";
export type PanelCollapseState = Record<CollapsiblePanelKey, boolean>;

const DEFAULT_STATE: PanelCollapseState = {
  playerDeck: false,
  opponentThreat: false,
  opponentDeck: false,
};

type ReadonlyStorage = Pick<Storage, "getItem">;
type WritableStorage = Pick<Storage, "getItem" | "setItem">;

export function loadPanelCollapseState(
  storage?: ReadonlyStorage | null
): PanelCollapseState {
  if (!storage) {
    return { ...DEFAULT_STATE };
  }
  try {
    const raw = storage.getItem(PANEL_COLLAPSE_STORAGE_KEY);
    if (!raw) {
      return { ...DEFAULT_STATE };
    }
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") {
      return { ...DEFAULT_STATE };
    }
    const record = parsed as Record<string, unknown>;
    return {
      playerDeck: record.playerDeck === true,
      opponentThreat: record.opponentThreat === true,
      opponentDeck: record.opponentDeck === true,
    };
  } catch {
    return { ...DEFAULT_STATE };
  }
}

export function savePanelCollapseState(
  panel: CollapsiblePanelKey,
  collapsed: boolean,
  storage?: WritableStorage | null
): PanelCollapseState {
  const next: PanelCollapseState = {
    ...loadPanelCollapseState(storage),
    [panel]: collapsed,
  };
  if (storage) {
    try {
      storage.setItem(PANEL_COLLAPSE_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // localStorage 不可用（隐私模式/配额）时仅保留内存状态。
    }
  }
  return next;
}

/** 旧 `opponent` 键已拆分为 `opponentThreat` / `opponentDeck`，读取时忽略。 */
export function isCollapsiblePanel(
  panel: string
): panel is CollapsiblePanelKey {
  return (
    panel === "playerDeck" ||
    panel === "opponentThreat" ||
    panel === "opponentDeck"
  );
}
