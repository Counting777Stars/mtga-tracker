import { create } from "zustand";
import i18n from "@/i18n";
import { setDevtoolsTelemetryEnabled } from "@/lib/devtoolsTelemetry";
import { getAppPreferences, setAppPreferences } from "@/lib/tauri";
import type { AppError, AppPreferences, Locale } from "@/types/tracker";

let localPrefsRev = 0;
let pendingSaveCount = 0;
let saveQueue: Promise<void> = Promise.resolve();
/** 最近一次后端确认的偏好快照，用于保存失败回滚。 */
let lastPersistedPrefs: AppPreferences | null = null;

interface SettingsState {
  locale: Locale;
  preferredArtLang: "zh" | "en";
  showOverlayOnStart: boolean;
  autoShowOnMatch: boolean;
  replayAutoArchive: boolean;
  replayArchiveDir: string | null;
  replayMaxMatches: number;
  replayMaxBytes: number;
  developerMode: boolean;
  hydrated: boolean;
  lastSaveError: AppError | null;
  clearLastSaveError: () => void;
  hydratePreferences: () => Promise<AppPreferences>;
  applyPreferencesFromEvent: (prefs: AppPreferences) => void;
  setLocale: (locale: Locale) => void;
  setPreferredArtLang: (lang: "zh" | "en") => void;
  setShowOverlayOnStart: (enabled: boolean) => void;
  setAutoShowOnMatch: (enabled: boolean) => void;
  setDeveloperMode: (enabled: boolean) => void;
}

function enqueuePreferencePersist(
  readLatest: () => AppPreferences,
  applyCanonical: (prefs: AppPreferences) => void,
  onError: (error: unknown) => void
) {
  pendingSaveCount += 1;
  saveQueue = saveQueue
    .then(async () => {
      const snapshot = readLatest();
      const saved = await setAppPreferences(snapshot);
      lastPersistedPrefs = saved;
      applyCanonical(saved);
    })
    .catch((error: unknown) => {
      // #11：保存失败不再静默吞掉——保留队尾、回滚乐观值并暴露错误给 UI。
      onError(error);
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
    autoShowOnMatch: get().autoShowOnMatch,
    replayAutoArchive: get().replayAutoArchive,
    replayArchiveDir: get().replayArchiveDir,
    replayMaxMatches: get().replayMaxMatches,
    replayMaxBytes: get().replayMaxBytes,
    developerMode: get().developerMode,
  });

  const applyPrefs = (prefs: AppPreferences) => {
    if (i18n.language !== prefs.locale) {
      void i18n.changeLanguage(prefs.locale);
    }
    setDevtoolsTelemetryEnabled(prefs.developerMode ?? false);
    lastPersistedPrefs = prefs;
    set({
      locale: prefs.locale,
      preferredArtLang: prefs.preferredArtLang,
      showOverlayOnStart: prefs.showOverlayOnStart ?? false,
      autoShowOnMatch: prefs.autoShowOnMatch ?? true,
      replayAutoArchive: prefs.replayAutoArchive ?? true,
      replayArchiveDir: prefs.replayArchiveDir ?? null,
      replayMaxMatches: prefs.replayMaxMatches ?? 30,
      replayMaxBytes: prefs.replayMaxBytes ?? 50 * 1024 * 1024,
      developerMode: prefs.developerMode ?? false,
      hydrated: true,
    });
  };

  const persistCurrent = () => {
    enqueuePreferencePersist(
      buildPrefs,
      (saved) => {
        if (pendingSaveCount <= 1) {
          if (i18n.language !== saved.locale) {
            void i18n.changeLanguage(saved.locale);
          }
          set({
            locale: saved.locale,
            preferredArtLang: saved.preferredArtLang,
            showOverlayOnStart: saved.showOverlayOnStart ?? false,
            autoShowOnMatch: saved.autoShowOnMatch ?? true,
            replayAutoArchive: saved.replayAutoArchive ?? true,
            replayArchiveDir: saved.replayArchiveDir ?? null,
            replayMaxMatches: saved.replayMaxMatches ?? 30,
            replayMaxBytes: saved.replayMaxBytes ?? 50 * 1024 * 1024,
            developerMode: saved.developerMode ?? false,
            lastSaveError: null,
          });
        }
      },
      (error) => {
        // 回滚到后端最后确认的偏好，并暴露错误（由 Dashboard ErrorBanner 渲染）。
        if (lastPersistedPrefs) {
          applyPrefs(lastPersistedPrefs);
        }
        const appError =
          error && typeof error === "object" && "code" in error
            ? (error as AppError)
            : {
                code: "UNKNOWN",
                message: error instanceof Error ? error.message : String(error),
                retryable: true,
              };
        set({ lastSaveError: appError });
      }
    );
  };

  return {
    locale: "zh-CN",
    preferredArtLang: "zh",
    showOverlayOnStart: false,
    autoShowOnMatch: true,
    replayAutoArchive: true,
    replayArchiveDir: null,
    replayMaxMatches: 30,
    replayMaxBytes: 50 * 1024 * 1024,
    developerMode: false,
    hydrated: false,
    lastSaveError: null,

    clearLastSaveError: () => set({ lastSaveError: null }),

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
      localPrefsRev += 1;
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

    setAutoShowOnMatch: (enabled) => {
      localPrefsRev += 1;
      set({ autoShowOnMatch: enabled });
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
