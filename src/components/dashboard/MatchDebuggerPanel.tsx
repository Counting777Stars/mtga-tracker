import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Bug,
  ChevronLeft,
  ChevronRight,
  Clipboard,
  RotateCcw,
  Sparkles,
} from "lucide-react";
import { sortDeckEntries } from "@/lib/deckSort";
import { mergeOpponentCards, opponentCardKey } from "@/lib/opponentCards";
import { recordDevtoolsEvent } from "@/lib/devtoolsTelemetry";
import { buildScenarioSnapshot, MATCH_SCENARIOS } from "@/mock/matchScenarios";
import { dispatchOverlayMockControl } from "@/lib/tauri";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { DeckCardEntry } from "@/types/tracker";

interface MatchDebuggerPanelProps {
  onEnsureOverlayOpen: () => void | Promise<void>;
}

function cardName(
  cache: Record<number, { nameZh?: string | null; nameEn: string }>,
  arenaId: number
): string {
  const card = cache[arenaId];
  return card?.nameZh || card?.nameEn || `#${arenaId}`;
}

/**
 * 开发者模式：对局记牌器调试台（Issue #23 / Neon D 轻量版）。
 *
 * 约束（裁决原文）：
 * - 不挂载 `PlayerDeckPanel` / `OpponentPanel`（它们带 DraggableOverlayPanel/Fixed 定位与 Hotzone 注册）；
 * - 只在普通流式容器里用 `sortDeckEntries` / `mergeOpponentCards` 复算，便于对照「后端原始 vs 前端合并」；
 * - Mock 操作仍复用 `dispatchOverlayMockControl` 驱动真实 Overlay 预览；
 * - 零 Rust / 零新依赖 / 不落盘。
 */
