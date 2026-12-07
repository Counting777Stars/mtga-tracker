import { create } from "zustand";
import {
  getDraftCalibration,
  getOverlayLayout,
  isTauriRuntime,
  saveDraftCalibration,
  saveOverlayLayout,
  setOverlayEditMode,
  setOverlayFollowFocus,
} from "@/lib/tauri";

let calibrationDebounceTimer: number | null = null;
let cardScaleDebounceTimer: number | null = null;
let localLayoutRev = 0;
import type {
  CursorPosEvent,
  DraftFrameHighlightMode,
  DraftGridCalibration,
  DraftLayoutMode,
  GameRectEvent,
  LogicalRect,
  OverlayLayoutConfig,
  PanelAnchor,
} from "@/types/tracker";

export function computeSafe16By9Viewport(rect: LogicalRect): LogicalRect {
  const targetRatio = 16 / 9;
  const currentRatio = rect.height > 0 ? rect.width / rect.height : targetRatio;
  if (Math.abs(currentRatio - targetRatio) < 0.001) {
    return rect;
  }
  if (currentRatio > targetRatio) {
    const safeW = rect.height * targetRatio;
    return {
      x: rect.x + (rect.width - safeW) / 2,
      y: rect.y,
      width: safeW,
      height: rect.height,
    };
  }
  const safeH = rect.width / targetRatio;
  return {
    x: rect.x,
    y: rect.y + (rect.height - safeH) / 2,
    width: rect.width,
    height: safeH,
  };
}

export function createDefaultDraftCalibration(): DraftGridCalibration {
  return {
    activeMode: "bottom_deck",
    frameHighlightMode: "top3",
    layouts: {
      bottom_deck: {
        cols: 8,
        x0: 0.171,
        y0: 0.163,
        cardW: 0.071,
        cardH: 0.1753,
        dx: 0.0835,
        dy: 0.1875,
      },
      right_deck: {
        cols: 5,
        x0: 0.1426,
        y0: 0.1665,
        cardW: 0.0967,
        cardH: 0.2363,
        dx: 0.1028,
        dy: 0.2485,
      },
    },
  };
}

export function createDefaultOverlayLayout(): OverlayLayoutConfig {
  return {
    cardScale: 1.0,
    followFocus: false,
    playerDeck: { x: 990, y: 56 },
    opponent: { x: 16, y: 56 },
    limitedTricks: { x: 700, y: 472 },
    draftBrief: { x: 16, y: 56 },
    manaCapsule: { x: 16, y: 320 },
    waitingStatus: { x: 150, y: 44 },
  };
}

function initialGameRect(): GameRectEvent {
  const width = typeof window !== "undefined" ? window.innerWidth || 1280 : 1280;
  const height = typeof window !== "undefined" ? window.innerHeight || 720 : 720;
  const localRect: LogicalRect = { x: 0, y: 0, width, height };
  return {
    x: 0,
    y: 0,
    width,
    height,
    safeViewport: computeSafe16By9Viewport(localRect),
    scaleFactor: typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1,
    focused: true,
  };
}

export type OverlayMockScene = "match" | "draft";

interface LayoutStoreState {
  isEditMode: boolean;
  activeScene: OverlayMockScene;
  previewBackdrop: boolean;
  gameRect: GameRectEvent;
  cursorPos: CursorPosEvent;
  draftCalibration: DraftGridCalibration;
  overlayLayout: OverlayLayoutConfig;
  setEditMode: (isEditMode: boolean, syncBackend?: boolean) => void;
  setActiveScene: (scene: OverlayMockScene) => void;
  setPreviewBackdrop: (enabled: boolean) => void;
  setGameRect: (rect: GameRectEvent) => void;
  setCursorPos: (pos: CursorPosEvent) => void;
  setDraftLayoutMode: (mode: DraftLayoutMode) => void;
  setFrameHighlightMode: (mode: DraftFrameHighlightMode) => void;
  updateActiveDraftParam: (
    field: "x0" | "y0" | "cardW" | "cardH" | "dx" | "dy",
    value: number
  ) => void;
  resetDraftCalibration: () => void;
  setCardScale: (scale: number) => void;
  setFollowFocus: (follow: boolean) => void;
  setPanelAnchor: (
    panel:
      | "playerDeck"
      | "opponent"
      | "limitedTricks"
      | "draftBrief"
      | "manaCapsule"
      | "waitingStatus",
    anchor: PanelAnchor
  ) => void;
  resetPanelAnchors: () => void;
  hydrateLayoutFromBackend: () => Promise<void>;
  persistAllLayout: () => Promise<void>;
  applyDraftCalibrationFromEvent: (cal: DraftGridCalibration) => void;
  applyOverlayLayoutFromEvent: (layout: OverlayLayoutConfig) => void;
}

