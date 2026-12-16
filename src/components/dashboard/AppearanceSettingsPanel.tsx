import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  OVERLAY_APPEARANCE_LIMITS,
  overlayAppearanceCssVars,
} from "@/lib/overlayAppearance";
import type {
  AppearancePreset,
  OverlayAppearance,
  OverlayTheme,
} from "@/types/tracker";

interface AppearanceSettingsPanelProps {
  appearance: OverlayAppearance;
  onPatch: (patch: Partial<OverlayAppearance>) => void;
  onPreset: (preset: Exclude<AppearancePreset, "custom">) => void;
  onReset: () => void;
}

const THEME_KEYS: { theme: OverlayTheme; labelKey: string }[] = [
  { theme: "dark-glass", labelKey: "settings.appearance.themeDarkGlass" },
  { theme: "pure-dark", labelKey: "settings.appearance.themePureDark" },
  { theme: "high-contrast", labelKey: "settings.appearance.themeHighContrast" },
];

const PRESET_KEYS: { preset: Exclude<AppearancePreset, "custom">; labelKey: string }[] = [
  { preset: "compact", labelKey: "settings.appearance.compact" },
  { preset: "standard", labelKey: "settings.appearance.standard" },
  { preset: "large", labelKey: "settings.appearance.large" },
];

function RangeRow({
  label,
  value,
  min,
  max,
  step,
  format,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (value: number) => string;
  onChange: (value: number) => void;
}) {
  return (
    <label className="flex flex-col gap-1.5 text-xs text-text-secondary">
      <span className="flex items-center justify-between">
        <span>{label}</span>
        <span className="font-semibold tabular-nums text-text-primary">
          {format(value)}
        </span>
      </span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        className="accent-accent-trick"
      />
    </label>
  );
}

