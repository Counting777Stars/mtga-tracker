/**
 * Issue #65 / #69 / #89：Overlay 面板折叠状态（本地持久化）。
 *
 * - `playerDeck` / `opponentThreat` / `opponentDeck`：既有子区键，行为保持不变；
 * - #89 新增回放子区：`playerHand/playerBattlefield/playerGraveyard/playerExile` 与
 *   `opponentHand/opponentBattlefield/opponentGraveyard/opponentExile`；
 * - 默认展开：手牌/牌库/战场/威胁；默认折叠：双方坟场/放逐；
 * - 旧版本 `opponent` 键在读取时忽略，零 schema/IPC 变更。
 */
export const PANEL_COLLAPSE_STORAGE_KEY = "mtga_tracker_panel_collapsed_v1";

export type CollapsiblePanelKey =
  | "playerDeck"
  | "playerHand"
  | "playerBattlefield"
  | "playerGraveyard"
  | "playerExile"
  | "opponentThreat"
  | "opponentDeck"
  | "opponentHand"
  | "opponentBattlefield"
  | "opponentGraveyard"
  | "opponentExile";
export type PanelCollapseState = Record<CollapsiblePanelKey, boolean>;

const DEFAULT_STATE: PanelCollapseState = {
  playerDeck: false,
  playerHand: false,
  playerBattlefield: false,
  playerGraveyard: true,
  playerExile: true,
  opponentThreat: false,
  opponentDeck: false,
  opponentHand: false,
  opponentBattlefield: false,
  opponentGraveyard: true,
  opponentExile: true,
};

const COLLAPSIBLE_KEYS: CollapsiblePanelKey[] = [
  "playerDeck",
  "playerHand",
  "playerBattlefield",
  "playerGraveyard",
  "playerExile",
  "opponentThreat",
  "opponentDeck",
  "opponentHand",
  "opponentBattlefield",
  "opponentGraveyard",
  "opponentExile",
];

type ReadonlyStorage = Pick<Storage, "getItem">;
type WritableStorage = Pick<Storage, "getItem" | "setItem">;

function readCollapsed(
  record: Record<string, unknown>,
  key: CollapsiblePanelKey
): boolean {
  return record[key] === true;
}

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
    const next = { ...DEFAULT_STATE };
    for (const key of COLLAPSIBLE_KEYS) {
      // 未持久化过的键沿用默认值（坟场/放逐默认折叠），已持久化的以用户选择为准。
      if (key in record) {
        next[key] = readCollapsed(record, key);
      }
    }
    return next;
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
  return (COLLAPSIBLE_KEYS as string[]).includes(panel);
}
