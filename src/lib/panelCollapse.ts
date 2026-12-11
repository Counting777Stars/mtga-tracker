/**
 * Issue #65：双方牌库面板折叠状态（Overlay 本地持久化）。
 * 不写入 overlay_layout_config / SQLite；Dashboard 预览使用默认展开。
 */
export const PANEL_COLLAPSE_STORAGE_KEY = "mtga_tracker_panel_collapsed_v1";

export type CollapsiblePanelKey = "playerDeck" | "opponent";
export type PanelCollapseState = Record<CollapsiblePanelKey, boolean>;

const DEFAULT_STATE: PanelCollapseState = {
  playerDeck: false,
  opponent: false,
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
      opponent: record.opponent === true,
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

/** 面板 key → 折叠状态键（仅两个主面板可折叠；Draft brief 不参与）。 */
export function isCollapsiblePanel(panel: string): panel is CollapsiblePanelKey {
  return panel === "playerDeck" || panel === "opponent";
}
