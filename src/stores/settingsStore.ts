import { create } from "zustand";
import i18n from "@/i18n";
import { getAppPreferences, setAppPreferences } from "@/lib/tauri";
import type { AppPreferences, Locale } from "@/types/tracker";

let localPrefsRev = 0;
let pendingSaveCount = 0;
let saveQueue: Promise<void> = Promise.resolve();

interface SettingsState {
  locale: Locale;
  preferredArtLang: "zh" | "en";
  hydrated: boolean;
  hydratePreferences: () => Promise<AppPreferences>;
  applyPreferencesFromEvent: (prefs: AppPreferences) => void;
  setLocale: (locale: Locale) => void;
  setPreferredArtLang: (lang: "zh" | "en") => void;
  openManaCapsule: boolean;
  setOpenManaCapsule: (enabled: boolean) => void;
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

export const useSettingsStore = create<SettingsState>((set, get) => ({
  locale: "zh-CN",
  preferredArtLang: "zh",
  openManaCapsule: true,
  hydrated: false,

  hydratePreferences: async () => {
    const startRev = localPrefsRev;
    try {
      const prefs = await getAppPreferences();
      if (prefs && localPrefsRev === startRev) {
        if (i18n.language !== prefs.locale) {
          void i18n.changeLanguage(prefs.locale);
        }
        set({
          locale: prefs.locale,
          preferredArtLang: prefs.preferredArtLang,
          openManaCapsule: prefs.openManaCapsule ?? true,
          hydrated: true,
        });
        return prefs;
      }
    } catch {
      // Fall back to defaults in standalone/browser mode
    }
    set({ hydrated: true });
    return {
      locale: get().locale,
      preferredArtLang: get().preferredArtLang,
      openManaCapsule: get().openManaCapsule,
    };
  },

  applyPreferencesFromEvent: (prefs) => {
    if (pendingSaveCount > 0) {
      return;
    }
    if (i18n.language !== prefs.locale) {
      void i18n.changeLanguage(prefs.locale);
    }
    set({
      locale: prefs.locale,
      preferredArtLang: prefs.preferredArtLang,
      openManaCapsule: prefs.openManaCapsule ?? true,
      hydrated: true,
    });
  },

  setLocale: (locale) => {
    localPrefsRev += 1;
    void i18n.changeLanguage(locale);
    set({ locale, hydrated: true });
    enqueuePreferencePersist(
      () => ({
        locale: get().locale,
        preferredArtLang: get().preferredArtLang,
        openManaCapsule: get().openManaCapsule,
      }),
      (saved) => {
        if (pendingSaveCount <= 1) {
          if (i18n.language !== saved.locale) {
            void i18n.changeLanguage(saved.locale);
          }
          set({
            locale: saved.locale,
            preferredArtLang: saved.preferredArtLang,
            openManaCapsule: saved.openManaCapsule ?? true,
          });
        }
      }
    );
  },

  setPreferredArtLang: (preferredArtLang) => {
    localPrefsRev += 1;
    set({ preferredArtLang, hydrated: true });
    enqueuePreferencePersist(
      () => ({
        locale: get().locale,
        preferredArtLang: get().preferredArtLang,
        openManaCapsule: get().openManaCapsule,
      }),
      (saved) => {
        if (pendingSaveCount <= 1) {
          if (i18n.language !== saved.locale) {
            void i18n.changeLanguage(saved.locale);
          }
          set({
            locale: saved.locale,
            preferredArtLang: saved.preferredArtLang,
            openManaCapsule: saved.openManaCapsule ?? true,
          });
        }
      }
    );
  },

  setOpenManaCapsule: (enabled) => {
    localPrefsRev += 1;
    set({ openManaCapsule: enabled });
    enqueuePreferencePersist(
      () => ({
        locale: get().locale,
        preferredArtLang: get().preferredArtLang,
        openManaCapsule: get().openManaCapsule,
      }),
      (saved) => {
        if (pendingSaveCount <= 1) {
          set({ openManaCapsule: saved.openManaCapsule ?? true });
        }
      }
    );
  },
}));
