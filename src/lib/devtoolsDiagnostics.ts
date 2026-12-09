import type { DevtoolsEvent } from "@/lib/devtoolsTelemetry";

/**
 * Phase A2：AI-Ready 脱敏诊断包（Issue #28 Mutual Go）。
 *
 * - **字段白名单**构造（不是黑名单排除）：只输出明确列出的字段；
 * - 不包含本机绝对路径 / `Player.log` 原文 / token / `AppError.stack`；
 * - 输出 Markdown（便于粘贴 Issue）与 JSON（便于程序化分析）。
 */

export interface DiagnosticsEnvironment {
  locale: string;
  developerMode: boolean;
  overlayOpen: boolean;
  scene: "match" | "draft";
  dataMode: "live" | "mock";
}

export interface DiagnosticsStateSummary {
  inMatch: boolean;
  turnNumber: number;
  formatLabel: string;
  playerLibraryCount: number;
  opponentPlayedCount: number;
  opponentRevealedCount: number;
}

export interface BuildDiagnosticsInput {
  generatedAt: string;
  environment: DiagnosticsEnvironment;
  stateSummary: DiagnosticsStateSummary;
  events: DevtoolsEvent[];
  /** 仅错误 code/message 摘要，禁止传 stack。 */
  recentErrors?: string[];
  maxEvents?: number;
}

export interface DiagnosticsBundle {
  markdown: string;
  json: string;
}

const PATH_PATTERNS = [
  /[A-Za-z]:\\[^\s"'`,;)]+/g,
  /\/(?:Users|home)\/[^\s"'`,;)]+/g,
];
const LOG_PATTERN = /Player(?:-prev)?\.log/gi;
const TOKEN_PATTERN = /\b(?:gh[opusr]_[A-Za-z0-9]{20,}|Bearer\s+[A-Za-z0-9._\-]+)/g;

/** 脱敏：路径 / Player.log / token 一律替换为占位符（幂等）。 */
export function sanitizeDiagnosticsText(text: string): string {
  let next = text;
  for (const pattern of PATH_PATTERNS) {
    next = next.replace(pattern, "<redacted-path>");
  }
  next = next.replace(LOG_PATTERN, "<redacted-log>");
  next = next.replace(TOKEN_PATTERN, "<redacted-token>");
  return next;
}

function sanitizeOptional(value: string | undefined): string | undefined {
  return value === undefined ? undefined : sanitizeDiagnosticsText(value);
}

function sanitizeEvent(event: DevtoolsEvent): DevtoolsEvent {
  return {
    id: event.id,
    time: event.time,
    category: event.category,
    action: sanitizeDiagnosticsText(event.action),
    detail: sanitizeOptional(event.detail),
  };
}

/** 用白名单组装诊断包。 */
export function buildDiagnosticsBundle(
  input: BuildDiagnosticsInput
): DiagnosticsBundle {
  const maxEvents = input.maxEvents ?? 30;
  const recentEvents = input.events
    .slice(0, maxEvents)
    .map((event) => sanitizeEvent(event));
  const environment: DiagnosticsEnvironment = {
    locale: sanitizeDiagnosticsText(input.environment.locale),
    developerMode: input.environment.developerMode,
    overlayOpen: input.environment.overlayOpen,
    scene: input.environment.scene,
    dataMode: input.environment.dataMode,
  };
  const stateSummary: DiagnosticsStateSummary = {
    inMatch: input.stateSummary.inMatch,
    turnNumber: input.stateSummary.turnNumber,
    formatLabel: sanitizeDiagnosticsText(input.stateSummary.formatLabel),
    playerLibraryCount: input.stateSummary.playerLibraryCount,
    opponentPlayedCount: input.stateSummary.opponentPlayedCount,
    opponentRevealedCount: input.stateSummary.opponentRevealedCount,
  };
  const recentErrors = (input.recentErrors ?? []).map((error) =>
    sanitizeDiagnosticsText(error)
  );

  const jsonPayload = {
    generatedAt: input.generatedAt,
    environment,
    stateSummary,
    recentErrors,
    events: recentEvents,
  };

  const lines: string[] = [
    "# MTGA Tracker · DevTools Diagnostics",
    "",
    `- generatedAt: ${sanitizeDiagnosticsText(input.generatedAt)}`,
    `- locale: ${environment.locale}`,
    `- developerMode: ${environment.developerMode}`,
    `- overlay: ${environment.overlayOpen ? "shown" : "hidden"}`,
    `- scene: ${environment.scene}`,
    `- dataMode: ${environment.dataMode}`,
    "",
    "## State Summary",
    "",
    "| field | value |",
    "| --- | --- |",
    `| inMatch | ${stateSummary.inMatch} |`,
    `| turnNumber | ${stateSummary.turnNumber} |`,
    `| formatLabel | ${stateSummary.formatLabel} |`,
    `| playerLibraryCount | ${stateSummary.playerLibraryCount} |`,
    `| opponentPlayedCount | ${stateSummary.opponentPlayedCount} |`,
    `| opponentRevealedCount | ${stateSummary.opponentRevealedCount} |`,
    "",
    `## Recent Events (${recentEvents.length})`,
    "",
    "| time | category | action | detail |",
    "| --- | --- | --- | --- |",
  ];
  for (const event of recentEvents) {
    lines.push(
      `| ${new Date(event.time).toISOString()} | ${event.category} | ${event.action} | ${
        event.detail ?? ""
      } |`
    );
  }
  if (recentErrors.length > 0) {
    lines.push("", "## Recent Errors", "");
    for (const error of recentErrors) {
      lines.push(`- ${error}`);
    }
  }
  lines.push("");

  return {
    markdown: lines.join("\n"),
    json: JSON.stringify(jsonPayload, null, 2),
  };
}
