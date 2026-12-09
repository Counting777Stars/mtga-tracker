import { create } from "zustand";
import i18n from "@/i18n";
import { setDevtoolsTelemetryEnabled } from "@/lib/devtoolsTelemetry";
import { getAppPreferences, setAppPreferences } from "@/lib/tauri";
import type { AppPreferences, Locale } from "@/types/tracker";

let localPrefsRev = 0;
let pendingSaveCount = 0;
let saveQueue: Promise<void> = Promise.resolve();

interface SettingsState {
  locale: Locale;
  preferredArtLang: "zh" | "en";
  showOverlayOnStart: boolean;
  developerMode: boolean;
  hydrated: boolean;
  hydratePreferences: () => Promise<AppPreferences>;
  applyPreferencesFromEvent: (prefs: AppPreferences) => void;
  setLocale: (locale: Locale) => void;
  setPreferredArtLang: (lang: "zh" | "en") => void;
  setShowOverlayOnStart: (enabled: boolean) => void;
  setDeveloperMode: (enabled: boolean) => void;
}

function enqueuePreferencePersist(
  readLatest: () => AppPreferences,
  applyCanonical: (prefs: AppPreferences) => void
) {
  pendingSaveCount += 1;
  saveQueue = saveQueue
    .then(async () => {
      const snapshot = readLatest();
      const saved = await setAppPreferences(snapshot);
      applyCanonical(saved);
    })
    .catch(() => {
      // Errors are surfaced on explicit user actions; keep queue flowing.
    })
    .finally(() => {
      pendingSaveCount = Math.max(0, pendingSaveCount - 1);
    });
}

export const useSettingsStore = create<SettingsState>((set, get) => {
  /** 从当前 store 组装完整 AppPreferences（新增字段只需改这里）。 */
  const buildPrefs = (): AppPreferences => ({
    locale: get().locale,
    preferredArtLang: get().preferredArtLang,
    showOverlayOnStart: get().showOverlayOnStart,
    developerMode: get().developerMode,
  });

  const applyPrefs = (prefs: AppPreferences) => {
    if (i18n.language !== prefs.locale) {
      void i18n.changeLanguage(prefs.locale);
    }
    setDevtoolsTelemetryEnabled(prefs.developerMode ?? false);
    set({
      locale: prefs.locale,
      preferredArtLang: prefs.preferredArtLang,
      showOverlayOnStart: prefs.showOverlayOnStart ?? false,
      developerMode: prefs.developerMode ?? false,
      hydrated: true,
    });
  };

  const persistCurrent = () => {
    enqueuePreferencePersist(buildPrefs, (saved) => {
      if (pendingSaveCount <= 1) {
        if (i18n.language !== saved.locale) {
          void i18n.changeLanguage(saved.locale);
        }
        set({
          locale: saved.locale,
          preferredArtLang: saved.preferredArtLang,
          showOverlayOnStart: saved.showOverlayOnStart ?? false,
          developerMode: saved.developerMode ?? false,
        });
      }
    });
  };

  return {
    locale: "zh-CN",
    preferredArtLang: "zh",
    showOverlayOnStart: false,
    developerMode: false,
    hydrated: false,

    hydratePreferences: async () => {
      const startRev = localPrefsRev;
      try {
        const prefs = await getAppPreferences();
        if (prefs && localPrefsRev === startRev) {
          applyPrefs(prefs);
          return prefs;
        }
      } catch {
        // Fall back to defaults in standalone/browser mode
      }
      set({ hydrated: true });
      return buildPrefs();
    },

    applyPreferencesFromEvent: (prefs) => {
      if (pendingSaveCount > 0) {
        return;
      }
      applyPrefs(prefs);
    },

    setLocale: (locale) => {
      localPrefsRev += 1;
      void i18n.changeLanguage(locale);
      set({ locale, hydrated: true });
      persistCurrent();
    },

    setPreferredArtLang: (preferredArtLang) => {
      localPrefsRev += 1;
      set({ preferredArtLang, hydrated: true });
      persistCurrent();
    },

    setShowOverlayOnStart: (enabled) => {
      localPrefsRev += 1;
      set({ showOverlayOnStart: enabled });
      persistCurrent();
    },

    setDeveloperMode: (enabled) => {
      localPrefsRev += 1;
      setDevtoolsTelemetryEnabled(enabled);
      set({ developerMode: enabled });
      persistCurrent();
    },
  };
});