export const useLayoutStore = create<LayoutStoreState>((set, get) => ({
  isEditMode: false,
  activeScene: "match",
  previewBackdrop: !isTauriRuntime(),
  gameRect: initialGameRect(),
  cursorPos: { x: -1, y: -1, visible: false },
  draftCalibration: createDefaultDraftCalibration(),
  overlayLayout: createDefaultOverlayLayout(),

  setEditMode: (isEditMode, syncBackend = false) => {
    set({ isEditMode });
    if (syncBackend) {
      void setOverlayEditMode(isEditMode);
    }
  },

  setActiveScene: (activeScene) => set({ activeScene }),
  setPreviewBackdrop: (previewBackdrop) => set({ previewBackdrop }),
  setGameRect: (gameRect) => set({ gameRect }),
  setCursorPos: (cursorPos) => set({ cursorPos }),

  setDraftLayoutMode: (mode) => {
    localLayoutRev += 1;
    const next: DraftGridCalibration = {
      ...get().draftCalibration,
      activeMode: mode,
    };
    set({ draftCalibration: next });
    void saveDraftCalibration(next);
  },

  setFrameHighlightMode: (mode) => {
    localLayoutRev += 1;
    const next: DraftGridCalibration = {
      ...get().draftCalibration,
      frameHighlightMode: mode,
    };
    set({ draftCalibration: next });
    void saveDraftCalibration(next);
  },

  updateActiveDraftParam: (field, value) => {
    localLayoutRev += 1;
    const prev = get().draftCalibration;
    const mode = prev.activeMode;
    const next: DraftGridCalibration = {
      ...prev,
      layouts: {
        ...prev.layouts,
        [mode]: {
          ...prev.layouts[mode],
          [field]: value,
        },
      },
    };
    set({ draftCalibration: next });
    if (typeof window !== "undefined") {
      if (calibrationDebounceTimer !== null) {
        window.clearTimeout(calibrationDebounceTimer);
      }
      calibrationDebounceTimer = window.setTimeout(() => {
        void saveDraftCalibration(get().draftCalibration);
      }, 250);
    }
  },

  resetDraftCalibration: () => {
    localLayoutRev += 1;
    const next = createDefaultDraftCalibration();
    next.activeMode = get().draftCalibration.activeMode;
    set({ draftCalibration: next });
    void saveDraftCalibration(next);
  },

  setCardScale: (scale) => {
    localLayoutRev += 1;
    const clamped = Math.min(1.25, Math.max(0.85, Number(scale.toFixed(2))));
    const next: OverlayLayoutConfig = {
      ...get().overlayLayout,
      cardScale: clamped,
    };
    set({ overlayLayout: next });
    if (typeof window !== "undefined") {
      if (cardScaleDebounceTimer !== null) {
        window.clearTimeout(cardScaleDebounceTimer);
      }
      cardScaleDebounceTimer = window.setTimeout(() => {
        void saveOverlayLayout(get().overlayLayout);
      }, 200);
    }
  },

  setFollowFocus: (followFocus) => {
    localLayoutRev += 1;
    set((state) => ({
      overlayLayout: {
        ...state.overlayLayout,
        followFocus,
      },
    }));
    void setOverlayFollowFocus(followFocus);
  },

  setPanelAnchor: (panel, anchor) => {
    localLayoutRev += 1;
    const next: OverlayLayoutConfig = {
      ...get().overlayLayout,
      [panel]: anchor,
    };
    set({ overlayLayout: next });
  },

  resetPanelAnchors: () => {
    localLayoutRev += 1;
    const defaults = createDefaultOverlayLayout();
    const cur = get().overlayLayout;
    const next: OverlayLayoutConfig = {
      ...defaults,
      cardScale: cur.cardScale,
      followFocus: cur.followFocus,
    };
    set({ overlayLayout: next });
    void saveOverlayLayout(next);
  },

  hydrateLayoutFromBackend: async () => {
    const startRev = localLayoutRev;
    try {
      const [cal, layout] = await Promise.all([
        getDraftCalibration(),
        getOverlayLayout(),
      ]);
      if (localLayoutRev !== startRev) {
        return;
      }
      set((state) => ({
        draftCalibration: cal ?? state.draftCalibration,
        overlayLayout: layout ?? state.overlayLayout,
      }));
    } catch {
      // Fall back to defaults in standalone/browser mode
    }
  },

  persistAllLayout: async () => {
    const { draftCalibration, overlayLayout } = get();
    await Promise.allSettled([
      saveDraftCalibration(draftCalibration),
      saveOverlayLayout(overlayLayout),
    ]);
  },

  applyDraftCalibrationFromEvent: (cal) => set({ draftCalibration: cal }),
  applyOverlayLayoutFromEvent: (layout) => set({ overlayLayout: layout }),
}));
