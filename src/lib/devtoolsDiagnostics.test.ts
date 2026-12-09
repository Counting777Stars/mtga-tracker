import { describe, expect, it } from "vitest";
import {
  buildDiagnosticsBundle,
  sanitizeDiagnosticsText,
  type DiagnosticsEnvironment,
  type DiagnosticsStateSummary,
} from "./devtoolsDiagnostics";
import type { DevtoolsEvent } from "./devtoolsTelemetry";

const environment: DiagnosticsEnvironment = {
  locale: "zh-CN",
  developerMode: true,
  overlayOpen: true,
  scene: "match",
  dataMode: "mock",
};

const stateSummary: DiagnosticsStateSummary = {
  inMatch: true,
  turnNumber: 5,
  formatLabel: "限制赛 ·  premier",
  playerLibraryCount: 24,
  opponentPlayedCount: 3,
  opponentRevealedCount: 1,
};

const events: DevtoolsEvent[] = [
  {
    id: 2,
    time: 1_700_000_000_000,
    category: "overlay",
    action: "toggle_overlay",
    detail: "visible=true",
  },
  {
    id: 1,
    time: 1_699_999_999_000,
    category: "ipc",
    action: "dispatch_overlay_mock_control",
    detail: "apply_preset standard_start",
  },
];

describe("sanitizeDiagnosticsText", () => {
  it("脱敏 Windows/Unix 路径、Player.log 与 token", () => {
    const raw = [
      "open C:\\Users\\Player\\AppData\\LocalLow\\Wizards Of The Coast\\MTGA\\Player.log failed",
      "log /Users/someone/Library/Logs/Player.log",
      "auth gho_ABCDEFGHIJKLMNOPQRSTUVWXYZ123456 and Bearer abc.def-ghi",
    ].join(" | ");
    const safe = sanitizeDiagnosticsText(raw);
    expect(safe).not.toContain("C:\\");
    expect(safe).not.toContain("/Users/");
    expect(safe).not.toContain("Player.log");
    expect(safe).not.toContain("gho_");
    expect(safe).not.toContain("Bearer ");
    expect(safe).toContain("<redacted-path>");
    expect(safe).toContain("<redacted-log>");
    expect(safe).toContain("<redacted-token>");
  });

  it("普通文本不受影响且幂等", () => {
    const text = "turn=5 opponentPlayed=3 mock";
    expect(sanitizeDiagnosticsText(text)).toBe(text);
    expect(
      sanitizeDiagnosticsText(sanitizeDiagnosticsText("C:\\temp\\x.log"))
    ).toBe(sanitizeDiagnosticsText("C:\\temp\\x.log"));
  });
});

describe("buildDiagnosticsBundle", () => {
  it("输出 Markdown + JSON，且只包含白名单字段", () => {
    const bundle = buildDiagnosticsBundle({
      generatedAt: "2026-12-09T15:00:00.000Z",
      environment,
      stateSummary,
      events,
      recentErrors: ["AppError IO at C:\\secret\\path\\Player.log"],
      maxEvents: 1,
    });
    expect(bundle.markdown).toContain("# MTGA Tracker · DevTools Diagnostics");
    expect(bundle.markdown).toContain("| turnNumber | 5 |");
    expect(bundle.markdown).not.toContain("C:\\");
    expect(bundle.markdown).not.toContain("Player.log");
    expect(bundle.markdown).not.toContain("Bearer ");

    const parsed = JSON.parse(bundle.json) as Record<string, unknown>;
    expect(Object.keys(parsed).sort()).toEqual(
      ["environment", "events", "generatedAt", "recentErrors", "stateSummary"].sort()
    );
    expect((parsed.events as unknown[]).length).toBe(1);
    expect(bundle.json).not.toContain("C:\\");
    expect(bundle.json).not.toContain("Player.log");
    expect(bundle.json).not.toContain("AppError.stack");
  });

  it("最近事件最多 maxEvents 条（默认 30）", () => {
    const many: DevtoolsEvent[] = Array.from({ length: 50 }, (_, index) => ({
      id: index + 1,
      time: 1_700_000_000_000 + index,
      category: "match",
      action: `event_${index}`,
    }));
    const bundle = buildDiagnosticsBundle({
      generatedAt: "2026-12-09T15:00:00.000Z",
      environment,
      stateSummary,
      events: many,
    });
    const parsed = JSON.parse(bundle.json) as { events: DevtoolsEvent[] };
    expect(parsed.events).toHaveLength(30);
    expect(parsed.events[0].action).toBe("event_0");
  });
});
