import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronUp, Zap } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { Hotzone } from "@/components/overlay/Hotzone";
import { primaryTrickTag } from "@/lib/trickTags";
import {
  nextArchetypeSelection,
  resolveArchetypeSelection,
} from "@/lib/archetypeSelection";
import { setSelectedArchetype } from "@/lib/tauri";
import {
  loadPanelCollapseState,
  savePanelCollapseState,
} from "@/lib/panelCollapse";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useOverlayMatchView } from "@/lib/overlayView";
import type { ManaColor, ThreatTier } from "@/types/tracker";

const MANA_COLORS: { color: ManaColor; bg: string }[] = [
  { color: "W", bg: "bg-mana-W text-black" },
  { color: "U", bg: "bg-mana-U text-white" },
  { color: "B", bg: "bg-mana-B text-white" },
  { color: "R", bg: "bg-mana-R text-white" },
  { color: "G", bg: "bg-mana-G text-white" },
];

/** 区内最多展示的条数（面板已合并全量威胁，此处保持紧凑，避免热区/高度膨胀）。 */
const MAX_ROWS = 4;

/**
 * Phase 4A-3：内嵌于 `OpponentPanel` 的威胁/开放费用互动区（ADR-004）。
 *
 * - 无独立悬浮挂件、无新增布局锚点。只为 Header 注册一个小 Hotzone；
 *   威胁/互动列表的悬停交给 30Hz 光标轮询，列表不提供滚轮。
 * - Issue #69：折叠状态持久化到 localStorage（`opponentThreat`），默认展开；用户手动
 *   折叠后不再因留费变化自动弹开。
 * - Issue #75：开放费用**只读自动识别**；已移除 WUBRG/步进/Auto 手动覆盖 UI，
 *   后端 `manualOpenMana` 契约保留但标 deprecated。
 * - 威胁/互动数据来自 4A-2 的 `threatPrediction`，经 `matchAdapter` 派生；17Lands 署名
 *   在数据来源为 `17lands` 时显示。
 */