export function MatchDebuggerPanel({
  onEnsureOverlayOpen,
}: MatchDebuggerPanelProps) {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const dataMode = useMatchStore((s) => s.dataMode);
  const liveSnapshot = useMatchStore((s) => s.liveSnapshot);
  const mockSnapshot = useMatchStore((s) => s.mockSnapshot);
  const activeSnapshot =
    dataMode === "mock" ? mockSnapshot : liveSnapshot;
  const cardCache = useMatchStore((s) => s.cardCache);
  const [copied, setCopied] = useState(false);
  const [stepIndex, setStepIndex] = useState(0);

  const sortedPlayerDeck = useMemo(
    () => sortDeckEntries(match.playerDeck),
    [match.playerDeck]
  );
  const mergedOpponent = useMemo(
    () =>
      mergeOpponentCards(
        match.opponentPlayed,
        match.opponentHandSlots,
        match.opponentThreats
      ),
    [match.opponentPlayed, match.opponentHandSlots, match.opponentThreats]
  );

  const rawOpponent = activeSnapshot?.opponentPlayed ?? [];
  const rawByName = useMemo(() => {
    const map = new Map<string, number>();
    for (const entry of rawOpponent) {
      const card = cardCache[entry.arenaId];
      const key = card ? opponentCardKey(card) : `arena:${entry.arenaId}`;
      map.set(key, (map.get(key) ?? 0) + entry.initialCount);
    }
    return map;
  }, [rawOpponent, cardCache]);

  const debugState = useMemo(
    () => ({
      dataMode,
      inMatch: match.inMatch,
      turnNumber: match.turnNumber,
      formatLabel: match.formatLabel,
      opponentHandTotal: activeSnapshot?.opponentHandCount ?? 0,
      playerDeck: sortedPlayerDeck.map((entry: DeckCardEntry) => ({
        arenaId: entry.card.arenaId,
        name: entry.card.nameZh || entry.card.nameEn,
        remainingCount: entry.remainingCount,
      })),
      mergedOpponent: mergedOpponent.map((entry) => ({
        arenaId: entry.card.arenaId,
        name: entry.card.nameZh || entry.card.nameEn,
        count: entry.count,
      })),
      rawOpponentPlayed: rawOpponent.map((entry) => ({
        arenaId: entry.arenaId,
        initialCount: entry.initialCount,
        remainingCount: entry.remainingCount,
        justChanged: entry.justChanged ?? null,
      })),
      activeSnapshot,
    }),
    [
      dataMode,
      match.inMatch,
      match.turnNumber,
      match.formatLabel,
      activeSnapshot?.opponentHandCount,
      sortedPlayerDeck,
      mergedOpponent,
      rawOpponent,
      activeSnapshot,
    ]
  );

  /** 应用共享场景（步进器）：本地走真实 adapt 链路 + 跨窗口 apply_preset 同步。 */
  const applyScenario = async (index: number) => {
    const item = MATCH_SCENARIOS[index];
    if (!item) {
      return;
    }
    const snapshot = buildScenarioSnapshot(item.id);
    if (!snapshot) {
      return;
    }
    setStepIndex(index);
    useMatchStore.getState().applyMockSnapshot(snapshot);
    recordDevtoolsEvent("overlay", "apply_scenario", item.id);
    await onEnsureOverlayOpen();
    void dispatchOverlayMockControl({ action: "apply_preset", preset: item.id });
  };

  const handlePrevScenario = () => {
    if (stepIndex > 0) {
      void applyScenario(stepIndex - 1);
    }
  };

  const handleNextScenario = () => {
    if (stepIndex < MATCH_SCENARIOS.length - 1) {
      void applyScenario(stepIndex + 1);
    }
  };

  const handleSimulateDraw = async () => {
    await onEnsureOverlayOpen();
    void dispatchOverlayMockControl({ action: "simulate_draw" });
    useMatchStore.getState().simulateDraw();
  };

  const handleResetMock = () => {
    void dispatchOverlayMockControl({ action: "reset_mock" });
    useMatchStore.getState().resetMockMatch();
    void useMatchStore
      .getState()
      .hydrateMockCards(useSettingsStore.getState().preferredArtLang);
  };

  const handleCopy = () => {
    const text = JSON.stringify(debugState, null, 2);
    const clipboard = typeof navigator !== "undefined" ? navigator.clipboard : undefined;
    if (!clipboard) {
      return;
    }
    void clipboard.writeText(text).then(
      () => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1500);
      },
      () => undefined
    );
  };

  return (
    <section className="space-y-3 rounded-xl border border-hairline bg-card-bar/40 p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2">
            <Bug className="h-4 w-4 text-accent-pro" />
            <h4 className="text-xs font-semibold text-text-primary">
              {t("settings.matchDebugger.title")}
            </h4>
          </div>
          <p className="mt-0.5 text-[11px] leading-relaxed text-text-secondary">
            {t("settings.matchDebugger.desc")}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="rounded-full bg-white/5 px-2 py-0.5 text-[10px] tabular-nums text-text-secondary">
            {t("settings.matchDebugger.turnLabel")}: {match.turnNumber}
          </span>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-1.5 rounded-lg border border-hairline bg-card-bar/50 p-1.5">
        <span className="px-1 text-[10px] text-text-secondary">
          {t("devtools.stepper.label")}
        </span>
        <select
          value={stepIndex}
          onChange={(event) => void applyScenario(Number(event.target.value))}
          className="rounded-md border border-hairline bg-card-bar px-2 py-1 text-[11px] text-text-primary"
        >
          {MATCH_SCENARIOS.map((item, index) => (
            <option key={item.id} value={index}>
              {t(item.labelKey)}
            </option>
          ))}
        </select>
        <button
          type="button"
          onClick={handlePrevScenario}
          disabled={stepIndex === 0}
          className="inline-flex items-center gap-0.5 rounded-md border border-hairline bg-card-bar px-1.5 py-1 text-[11px] text-text-secondary disabled:opacity-40"
        >
          <ChevronLeft className="h-3 w-3" />
          {t("devtools.stepper.prev")}
        </button>
        <button
          type="button"
          onClick={handleNextScenario}
          disabled={stepIndex >= MATCH_SCENARIOS.length - 1}
          className="inline-flex items-center gap-0.5 rounded-md border border-hairline bg-card-bar px-1.5 py-1 text-[11px] text-text-secondary disabled:opacity-40"
        >
          {t("devtools.stepper.next")}
          <ChevronRight className="h-3 w-3" />
        </button>
        <button
          type="button"
          onClick={() => void applyScenario(0)}
          className="inline-flex items-center gap-1 rounded-md border border-hairline bg-card-bar px-1.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          <RotateCcw className="h-3 w-3" />
          {t("devtools.stepper.reset")}
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={handleSimulateDraw}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          <Sparkles className="h-3 w-3 text-accent-picked" />
          {t("settings.matchDebugger.simulateDraw")}
        </button>
        <button
          type="button"
          onClick={handleResetMock}
          className="inline-flex items-center gap-1 rounded-lg border border-hairline bg-card-bar px-2.5 py-1 text-[11px] text-text-secondary hover:text-text-primary"
        >
          <RotateCcw className="h-3 w-3" />
          {t("settings.matchDebugger.resetMock")}
        </button>
      </div>

      <div className="grid gap-3 lg:grid-cols-3">
        <div>
          <div className="mb-1 text-[11px] font-medium text-text-secondary">
            {t("settings.matchDebugger.playerDeck")}
          </div>
          <ul className="max-h-56 space-y-0.5 overflow-y-auto rounded-lg border border-hairline bg-card-bar/70 p-1.5 text-[11px]">
            {sortedPlayerDeck.map((entry) => (
              <li
                key={`p-${entry.card.arenaId}`}
                className="flex items-center justify-between gap-2 rounded px-1 py-0.5 text-text-primary"
              >
                <span className="truncate">
                  {entry.card.nameZh || entry.card.nameEn}
                </span>
                <span className="shrink-0 tabular-nums text-text-secondary">
                  ×{entry.remainingCount}
                </span>
              </li>
            ))}
            {sortedPlayerDeck.length === 0 && (
              <li className="px-1 py-0.5 text-text-secondary">
                {t("settings.matchDebugger.empty")}
              </li>
            )}
          </ul>
        </div>

        <div>
          <div className="mb-1 text-[11px] font-medium text-text-secondary">
            {t("settings.matchDebugger.opponentMerged")}
          </div>
          <ul className="max-h-56 space-y-0.5 overflow-y-auto rounded-lg border border-hairline bg-card-bar/70 p-1.5 text-[11px]">
            {mergedOpponent.map((entry) => {
              const key = opponentCardKey(entry.card);
              const raw = rawByName.get(key);
              const mismatch = raw !== undefined && raw !== entry.count;
              return (
                <li
                  key={`m-${entry.card.arenaId}`}
                  className={`flex items-center justify-between gap-2 rounded px-1 py-0.5 ${
                    mismatch ? "text-accent-pro" : "text-text-primary"
                  }`}
                >
                  <span className="truncate">
                    {entry.card.nameZh || entry.card.nameEn}
                  </span>
                  <span className="shrink-0 tabular-nums text-text-secondary">
                    ×{entry.count}
                    {mismatch ? ` (${t("settings.matchDebugger.rawShort")} ${raw})` : ""}
                  </span>
                </li>
              );
            })}
            {mergedOpponent.length === 0 && (
              <li className="px-1 py-0.5 text-text-secondary">
                {t("settings.matchDebugger.empty")}
              </li>
            )}
          </ul>
        </div>

        <div>
          <div className="mb-1 text-[11px] font-medium text-text-secondary">
            {t("settings.matchDebugger.opponentRaw")}
          </div>
          <ul className="max-h-56 space-y-0.5 overflow-y-auto rounded-lg border border-hairline bg-card-bar/70 p-1.5 text-[11px]">
            {rawOpponent.map((entry) => (
              <li
                key={`r-${entry.arenaId}`}
                className="flex items-center justify-between gap-2 rounded px-1 py-0.5 text-text-primary"
              >
                <span className="truncate">{cardName(cardCache, entry.arenaId)}</span>
                <span className="shrink-0 tabular-nums text-text-secondary">
                  ×{entry.initialCount}
                </span>
              </li>
            ))}
            {rawOpponent.length === 0 && (
              <li className="px-1 py-0.5 text-text-secondary">
                {t("settings.matchDebugger.empty")}
              </li>
            )}
          </ul>
        </div>
      </div>

      <details className="rounded-lg border border-hairline bg-card-bar/50 p-2">
        <summary className="flex cursor-pointer items-center justify-between gap-2 text-[11px] text-text-secondary">
          <span>{t("settings.matchDebugger.stateTitle")}</span>
          <span className="flex items-center gap-2">
            <button
              type="button"
              onClick={(event) => {
                event.preventDefault();
                handleCopy();
              }}
              className="inline-flex items-center gap-1 rounded border border-hairline px-1.5 py-0.5 text-[10px] text-text-secondary hover:text-text-primary"
            >
              <Clipboard className="h-3 w-3" />
              {copied
                ? t("settings.matchDebugger.copied")
                : t("settings.matchDebugger.copy")}
            </button>
          </span>
        </summary>
        <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-all text-[10px] leading-relaxed text-text-secondary">
          {JSON.stringify(debugState, null, 2)}
        </pre>
      </details>
    </section>
  );
}