export function AppearanceSettingsPanel({
  appearance,
  onPatch,
  onPreset,
  onReset,
}: AppearanceSettingsPanelProps) {
  const { t } = useTranslation();
  const previewStyle = overlayAppearanceCssVars(appearance) as CSSProperties;

  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_240px]">
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-2">
          {PRESET_KEYS.map((item) => (
            <button
              key={item.preset}
              type="button"
              onClick={() => onPreset(item.preset)}
              className={`rounded-lg border px-3 py-1.5 text-xs transition duration-180 ease-hdt-ease ${
                appearance.preset === item.preset
                  ? "border-accent-trick/40 bg-accent-trick/15 font-medium text-accent-trick"
                  : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
              }`}
            >
              {t(item.labelKey)}
            </button>
          ))}
          <button
            type="button"
            onClick={onReset}
            className="rounded-lg border border-hairline bg-card-bar px-3 py-1.5 text-xs text-text-secondary hover:text-text-primary"
          >
            {t("settings.appearance.reset")}
          </button>
          {appearance.preset === "custom" && (
            <span className="rounded-full bg-accent-pro/15 px-2 py-0.5 text-[11px] text-accent-pro">
              {t("settings.appearance.custom")}
            </span>
          )}
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <RangeRow
            label={t("settings.appearance.cardScale")}
            value={appearance.cardScale}
            min={OVERLAY_APPEARANCE_LIMITS.cardScale.min}
            max={OVERLAY_APPEARANCE_LIMITS.cardScale.max}
            step={0.01}
            format={(value) => `${value.toFixed(2)}x`}
            onChange={(cardScale) => onPatch({ cardScale })}
          />
          <RangeRow
            label={t("settings.appearance.fontScale")}
            value={appearance.fontScale}
            min={OVERLAY_APPEARANCE_LIMITS.fontScale.min}
            max={OVERLAY_APPEARANCE_LIMITS.fontScale.max}
            step={0.01}
            format={(value) => `${value.toFixed(2)}x`}
            onChange={(fontScale) => onPatch({ fontScale })}
          />
          <RangeRow
            label={t("settings.appearance.panelWidth")}
            value={appearance.panelWidth}
            min={OVERLAY_APPEARANCE_LIMITS.panelWidth.min}
            max={OVERLAY_APPEARANCE_LIMITS.panelWidth.max}
            step={1}
            format={(value) => `${Math.round(value)}px`}
            onChange={(panelWidth) => onPatch({ panelWidth })}
          />
          <RangeRow
            label={t("settings.appearance.panelOpacity")}
            value={appearance.panelOpacity}
            min={OVERLAY_APPEARANCE_LIMITS.panelOpacity.min}
            max={OVERLAY_APPEARANCE_LIMITS.panelOpacity.max}
            step={0.01}
            format={(value) => `${Math.round(value * 100)}%`}
            onChange={(panelOpacity) => onPatch({ panelOpacity })}
          />
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5 text-xs text-text-secondary">
            <span>{t("settings.appearance.theme")}</span>
            <div className="flex flex-wrap gap-2">
              {THEME_KEYS.map((item) => (
                <button
                  key={item.theme}
                  type="button"
                  onClick={() => onPatch({ theme: item.theme })}
                  className={`rounded-lg border px-2.5 py-1 text-[11px] transition duration-180 ease-hdt-ease ${
                    appearance.theme === item.theme
                      ? "border-accent-trick/40 bg-accent-trick/15 text-accent-trick"
                      : "border-hairline bg-card-bar text-text-secondary hover:text-text-primary"
                  }`}
                >
                  {t(item.labelKey)}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 text-xs text-text-secondary">
            <label className="flex items-center justify-between gap-2">
              <span>{t("settings.appearance.fontColor")}</span>
              <input
                type="color"
                value={appearance.fontColor}
                onChange={(event) => onPatch({ fontColor: event.target.value })}
                className="h-7 w-10 cursor-pointer rounded border border-hairline bg-transparent"
              />
            </label>
            <label className="flex items-center justify-between gap-2">
              <span>{t("settings.appearance.accentColor")}</span>
              <input
                type="color"
                value={appearance.accentColor}
                onChange={(event) => onPatch({ accentColor: event.target.value })}
                className="h-7 w-10 cursor-pointer rounded border border-hairline bg-transparent"
              />
            </label>
          </div>
        </div>
      </div>

      <div className="space-y-2">
        <span className="text-xs text-text-secondary">
          {t("settings.appearance.preview")}
        </span>
        <div
          style={previewStyle}
          className="frosted-panel rounded-xl border border-hairline p-2 text-text-primary"
        >
          <div
            className="mb-2 flex items-center justify-between px-1 text-[11px]"
            style={{ fontSize: `${(11 * appearance.fontScale).toFixed(1)}px` }}
          >
            <span className="font-semibold">
              {t("settings.appearance.previewTitle")}
            </span>
            <span className="text-text-secondary">
              {t("settings.appearance.previewLibrary", { count: 24 })}
            </span>
          </div>
          {["W", "U", "B"].map((color, index) => (
            <div
              key={color}
              className="mb-1 flex items-center gap-2 rounded bg-card-bar/90 px-2 py-1.5 text-[11px] last:mb-0"
              style={{
                minHeight: `${Math.round(28 * appearance.cardScale)}px`,
                fontSize: `${(11 * appearance.fontScale).toFixed(1)}px`,
              }}
            >
              <span
                className="h-5 w-px rounded-full"
                style={{ backgroundColor: "var(--accent-trick)" }}
              />
              <span className="truncate">
                {t("settings.appearance.previewRow")} {index + 1}
              </span>
              <span className="ml-auto text-text-secondary tabular-nums">
                ×{index + 1}
              </span>
            </div>
          ))}
        </div>
        <p className="text-[11px] leading-relaxed text-text-secondary">
          {t("settings.appearance.previewHint")}
        </p>
      </div>
    </div>
  );
}

export default AppearanceSettingsPanel;
