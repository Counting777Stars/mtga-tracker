export type LimitedSubView = "picks" | "build";

export interface RememberedLimitedState {
  view: LimitedSubView;
  history: boolean;
}

const STORAGE_KEY = "mtga-tracker:limited-last-tab";

export const DEFAULT_LIMITED_STATE: RememberedLimitedState = {
  view: "picks",
  history: false,
};

export function parseRememberedLimitedState(raw: string | null): RememberedLimitedState {
  if (!raw) return DEFAULT_LIMITED_STATE;
  try {
    const parsed = JSON.parse(raw) as Partial<RememberedLimitedState>;
    const view: LimitedSubView = parsed.view === "build" ? "build" : "picks";
    const history = typeof parsed.history === "boolean" ? parsed.history : false;
    return { view, history };
  } catch {
    return DEFAULT_LIMITED_STATE;
  }
}

export function loadRememberedLimitedState(): RememberedLimitedState {
  if (typeof window === "undefined") return DEFAULT_LIMITED_STATE;
  try {
    return parseRememberedLimitedState(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_LIMITED_STATE;
  }
}

export function saveRememberedLimitedState(state: RememberedLimitedState): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota or private-mode access errors.
  }
}
