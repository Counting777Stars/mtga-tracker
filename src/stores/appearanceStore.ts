import { create } from "zustand";
import {
  applyOverlayPreset,
  OVERLAY_APPEARANCE_DEFAULTS,
  resolveOverlayAppearance,
  withAppearancePreset,
} from "@/lib/overlayAppearance";
import { getOverlayAppearance, saveOverlayAppearance } from "@/lib/tauri";
import type { AppearancePreset, OverlayAppearance } from "@/types/tracker";

let saveTimer: number | null = null;
let localRev = 0;

interface AppearanceState {
  appearance: OverlayAppearance;
  hydrated: boolean;
  hydrateAppearance: () => Promise<OverlayAppearance>;
  applyAppearanceFromEvent: (raw: unknown) => void;
  setAppearance: (patch: Partial<OverlayAppearance>) => void;
  setPreset: (preset: Exclude<AppearancePreset, "custom">) => void;
  resetAppearance: () => void;
}

/** 外观改动高频（滑杆），合并 80ms 再落库；落库结果以 Rust clamp 后为准不回流覆盖本地。 */
function schedulePersist(read: () => OverlayAppearance) {
  if (typeof window === "undefined") {
    return;
  }
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
  }
  saveTimer = window.setTimeout(() => {
    saveTimer = null;
    void saveOverlayAppearance(read());
  }, 80);
}

export const useAppearanceStore = create<AppearanceState>((set, get) => ({
  appearance: OVERLAY_APPEARANCE_DEFAULTS,
  hydrated: false,

  hydrateAppearance: async () => {
    const startRev = localRev;
    try {
      const saved = await getOverlayAppearance();
      if (saved && localRev === startRev) {
        const next = resolveOverlayAppearance(saved);
        set({ appearance: next, hydrated: true });
        return next;
      }
    } catch {
      // standalone/browser fallback: keep defaults
    }
    set({ hydrated: true });
    return get().appearance;
  },

  applyAppearanceFromEvent: (raw) => {
    set({ appearance: resolveOverlayAppearance(raw), hydrated: true });
  },

  setAppearance: (patch) => {
    localRev += 1;
    const next = withAppearancePreset(get().appearance, patch);
    set({ appearance: next, hydrated: true });
    schedulePersist(() => get().appearance);
  },

  setPreset: (preset) => {
    localRev += 1;
    set({ appearance: applyOverlayPreset(preset), hydrated: true });
    schedulePersist(() => get().appearance);
  },

  resetAppearance: () => {
    localRev += 1;
    set({ appearance: OVERLAY_APPEARANCE_DEFAULTS, hydrated: true });
    schedulePersist(() => get().appearance);
  },
}));
