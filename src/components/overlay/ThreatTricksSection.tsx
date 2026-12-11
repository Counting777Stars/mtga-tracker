import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp, Zap } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { Hotzone } from "@/components/overlay/Hotzone";
import { setManualOpenMana, isTauriRuntime } from "@/lib/tauri";
import { primaryTrickTag } from "@/lib/trickTags";
import {
  loadPanelCollapseState,
  savePanelCollapseState,
} from "@/lib/panelCollapse";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useMatchStore } from "@/stores/matchStore";
import type { ManaColor, ThreatTier } from "@/types/tracker";

const MANA_COLORS: { color: ManaColor; bg: string }[] = [
  { color: "W", bg: "bg-mana-W text-black" },
  { color: "U", bg: "bg-mana-U text-white" },
  { color: "B", bg: "bg-mana-B text-white" },
  { color: "R", bg: "bg-mana-R text-white" },
  { color: "G", bg: "bg-mana-G text-white" },
];

const MAX_MANUAL_MANA = 12;
/** 区内最多展示的条数（面板已合并全量威胁，此处保持紧凑，避免热区/高度膨胀）。 */
const MAX_ROWS = 4;

function clampTotal(total: number): number {
  return Math.max(0, Math.min(MAX_MANUAL_MANA, Math.round(total)));
}

/**
 * Phase 4A-3：内嵌于 `OpponentPanel` 的威胁/开放费用互动区（ADR-004）。
 *
 * - 无独立悬浮挂件、无新增布局锚点。**不把整块注册为 Hotzone**（整块高度会超过
 *   `MAX_HOTZONE_HEIGHT=120` 被 Rust 丢弃，导致锁定态点不了）：只为「标题 + 手动留费
 *   控件」注册一个小 Hotzone；威胁/互动列表的悬停交给 30Hz 光标轮询，列表不提供滚轮。
 * - 自动模式：对手未横置地开放费用 > 0 时自动展开；0 费可折叠为单行。
 * - 手动模式：WUBRG 圆点 / 费用步进 / Auto 复位（live 走 `set_manual_open_mana` IPC，
 *   Mock 走 matchStore 的本地 Mock 动作）。
 * - Issue #69：折叠状态持久化到 localStorage（`opponentThreat`），默认展开；用户手动
 *   折叠后不再因留费变化自动弹开（旧 0→>0 自动展开副作用已移除）。
 * - 威胁/互动数据来自 4A-2 的 `threatPrediction`，经 `matchAdapter` 派生；17Lands 署名
 *   在数据来源为 `17lands` 时显示。
 */
