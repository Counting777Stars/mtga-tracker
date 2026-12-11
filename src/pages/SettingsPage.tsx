import { useTranslation } from "react-i18next";
import { Settings } from "lucide-react";
import { AppearanceSettingsPanel } from "@/components/dashboard/AppearanceSettingsPanel";
import { ExportSettingsSection } from "@/components/dashboard/ExportSettingsSection";
import { MetaSnapshotPanel } from "@/components/dashboard/MetaSnapshotPanel";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { Locale } from "@/types/tracker";

function ToggleRow({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex items-start justify-between gap-4 rounded-lg border border-hairline bg-card-bar/50 px-3 py-2.5">
      <span className="min-w-0">
        <span className="block text-xs font-medium text-text-primary">
          {label}
        </span>
        {hint && (
          <span className="mt-0.5 block text-[11px] leading-relaxed text-text-secondary">
            {hint}
          </span>
        )}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`mt-0.5 h-5 w-9 shrink-0 rounded-full border transition duration-180 ease-hdt-ease ${
          checked
            ? "border-accent-trick/50 bg-accent-trick/70"
            : "border-hairline bg-white/10"
        }`}
      >
        <span
          className={`block h-4 w-4 rounded-full bg-white transition duration-180 ease-hdt-ease ${
            checked ? "translate-x-4" : "translate-x-0.5"
          }`}
        />
      </button>
    </label>
  );
}

export function SettingsPage() {
  const { t } = useTranslation();
  const appearance = useAppearanceStore((s) => s.appearance);
  const setAppearance = useAppearanceStore((s) => s.setAppearance);
  const setPreset = useAppearanceStore((s) => s.setPreset);
  const resetAppearance = useAppearanceStore((s) => s.resetAppearance);

  const locale = useSettingsStore((s) => s.locale);
  const setLocale = useSettingsStore((s) => s.setLocale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const setPreferredArtLang = useSettingsStore((s) => s.setPreferredArtLang);
  const showOverlayOnStart = useSettingsStore((s) => s.showOverlayOnStart);
  const setShowOverlayOnStart = useSettingsStore((s) => s.setShowOverlayOnStart);
  const autoShowOnMatch = useSettingsStore((s) => s.autoShowOnMatch);
  const setAutoShowOnMatch = useSettingsStore((s) => s.setAutoShowOnMatch);
  const developerMode = useSettingsStore((s) => s.developerMode);
  const setDeveloperMode = useSettingsStore((s) => s.setDeveloperMode);

  const followFocus = useLayoutStore((s) => s.overlayLayout.followFocus);
  const setFollowFocus = useLayoutStore((s) => s.setFollowFocus);

  return (
    <div className="space-y-6">
      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <h2 className="flex items-center gap-2 text-sm font-semibold text-text-primary">
          <Settings className="h-4 w-4 text-accent-trick" />
          {t("settings.title")}
        </h2>
        <p className="mt-1 text-xs text-text-secondary">
          {t("settings.subtitle")}
        </p>
      </section>

      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <h3 className="mb-3 text-sm font-semibold text-text-primary">
          {t("settings.appearance.title")}
        </h3>
        <AppearanceSettingsPanel
          appearance={appearance}
          onPatch={setAppearance}
          onPreset={setPreset}
          onReset={resetAppearance}
        />
      </section>

      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <h3 className="mb-3 text-sm font-semibold text-text-primary">
          {t("settings.behavior.title")}
        </h3>
        <div className="grid gap-2 lg:grid-cols-2">
          <ToggleRow
            label={t("settings.behavior.followFocus")}
            hint={t("settings.behavior.followFocusHint")}
            checked={followFocus}
            onChange={setFollowFocus}
          />
          <ToggleRow
            label={t("settings.behavior.showOverlayOnStart")}
            hint={t("settings.behavior.showOverlayOnStartHint")}
            checked={showOverlayOnStart}
            onChange={setShowOverlayOnStart}
          />
          <ToggleRow
            label={t("settings.behavior.autoShowOnMatch")}
            hint={t("settings.behavior.autoShowOnMatchHint")}
            checked={autoShowOnMatch}
            onChange={setAutoShowOnMatch}
          />
          <div className="flex items-center justify-between rounded-lg border border-hairline bg-card-bar/50 px-3 py-2.5">
            <span className="text-xs font-medium text-text-primary">
              {t("settings.behavior.locale")}
            </span>
            <div className="flex gap-1">
              {(["zh-CN", "en-US"] as Locale[]).map((item) => (
                <button
                  key={item}
                  type="button"
                  onClick={() => setLocale(item)}
                  className={`rounded px-2 py-1 text-[11px] ${
                    locale === item
                      ? "bg-accent-trick/15 text-accent-trick"
                      : "text-text-secondary hover:text-text-primary"
                  }`}
                >
                  {item === "zh-CN" ? "中文" : "English"}
                </button>
              ))}
            </div>
          </div>
          <div className="flex items-center justify-between rounded-lg border border-hairline bg-card-bar/50 px-3 py-2.5">
            <span className="text-xs font-medium text-text-primary">
              {t("settings.behavior.artLanguage")}
            </span>
            <div className="flex gap-1">
              {(["zh", "en"] as const).map((item) => (
                <button
                  key={item}
                  type="button"
                  onClick={() => setPreferredArtLang(item)}
                  className={`rounded px-2 py-1 text-[11px] ${
                    preferredArtLang === item
                      ? "bg-accent-trick/15 text-accent-trick"
                      : "text-text-secondary hover:text-text-primary"
                  }`}
                >
                  {item === "zh" ? "中文" : "English"}
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>

      <ExportSettingsSection />

      {/* 4B-3：正式设置页也提供 Meta 快照状态/立即更新/自定义 URL 入口。 */}
      <MetaSnapshotPanel />

      <section className="rounded-xl border border-hairline bg-surface/70 p-4">
        <h3 className="mb-3 text-sm font-semibold text-text-primary">
          {t("settings.devMode")}
        </h3>
        <ToggleRow
          label={t("settings.devModeLabel")}
          hint={t("settings.devModeHint")}
          checked={developerMode}
          onChange={setDeveloperMode}
        />
      </section>
    </div>
  );
}
