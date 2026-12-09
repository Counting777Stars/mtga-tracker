import type {
  AppearancePreset,
  OverlayAppearance,
  OverlayTheme,
} from "@/types/tracker";

/** Phase 3d-3：外观默认值（与 Rust `OverlayAppearance::default()` 对齐）。 */
export const OVERLAY_APPEARANCE_DEFAULTS: OverlayAppearance = {
  preset: "standard",
  cardScale: 1.0,
  fontScale: 1.0,
  panelWidth: 270,
  panelOpacity: 0.82,
  theme: "dark-glass",
  fontColor: "#F8FAFC",
  accentColor: "#38BDF8",
};

export const OVERLAY_APPEARANCE_LIMITS = {
  cardScale: { min: 0.8, max: 1.35 },
  fontScale: { min: 0.85, max: 1.3 },
  panelWidth: { min: 230, max: 340 },
  panelOpacity: { min: 0.45, max: 0.96 },
} as const;

export const OVERLAY_PRESETS: Record<
  Exclude<AppearancePreset, "custom">,
  OverlayAppearance
> = {
  compact: {
    ...OVERLAY_APPEARANCE_DEFAULTS,
    preset: "compact",
    cardScale: 0.88,
    fontScale: 0.9,
    panelWidth: 230,
    panelOpacity: 0.8,
  },
  standard: { ...OVERLAY_APPEARANCE_DEFAULTS, preset: "standard" },
  large: {
    ...OVERLAY_APPEARANCE_DEFAULTS,
    preset: "large",
    cardScale: 1.18,
    fontScale: 1.15,
    panelWidth: 320,
    panelOpacity: 0.88,
  },
};

const PRESETS: AppearancePreset[] = ["compact", "standard", "large", "custom"];
const THEMES: OverlayTheme[] = ["dark-glass", "pure-dark", "high-contrast"];
const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

interface ThemePalette {
  /** 面板底色 RGB（透明度由 panelOpacity 叠加）。 */
  panelRgb: [number, number, number];
  textSecondary: string;
  borderHairline: string;
}

const THEME_PALETTES: Record<OverlayTheme, ThemePalette> = {
  "dark-glass": { panelRgb: [20, 22, 27], textSecondary: "#9CA3AF", borderHairline: "rgba(255, 255, 255, 0.08)" },
  "pure-dark": { panelRgb: [10, 11, 14], textSecondary: "#A1A1AA", borderHairline: "rgba(255, 255, 255, 0.10)" },
  "high-contrast": { panelRgb: [0, 0, 0], textSecondary: "#E5E7EB", borderHairline: "rgba(255, 255, 255, 0.35)" },
};

function clampNumber(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

/**
 * 把任意来源（DB/旧版本/mock）的 appearance 规整为合法值（与 Rust 侧同口径）。
 * 非法颜色/枚举回落默认；数值 clamp 到范围；返回新对象（不改入参）。
 */
export function resolveOverlayAppearance(raw: unknown): OverlayAppearance {
  const source = (raw ?? {}) as Partial<OverlayAppearance>;
  const defaults = OVERLAY_APPEARANCE_DEFAULTS;
  const preset = PRESETS.includes(source.preset as AppearancePreset)
    ? (source.preset as AppearancePreset)
    : defaults.preset;
  const theme = THEMES.includes(source.theme as OverlayTheme)
    ? (source.theme as OverlayTheme)
    : defaults.theme;
  return {
    preset,
    cardScale: clampNumber(
      source.cardScale as number,
      OVERLAY_APPEARANCE_LIMITS.cardScale.min,
      OVERLAY_APPEARANCE_LIMITS.cardScale.max,
      defaults.cardScale
    ),
    fontScale: clampNumber(
      source.fontScale as number,
      OVERLAY_APPEARANCE_LIMITS.fontScale.min,
      OVERLAY_APPEARANCE_LIMITS.fontScale.max,
      defaults.fontScale
    ),
    panelWidth: clampNumber(
      source.panelWidth as number,
      OVERLAY_APPEARANCE_LIMITS.panelWidth.min,
      OVERLAY_APPEARANCE_LIMITS.panelWidth.max,
      defaults.panelWidth
    ),
    panelOpacity: clampNumber(
      source.panelOpacity as number,
      OVERLAY_APPEARANCE_LIMITS.panelOpacity.min,
      OVERLAY_APPEARANCE_LIMITS.panelOpacity.max,
      defaults.panelOpacity
    ),
    theme,
    fontColor: HEX_COLOR.test(source.fontColor ?? "")
      ? (source.fontColor as string).toUpperCase()
      : defaults.fontColor,
    accentColor: HEX_COLOR.test(source.accentColor ?? "")
      ? (source.accentColor as string).toUpperCase()
      : defaults.accentColor,
  };
}

/** 用户改动任一视觉参数后，preset 变为 custom（除非本身是某个预设的精确值）。 */
export function withAppearancePreset(
  base: OverlayAppearance,
  patch: Partial<OverlayAppearance>
): OverlayAppearance {
  const merged = resolveOverlayAppearance({ ...base, ...patch });
  if (patch.preset) {
    return merged;
  }
  const matched = (Object.keys(OVERLAY_PRESETS) as (keyof typeof OVERLAY_PRESETS)[]).find(
    (key) => {
      const preset = OVERLAY_PRESETS[key];
      return (
        preset.cardScale === merged.cardScale &&
        preset.fontScale === merged.fontScale &&
        preset.panelWidth === merged.panelWidth &&
        preset.panelOpacity === merged.panelOpacity &&
        preset.theme === merged.theme &&
        preset.fontColor === merged.fontColor &&
        preset.accentColor === merged.accentColor
      );
    }
  );
  return { ...merged, preset: matched ?? "custom" };
}

export function applyOverlayPreset(
  preset: Exclude<AppearancePreset, "custom">
): OverlayAppearance {
  return { ...OVERLAY_PRESETS[preset] };
}

function hexToRgb(hex: string): [number, number, number] {
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

function rgba(rgb: [number, number, number], alpha: number): string {
  return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${alpha.toFixed(2)})`;
}

/**
 * 生成 Overlay 根节点 CSS 变量。故意只覆盖主题/文本/强调/宽度/字号，
 * 不触碰卡图渲染与 Win32 热区（Issue #20 Q4 裁决）。
 */
export function overlayAppearanceCssVars(
  appearance: OverlayAppearance
): Record<string, string> {
  const resolved = resolveOverlayAppearance(appearance);
  const palette = THEME_PALETTES[resolved.theme];
  const accentRgb = hexToRgb(resolved.accentColor);
  return {
    "--bg-overlay-panel": rgba(palette.panelRgb, resolved.panelOpacity),
    "--text-primary": resolved.fontColor,
    "--text-secondary": palette.textSecondary,
    "--border-hairline": palette.borderHairline,
    "--accent-trick": resolved.accentColor,
    "--accent-trick-soft": rgba(accentRgb, 0.2),
    "--overlay-panel-width": `${resolved.panelWidth}px`,
    "--overlay-font-scale": `${resolved.fontScale}`,
    "--overlay-card-scale": `${resolved.cardScale}`,
  };
}
