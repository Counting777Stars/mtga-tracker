import { create } from "zustand";
import {
  getDraftCalibration,
  getOverlayLayout,
  detectDraftGrid,
  isTauriRuntime,
  saveDraftCalibration,
  saveOverlayLayout,
  setOverlayEditMode,
  setOverlayFollowFocus,
} from "@/lib/tauri";

let calibrationDebounceTimer: number | null = null;
let localLayoutRev = 0;
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import {
  createDefaultDraftCalibration,
  detectedGridCacheKey,
  DRAFT_CALIBRATION_SCHEMA_VERSION,
  findDetectedDraftGrid,
  migrateDraftCalibration,
  shouldAutoDetectDraftGrid,
} from "@/lib/draftCalibration";
import type {
  DetectedDraftGrid,
  DraftFrameHighlightMode,
  DraftGridCalibration,
  DraftLayoutMode,
  GameRectEvent,
  LogicalRect,
  OverlayLayoutConfig,
  PanelAnchor,
  LimitedDeckPanelState,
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

export function createDefaultOverlayLayout(): OverlayLayoutConfig {
  return {
    followFocus: false,
    playerDeck: { x: 990, y: 56 },
    opponent: { x: 16, y: 56 },
    draftBrief: { x: 16, y: 56 },
    waitingStatus: { x: 16, y: 68 },
    limitedDeck: { x: 900, y: 100 },
    limitedDeckPanel: { visible: true, collapsed: false },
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
  draftCalibration: DraftGridCalibration;
  detectedDraftGrids: Record<string, DetectedDraftGrid>;
  detectedGridSingleRowKeys: Record<string, boolean>;
  detectedGridSingleCardKeys: Record<string, boolean>;
  detectingDraftGrid: boolean;
  useDetectedGrid: boolean;
  draftVisualMatchNonce: number;
  overlayFocusNonce: number;
  overlayLayout: OverlayLayoutConfig;
  setEditMode: (isEditMode: boolean, syncBackend?: boolean) => void;
  setActiveScene: (scene: OverlayMockScene) => void;
  setPreviewBackdrop: (enabled: boolean) => void;
  setGameRect: (rect: GameRectEvent) => void;
  bumpOverlayFocusNonce: () => void;
  setDraftLayoutMode: (mode: DraftLayoutMode) => void;
  setFrameHighlightMode: (mode: DraftFrameHighlightMode) => void;
  updateActiveDraftParam: (
    field: "x0" | "y0" | "cardW" | "cardH" | "dx" | "dy",
    value: number
  ) => void;
  resetDraftCalibration: () => void;
  autoDetectDraftGrid: (
    force?: boolean,
    packCount?: number,
    recheckOnPick?: boolean
  ) => Promise<DetectedDraftGrid | null>;
  clearDetectedDraftGrid: () => void;
  setFollowFocus: (follow: boolean) => void;
  setPanelAnchor: (
    panel: "playerDeck" | "opponent" | "draftBrief" | "waitingStatus" | "limitedDeck",
    anchor: PanelAnchor
  ) => void;
  setLimitedDeckPanel: (patch: Partial<LimitedDeckPanelState>) => void;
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
  draftCalibration: createDefaultDraftCalibration(),
  detectedDraftGrids: {},
  detectedGridSingleRowKeys: {},
  detectedGridSingleCardKeys: {},
  detectingDraftGrid: false,
  useDetectedGrid: true,
  draftVisualMatchNonce: 0,
  overlayFocusNonce: 0,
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
  bumpOverlayFocusNonce: () =>
    set((state) => ({ overlayFocusNonce: state.overlayFocusNonce + 1 })),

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
      schemaVersion: DRAFT_CALIBRATION_SCHEMA_VERSION,
      layouts: {
        ...prev.layouts,
        [mode]: {
          ...prev.layouts[mode],
          [field]: value,
        },
      },
    };
    set({ draftCalibration: next, useDetectedGrid: false });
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
    set({ draftCalibration: next, useDetectedGrid: false });
    void saveDraftCalibration(next);
  },

  autoDetectDraftGrid: async (force = false, packCount?: number, recheckOnPick = false) => {
    const {
      gameRect,
      detectedDraftGrids,
      detectedGridSingleRowKeys,
      draftCalibration,
      useDetectedGrid,
      detectingDraftGrid,
    } = get();
    const physW = Math.round(gameRect.width * gameRect.scaleFactor);
    const physH = Math.round(gameRect.height * gameRect.scaleFactor);
    const activeDetected = findDetectedDraftGrid(
      detectedDraftGrids,
      physW,
      physH,
      draftCalibration.activeMode
    );
    const activeDetectedKey = activeDetected
      ? detectedGridCacheKey(
          activeDetected.clientWidthPx,
          activeDetected.clientHeightPx,
          activeDetected.mode
        )
      : null;
    const detectedSingleRowOnly = activeDetectedKey
      ? Boolean(detectedGridSingleRowKeys[activeDetectedKey])
      : false;
    if (
      !shouldAutoDetectDraftGrid({
        isTauri: isTauriRuntime(),
        detecting: detectingDraftGrid,
        force,
        recheckOnPick,
        useDetectedGrid,
        packCount,
        physW,
        physH,
        detectedDraftGrids,
        activeMode: draftCalibration.activeMode,
        detectedSingleRowOnly,
      })
    ) {
      if (force && isTauriRuntime() && !detectingDraftGrid && physW >= 320 && physH >= 180) {
        set((state) => ({
          draftVisualMatchNonce: state.draftVisualMatchNonce + 1,
        }));
      }
      return null;
    }
    set({ detectingDraftGrid: true });
    try {
      // Do not pass stale activeMode as preferredMode: let frame geometry choose 8-col vs 5-col (#236).
      const detected = await detectDraftGrid({ packCount });
      if (!detected) {
        return null;
      }
      const key = detectedGridCacheKey(
        detected.clientWidthPx,
        detected.clientHeightPx,
        detected.mode
      );
      const existingGrid = get().detectedDraftGrids[key];
      const existingSingleRow = Boolean(get().detectedGridSingleRowKeys[key]);
      const existingSingleCard = Boolean(get().detectedGridSingleCardKeys[key]);
      const lowConfidenceWithExisting = existingGrid != null && detected.confidence < 0.45;
      const modeCols = detected.cols || (detected.mode === "right_deck" ? 5 : 8);
      const isSingleCard = packCount === 1;
      const isSingleRow = packCount !== undefined && packCount <= modeCols;
      const preserveExistingMultiRow =
        !force &&
        existingGrid != null &&
        !existingSingleRow &&
        detected.mode === get().draftCalibration.activeMode &&
        packCount !== undefined &&
        packCount < 8;
      const preserveMultiCardDx =
        isSingleCard && existingGrid != null && !existingSingleCard;
      const preserveMultiRowDy =
        isSingleRow && existingGrid != null && !existingSingleRow;
      const storedGrid = {
        ...detected,
        dx: preserveMultiCardDx ? existingGrid.dx : detected.dx,
        dy: preserveMultiRowDy ? existingGrid.dy : detected.dy,
      };
      const nextSingleRow = isSingleRow && !preserveMultiRowDy;
      const nextSingleCard = isSingleCard && !preserveMultiCardDx;
      const prevCal = get().draftCalibration;
      const canFlipMode =
        detected.confidence >= 0.45 && prevCal.activeMode !== detected.mode;
      const nextCal: DraftGridCalibration = canFlipMode
        ? { ...prevCal, activeMode: detected.mode }
        : prevCal;
      const skipGridReplace = lowConfidenceWithExisting || preserveExistingMultiRow;
      set((state) => ({
        detectedDraftGrids: skipGridReplace
          ? state.detectedDraftGrids
          : { ...state.detectedDraftGrids, [key]: storedGrid },
        detectedGridSingleRowKeys: skipGridReplace
          ? state.detectedGridSingleRowKeys
          : { ...state.detectedGridSingleRowKeys, [key]: nextSingleRow },
        detectedGridSingleCardKeys: skipGridReplace
          ? state.detectedGridSingleCardKeys
          : { ...state.detectedGridSingleCardKeys, [key]: nextSingleCard },
        useDetectedGrid: true,
        draftCalibration: nextCal,
      }));
      if (canFlipMode) {
        localLayoutRev += 1;
        void saveDraftCalibration(nextCal);
      }
      return skipGridReplace ? existingGrid : storedGrid;
    } catch {
      return null;
    } finally {
      set((state) => ({
        detectingDraftGrid: false,
        draftVisualMatchNonce: force
          ? state.draftVisualMatchNonce + 1
          : state.draftVisualMatchNonce,
      }));
    }
  },

  clearDetectedDraftGrid: () => set({ useDetectedGrid: false }),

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

  setLimitedDeckPanel: (patch) => {
    localLayoutRev += 1;
    const next: OverlayLayoutConfig = {
      ...get().overlayLayout,
      limitedDeckPanel: {
        ...get().overlayLayout.limitedDeckPanel,
        ...patch,
      },
    };
    set({ overlayLayout: next });
    void saveOverlayLayout(next);
  },

  resetPanelAnchors: () => {
    localLayoutRev += 1;
    const defaults = createDefaultOverlayLayout();
    const cur = get().overlayLayout;
    const next: OverlayLayoutConfig = {
      ...defaults,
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
      const migrated = migrateDraftCalibration(cal);
      set((state) => ({
        draftCalibration: migrated.calibration ?? state.draftCalibration,
        overlayLayout: layout ?? state.overlayLayout,
      }));
      requestHotzoneResync();
      if (migrated.changed && migrated.calibration) {
        void saveDraftCalibration(migrated.calibration);
      }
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

  applyDraftCalibrationFromEvent: (cal) => {
    localLayoutRev += 1;
    const migrated = migrateDraftCalibration(cal);
    set({ draftCalibration: migrated.calibration ?? cal });
    if (migrated.changed && migrated.calibration) {
      void saveDraftCalibration(migrated.calibration);
    }
  },
  applyOverlayLayoutFromEvent: (layout) => {
    // #14-4：跨窗口事件也要 bump 本地版本号，避免慢水合覆盖较新事件。
    localLayoutRev += 1;
    set({ overlayLayout: layout });
    requestHotzoneResync();
  },
}));