export function ThreatTricksSection() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);
  const dataMode = useMatchStore((s) => s.dataMode);
  const ratingsSource = useMatchStore(
    (s) => s.liveSnapshot?.threatPrediction?.ratingsSource
  );

  const mana = match.opponentOpenMana;
  const threats = match.opponentThreats;
  const tricks = match.limitedTricks;
  const [collapsed, setCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage).opponentThreat
  );
  const expanded = !collapsed;

  const toggleCollapsed = () => {
    const next = !collapsed;
    setCollapsed(next);
    savePanelCollapseState(
      "opponentThreat",
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
    // 折叠会卸载手动留费/威胁列表热区，必须立刻重同步。
    requestHotzoneResync();
  };

  const resyncKey = `${expanded}:${threats.length}:${tricks.length}:${mana.totalOpenMana}:${mana.isAutoMode}`;
  useEffect(() => {
    requestHotzoneResync();
  }, [resyncKey]);

  const manualColors = useMemo(
    () =>
      MANA_COLORS.reduce<Record<string, number>>((acc, { color }) => {
        acc[color] = mana.availableColors[color] ?? 0;
        return acc;
      }, {}),
    [mana.availableColors]
  );

  const commitLiveManual = (colors: Record<string, number>, total: number) => {
    if (!isTauriRuntime()) {
      return;
    }
    void setManualOpenMana({
      enabled: true,
      total: clampTotal(total),
      colors,
    });
  };

  const handleToggleColor = (color: ManaColor) => {
    if (dataMode === "mock") {
      useMatchStore.getState().toggleManualColor(color);
      return;
    }
    const colors = { ...manualColors };
    colors[color] = colors[color] > 0 ? 0 : 1;
    const sum = MANA_COLORS.reduce(
      (total, entry) => total + (colors[entry.color] ?? 0),
      0
    );
    commitLiveManual(colors, Math.max(mana.totalOpenMana, sum));
  };

  const handleStepTotal = (delta: number) => {
    if (dataMode === "mock") {
      useMatchStore.getState().stepManualTotal(delta);
      return;
    }
    const colors = { ...manualColors };
    commitLiveManual(colors, clampTotal(mana.totalOpenMana + delta));
  };

  const handleAuto = () => {
    if (dataMode === "mock") {
      useMatchStore.getState().resetAutoMana();
      return;
    }
    if (isTauriRuntime()) {
      void setManualOpenMana({ enabled: false, total: 0, colors: {} });
    }
  };

  const tierOf = (tier: string): ThreatTier =>
    tier === "S" || tier === "A" || tier === "B" ? tier : "C";

  return (
    <div className="space-y-1.5 rounded-lg border border-white/5 bg-black/35 px-2 py-1.5">
      {/* 只有标题 + 手动留费控件注册热区（高度 ~60px，远低于 120px 上限）。 */}
      <Hotzone id="threat-mana-controls" className="space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={toggleCollapsed}
            aria-expanded={expanded}
            aria-controls="threat-tricks-content"
            className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[10px] font-semibold text-text-secondary transition-colors hover:text-text-primary"
          >
            <Zap className="h-3 w-3 shrink-0 text-accent-trick" />
            <span className="truncate">{t("overlay.threatSection.title")}</span>
            <span className="shrink-0 rounded-full bg-white/10 px-1.5 py-0.5 tabular-nums">
              {t("overlay.openManaLabel", { total: mana.totalOpenMana })}
            </span>
            <span className="shrink-0 text-[9px] text-text-secondary/80">
              {t("overlay.threatSection.headerCounts", {
                threats: threats.length,
                tricks: tricks.length,
              })}
            </span>
            {!mana.isAutoMode && (
              <span className="shrink-0 rounded-full bg-accent-trick/15 px-1.5 py-0.5 text-[9px] text-accent-trick">
                {t("overlay.threatSection.manual")}
              </span>
            )}
            {expanded ? (
              <ChevronUp className="h-3 w-3 shrink-0" />
            ) : (
              <ChevronDown className="h-3 w-3 shrink-0" />
            )}
          </button>
        </div>

        {expanded && (
          <div className="flex items-center justify-between gap-1 rounded-lg bg-black/25 px-1.5 py-1">
            <div className="flex items-center gap-0.5">
              {MANA_COLORS.map(({ color, bg }) => {
                const count = manualColors[color] ?? 0;
                return (
                  <button
                    key={color}
                    type="button"
                    aria-pressed={count > 0}
                    aria-label={t("overlay.threatSection.manaToggle", {
                      color,
                      count,
                    })}
                    onClick={() => handleToggleColor(color)}
                    className={`flex h-4 w-4 items-center justify-center rounded-full text-[8px] font-semibold tabular-nums transition-opacity ${bg} ${
                      count > 0 ? "opacity-100" : "opacity-30"
                    }`}
                  >
                    {count}
                  </button>
                );
              })}
            </div>
            <div className="flex items-center gap-0.5">
              <button
                type="button"
                aria-label={t("overlay.threatSection.decrease")}
                onClick={() => handleStepTotal(-1)}
                className="flex h-4 w-4 items-center justify-center rounded bg-white/10 text-[9px] text-text-secondary hover:text-text-primary"
              >
                −
              </button>
              <span className="w-4 text-center text-[10px] font-semibold tabular-nums text-text-primary">
                {mana.totalOpenMana}
              </span>
              <button
                type="button"
                aria-label={t("overlay.threatSection.increase")}
                onClick={() => handleStepTotal(1)}
                className="flex h-4 w-4 items-center justify-center rounded bg-white/10 text-[9px] text-text-secondary hover:text-text-primary"
              >
                +
              </button>
              <button
                type="button"
                onClick={handleAuto}
                aria-pressed={mana.isAutoMode}
                className={`ml-1 rounded px-1.5 py-0.5 text-[9px] font-medium transition-colors ${
                  mana.isAutoMode
                    ? "bg-accent-trick/20 text-accent-trick"
                    : "bg-white/10 text-text-secondary hover:text-text-primary"
                }`}
              >
                {t("overlay.threatSection.auto")}
              </button>
            </div>
          </div>
        )}
      </Hotzone>

      {expanded && (
        <div id="threat-tricks-content" className="space-y-1.5">
          {/* 高威胁监控（悬停由 30Hz 光标轮询驱动，不注册 Hotzone） */}
          <div className="space-y-0.5">
            <div className="flex items-center justify-between text-[9px] text-text-secondary">
              <span>{t("overlay.threatSection.threatsHeading")}</span>
              <span className="tabular-nums">{threats.length}</span>
            </div>
            {threats.length === 0 ? (
              <p className="rounded border border-dashed border-hairline px-1.5 py-1 text-center text-[9px] text-text-secondary/80">
                {t("overlay.threatSection.noThreats")}
              </p>
            ) : (
              <div className="space-y-0.5">
                {threats.slice(0, MAX_ROWS).map((threat) => (
                  <CardBar
                    key={`threat-${threat.instanceId}-${threat.card.arenaId}`}
                    hoverId={`threat-panel-${threat.instanceId}-${threat.card.arenaId}`}
                    card={threat.card}
                    context="threat"
                    threatItem={threat}
                    highlightTier={tierOf(threat.tier)}
                    rightText={
                      threat.count > 1
                        ? `×${threat.count}`
                        : threat.tier === "B" || threat.tier === "C"
                          ? threat.tier
                          : undefined
                    }
                  />
                ))}
              </div>
            )}
          </div>

          {/* 开放费用互动（trick 不显示说明；排序在 matchAdapter 中按 CMC/名称） */}
          {(mana.totalOpenMana > 0 || tricks.length > 0) && (
            <div className="space-y-0.5">
              <div className="flex items-center justify-between text-[9px] text-text-secondary">
                <span>{t("overlay.threatSection.tricksHeading")}</span>
                <span className="tabular-nums">{tricks.length}</span>
              </div>
              {tricks.length === 0 ? (
                <p className="rounded border border-dashed border-hairline px-1.5 py-1 text-center text-[9px] text-text-secondary/80">
                  {t("overlay.threatSection.noTricks")}
                </p>
              ) : (
                <div className="space-y-0.5">
                  {tricks.slice(0, MAX_ROWS).map((trick) => {
                    // Issue #72：行内只取第一个功能类标签（无则无 pill）；悬停保留全部。
                    const primary = primaryTrickTag(trick.tagKeys);
                    return (
                      <CardBar
                        key={`trick-${trick.card.arenaId}`}
                        hoverId={`trick-panel-${trick.card.arenaId}`}
                        card={trick.card}
                        context="trick"
                        rightText={
                          primary
                            ? t(`overlay.threatReasons.${primary.key}`)
                            : undefined
                        }
                        rightTagClassName={primary?.className}
                        trickTags={trick.tags}
                      />
                    );
                  })}
                </div>
              )}
            </div>
          )}

          <p className="text-[9px] leading-tight text-text-secondary/70">
            {ratingsSource === "17lands"
              ? t("overlay.threatSection.attribution")
              : t("overlay.threatSection.attributionLocal")}
          </p>
        </div>
      )}
    </div>
  );
}