export function ThreatTricksSection() {
  const { t } = useTranslation();
  const match = useOverlayMatchView();
  const isEditMode = useLayoutStore((s) => s.isEditMode);

  const mana = match.opponentOpenMana;
  const threats = match.opponentThreats;
  const tricks = match.limitedTricks;
  const candidates = match.archetypeCandidates ?? [];
  const selectedArchetypeId = match.selectedArchetypeId;
  // Optimistic local highlight makes candidate switching visible immediately
  // (including non-Tauri/mock preview where no backend broadcast follows).
  const [optimisticSelected, setOptimisticSelected] = useState<
    string | null | undefined
  >(undefined);
  const selection = resolveArchetypeSelection(
    optimisticSelected,
    selectedArchetypeId,
    match.archetypeLocked
  );
  const effectiveSelectedId = selection.id;
  const effectiveLocked = selection.locked;
  const ratingsSource = match.threatRatingsSource;

  // Once the backend broadcast catches up (or a new game/scenario starts), drop
  // the optimistic override so the authoritative state wins again.
  useEffect(() => {
    setOptimisticSelected(undefined);
  }, [
    selectedArchetypeId,
    match.archetypeLocked,
    match.matchId,
    match.gameNumber,
    match.metaFormatKey,
  ]);
  const sideboardBadge = t("overlay.threatSection.sideboardBadge");
  const [collapsed, setCollapsed] = useState(
    () =>
      typeof window !== "undefined" &&
      loadPanelCollapseState(window.localStorage).opponentThreat
  );
  const expanded = !collapsed;

  const toggleCollapsed = () => {
    if (isEditMode) {
      return;
    }
    const next = !collapsed;
    setCollapsed(next);
    savePanelCollapseState(
      "opponentThreat",
      next,
      typeof window !== "undefined" ? window.localStorage : null
    );
    // 折叠会卸载威胁列表/互动列表热区，必须立刻重同步。
    requestHotzoneResync();
  };

  const resyncKey = `${expanded}:${threats.length}:${tricks.length}:${mana.totalOpenMana}:${candidates
    .map((candidate) => candidate.id)
    .join(",")}:${effectiveSelectedId ?? ""}`;
  useEffect(() => {
    requestHotzoneResync();
  }, [resyncKey]);

  const handleSelectArchetype = (id: string) => {
    if (isEditMode) {
      return;
    }
    const next = nextArchetypeSelection(
      id,
      effectiveSelectedId,
      effectiveLocked
    );
    setOptimisticSelected(next);
    void setSelectedArchetype(next).catch(() => {
      // The next match frame will re-sync the selection; a transient IPC failure
      // must not break the overlay.
      setOptimisticSelected(undefined);
    });
  };

  const attribution = ratingsSource?.startsWith("meta_snapshot")
    ? t("overlay.threatSection.attributionMeta", {
        source: t(
          ratingsSource === "meta_snapshot_proxy"
            ? "overlay.threatSection.attributionMetaProxy"
            : "overlay.threatSection.attributionMetaDirect"
        ),
      })
    : ratingsSource === "17lands"
      ? t("overlay.threatSection.attribution")
      : t("overlay.threatSection.attributionLocal");

  const tierOf = (tier: string): ThreatTier =>
    tier === "S" || tier === "A" || tier === "B" ? tier : "C";

  return (
    <div className="space-y-1.5 rounded-lg border border-white/5 bg-black/35 px-2 py-1.5">
      {/* Issue #75：Header 整条可点击折叠；开放费用只读自动识别（无手动控件）。 */}
      <Hotzone id="threat-header" className="space-y-1.5">
        <button
          type="button"
          onClick={toggleCollapsed}
          aria-expanded={expanded}
          aria-controls="threat-tricks-content"
          className={`flex w-full min-w-0 items-center gap-1.5 text-left text-[10px] font-semibold text-text-secondary transition-colors hover:text-text-primary ${
            isEditMode ? "pointer-events-none" : ""
          }`}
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
          <span className="flex shrink-0 items-center gap-0.5">
            {MANA_COLORS.map(({ color, bg }) => {
              const count = mana.availableColors[color] ?? 0;
              return count > 0 ? (
                <span
                  key={color}
                  title={`${color} ${count}`}
                  className={`flex h-3 w-3 items-center justify-center rounded-full text-[7px] font-semibold tabular-nums ${bg}`}
                >
                  {count}
                </span>
              ) : null;
            })}
          </span>
          {expanded ? (
            <ChevronUp className="ml-auto h-3 w-3 shrink-0" />
          ) : (
            <ChevronDown className="ml-auto h-3 w-3 shrink-0" />
          )}
        </button>
      </Hotzone>

      {expanded && (
        <div id="threat-tricks-content" className="space-y-1.5">
          {candidates.length > 0 && (
            <Hotzone
              id="threat-archetype-strip"
              className="space-y-1 rounded border border-white/5 bg-black/25 px-1.5 py-1"
              hoverHighlight={false}
            >
              <div className="flex items-center justify-between text-[9px] text-text-secondary">
                <span>{t("overlay.threatSection.archetypeHeading")}</span>
                <span className="truncate text-[8px] text-text-secondary/70">
                  {effectiveLocked
                    ? t("overlay.threatSection.archetypeLocked")
                    : t("overlay.threatSection.archetypeAuto")}
                </span>
              </div>
              <div className="flex gap-1">
                {candidates.map((candidate) => {
                  const selected = candidate.id === effectiveSelectedId;
                  return (
                    <button
                      key={candidate.id}
                      type="button"
                      disabled={isEditMode}
                      aria-pressed={selected}
                      title={t("overlay.threatSection.archetypeConfidence", {
                        value: Math.round(candidate.confidence * 100),
                      })}
                      onClick={() => handleSelectArchetype(candidate.id)}
                      className={`min-w-0 flex-1 rounded border px-1 py-0.5 text-left text-[9px] leading-tight transition-colors ${
                        selected
                          ? "border-accent-trick/70 bg-accent-trick/15 text-text-primary"
                          : "border-hairline bg-white/5 text-text-secondary hover:text-text-primary"
                      } ${isEditMode ? "pointer-events-none" : ""}`}
                    >
                      <span className="block truncate">{candidate.name}</span>
                      <span className="block tabular-nums text-[8px] text-text-secondary/80">
                        {Math.round(candidate.confidence * 100)}%
                      </span>
                    </button>
                  );
                })}
              </div>
            </Hotzone>
          )}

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
                      threat.tier === "B" || threat.tier === "C"
                        ? threat.tier
                        : undefined
                    }
                    rightSubtext={
                      threat.isSideboard ? sideboardBadge : undefined
                    }
                    rightSubtextTitle={
                      threat.isSideboard
                        ? t("overlay.threatSection.sideboardDetail", {
                            value: Math.round((threat.inclusionRate ?? 0) * 100),
                          })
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
                        rightSubtext={
                          trick.isSideboard ? sideboardBadge : undefined
                        }
                        rightSubtextTitle={
                          trick.isSideboard
                            ? t("overlay.threatSection.sideboardDetail", {
                                value: Math.round((trick.inclusionRate ?? 0) * 100),
                              })
                            : undefined
                        }
                      />
                    );
                  })}
                </div>
              )}
            </div>
          )}

          <p className="text-[9px] leading-tight text-text-secondary/70">
            {attribution}
          </p>
        </div>
      )}
    </div>
  );
}
