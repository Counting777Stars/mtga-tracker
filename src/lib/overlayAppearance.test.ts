import { describe, expect, it } from "vitest";
import {
  OVERLAY_APPEARANCE_DEFAULTS,
  OVERLAY_PRESETS,
  applyOverlayPreset,
  overlayAppearanceCssVars,
  resolveOverlayAppearance,
  withAppearancePreset,
} from "./overlayAppearance";

describe("resolveOverlayAppearance", () => {
  it("空/非法输入回落到默认值", () => {
    expect(resolveOverlayAppearance(undefined)).toEqual(
      OVERLAY_APPEARANCE_DEFAULTS
    );
    const broken = resolveOverlayAppearance({
      preset: "huge",
      theme: "neon",
      fontColor: "red",
      accentColor: "#12zz34",
      cardScale: Number.NaN,
    });
    expect(broken).toEqual(OVERLAY_APPEARANCE_DEFAULTS);
  });

  it("数值越界被 clamp（与 Rust 同口径）", () => {
    const resolved = resolveOverlayAppearance({
      cardScale: 9,
      fontScale: 0.1,
      panelWidth: 999,
      panelOpacity: 0,
    });
    expect(resolved.cardScale).toBe(1.35);
    expect(resolved.fontScale).toBe(0.85);
    expect(resolved.panelWidth).toBe(340);
    expect(resolved.panelOpacity).toBe(0.45);
  });

  it("合法 HEX 大写化，自定义宽度/透明度保留", () => {
    const resolved = resolveOverlayAppearance({
      fontColor: "#f8fafc",
      accentColor: "#38bdf8",
      panelWidth: 300,
      panelOpacity: 0.9,
    });
    expect(resolved.fontColor).toBe("#F8FAFC");
    expect(resolved.accentColor).toBe("#38BDF8");
    expect(resolved.panelWidth).toBe(300);
    expect(resolved.panelOpacity).toBe(0.9);
  });
});

describe("withAppearancePreset / applyOverlayPreset", () => {
  it("套用预设得到对应值且 preset 保持预签名", () => {
    const large = applyOverlayPreset("large");
    expect(large.preset).toBe("large");
    expect(large.cardScale).toBe(OVERLAY_PRESETS.large.cardScale);
  });

  it("只改 theme / fontColor / accentColor 也判定为 custom", () => {
    const base = applyOverlayPreset("standard");
    expect(withAppearancePreset(base, { theme: "high-contrast" }).preset).toBe(
      "custom"
    );
    expect(
      withAppearancePreset(base, { fontColor: "#FF0000" }).preset
    ).toBe("custom");
    expect(
      withAppearancePreset(base, { accentColor: "#00FF00" }).preset
    ).toBe("custom");
  });

  it("手动改参数后 preset 变 custom；改回预设置时恢复预签名", () => {
    const base = applyOverlayPreset("standard");
    const custom = withAppearancePreset(base, { cardScale: 1.1 });
    expect(custom.preset).toBe("custom");
    const backToStandard = withAppearancePreset(custom, {
      cardScale: OVERLAY_PRESETS.standard.cardScale,
    });
    expect(backToStandard.preset).toBe("standard");
  });
});

describe("overlayAppearanceCssVars", () => {
  it("输出主题/文本/强调/宽度/字号变量", () => {
    const vars = overlayAppearanceCssVars({
      ...OVERLAY_APPEARANCE_DEFAULTS,
      panelWidth: 300,
      panelOpacity: 0.5,
      fontScale: 1.2,
      accentColor: "#FF0000",
    });
    expect(vars["--bg-overlay-panel"]).toBe("rgba(20, 22, 27, 0.50)");
    expect(vars["--overlay-panel-width"]).toBe("300px");
    expect(vars["--overlay-font-scale"]).toBe("1.2");
    expect(vars["--overlay-card-scale"]).toBe("1");
    expect(vars["--accent-trick"]).toBe("#FF0000");
    expect(vars["--accent-trick-soft"]).toBe("rgba(255, 0, 0, 0.20)");
  });

  it("high-contrast 主题使用黑底与更强边框", () => {
    const vars = overlayAppearanceCssVars({
      ...OVERLAY_APPEARANCE_DEFAULTS,
      theme: "high-contrast",
      panelOpacity: 0.96,
    });
    expect(vars["--bg-overlay-panel"]).toBe("rgba(0, 0, 0, 0.96)");
    expect(vars["--border-hairline"]).toBe("rgba(255, 255, 255, 0.35)");
  });
});
