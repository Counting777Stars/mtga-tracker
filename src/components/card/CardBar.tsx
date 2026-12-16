import { useEffect, useRef, useState } from "react";
import { toAssetUrl } from "@/lib/tauri";
import { registerHoverTarget, unregisterHoverTarget } from "@/stores/hoverStore";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CardMeta, HoverTargetPayload, ThreatTier } from "@/types/tracker";
import {
  buildCardRadialGradient,
  getDisplayFrontName,
  resolveIdentityStripeColor,
} from "./colorStyle";
import { ManaCost } from "./ManaCost";

interface CardBarProps {
  hoverId: string;
  card: CardMeta;
  context: HoverTargetPayload["context"];
  rightText?: string;
  rightSubtext?: string;
  /** Issue #72：功能标签 pill 的颜色/边框 class（由 reason key 映射，不含文案语义）。 */
  rightTagClassName?: string;
  /** 同行紧凑外框样式（用于轮抓回放对比框线，不改变行高）。 */
  frameClassName?: string;
  /** 同行紧凑内嵌短徽标（用于轮抓回放，不新增独立一行）。 */
  inlineBadges?: { label: string; className: string }[];
  /** 当前余量（用于检测数量变化并显示 −N/+N 标记）。 */
  remainingCount?: number;
  depleted?: boolean;
  justChanged?: "drawn" | "added" | "played";
  highlightTier?: ThreatTier | "top1" | "top3" | null;
  draftCandidate?: HoverTargetPayload["draftCandidate"];
  threatItem?: HoverTargetPayload["threatItem"];
  trickTags?: string[];
}

export function CardBar({
  hoverId,
  card,
  context,
  rightText,
  rightSubtext,
  rightTagClassName,
  frameClassName,
  inlineBadges,
  remainingCount,
  depleted = false,
  justChanged,
  highlightTier = null,
  draftCandidate,
  threatItem,
  trickTags,
}: CardBarProps) {
  const cardScale = useAppearanceStore((s) => s.appearance.cardScale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const barRef = useRef<HTMLDivElement | null>(null);
  const [failedPath, setFailedPath] = useState<string | null>(null);
  // Phase 3e R1：状态驱动的抽牌/数量变化高亮（不依赖 animation，reduced-motion 下也可见）。
  const [recentlyChanged, setRecentlyChanged] = useState(false);
  const [changeDirection, setChangeDirection] = useState<
    "up" | "down" | null
  >(null);
  const [changeSeq, setChangeSeq] = useState(0);
  const prevRemainingRef = useRef<number | null>(null);

  useEffect(() => {
    const previous = prevRemainingRef.current;
    prevRemainingRef.current = remainingCount ?? null;
    const countChanged =
      typeof remainingCount === "number" &&
      previous !== null &&
      previous !== remainingCount;
    if (!justChanged && !countChanged) {
      return;
    }
    // Batch 1.5：HDT / Firestone 2.0s 三段节奏（亮起→稳态→淡出）；徽标弹跳 600ms。
    // 连抽同名牌时 remainingCount 连续变化会重置计时器并递增 changeSeq 重播。
    setChangeDirection(
      countChanged
        ? (remainingCount ?? 0) < (previous ?? 0)
          ? "down"
          : "up"
        : null
    );
    setRecentlyChanged(true);
    setChangeSeq((seq) => seq + 1);
    const timer = window.setTimeout(() => {
      setRecentlyChanged(false);
      setChangeDirection(null);
    }, 2000);
    return () => window.clearTimeout(timer);
  }, [justChanged, hoverId, remainingCount]);

  // F2：卡图路径更新后清掉失败记忆，让重新水合成功的图能再次加载。
  useEffect(() => {
    setFailedPath(null);
  }, [card.localArtCropPath]);

  const imgError = failedPath !== null && failedPath === card.localArtCropPath;
  const assetUrl = !imgError ? toAssetUrl(card.localArtCropPath) : null;
  const stripeColor = resolveIdentityStripeColor(card);
  const displayName = getDisplayFrontName(card, preferredArtLang);

  useEffect(() => {
    const el = barRef.current;
    if (!el) {
      return;
    }
    registerHoverTarget(hoverId, el, {
      id: hoverId,
      card,
      context,
      draftCandidate,
      threatItem,
      trickTags,
    });
    return () => {
      unregisterHoverTarget(hoverId);
    };
  }, [hoverId, card, context, draftCandidate, threatItem, trickTags]);

  const borderStyle =
    highlightTier === "S"
      ? "border-threat-S/80 shadow-[0_0_10px_rgba(239,68,68,0.28)]"
      : highlightTier === "A"
        ? "border-threat-A/75 shadow-[0_0_8px_rgba(245,158,11,0.22)]"
        : highlightTier === "top1"
          ? "border-accent-pro/85 shadow-[0_0_10px_rgba(234,179,8,0.28)]"
          : highlightTier === "top3"
            ? "border-accent-trick/60"
            : "border-hairline";

  const heightPx = Math.round(28 * cardScale);

  return (
    <div
      ref={barRef}
      style={{
        height: `${heightPx}px`,
        backgroundImage: assetUrl
          ? undefined
          : buildCardRadialGradient(card.colors, card.types),
      }}
      className={`group relative flex items-center overflow-hidden rounded border bg-card-bar select-none transition duration-300 ease-hdt-ease ${frameClassName ?? borderStyle} ${
        recentlyChanged
          ? changeDirection === "up"
            ? "bg-emerald-300/10"
            : "bg-amber-200/10"
          : ""
      } ${
        depleted ? "opacity-[0.38] grayscale-[40%]" : "opacity-100"
      }`}
    >
      {/* Layer 1: Direct right-aligned art crop img without CSS url() quoting issues */}
      {assetUrl && (
        <img
          src={assetUrl}
          alt=""
          aria-hidden="true"
          onError={() => setFailedPath(card.localArtCropPath)}
          className="pointer-events-none absolute right-0 top-1/2 h-auto w-[62%] -translate-y-1/2 object-cover"
        />
      )}

      {/* Layer 2: Horizontal scrim fading art cleanly into charcoal base */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0"
        style={{
          background:
            "linear-gradient(90deg, #181a20 0%, #181a20 38%, rgba(24, 26, 32, 0.72) 66%, rgba(24, 26, 32, 0.16) 100%)",
        }}
      />

      {/* Batch 1.5：2.0s 三段柔光——抽牌暖金、新增翡翠绿（reduced-motion 靠行静态底色兜底） */}
      {recentlyChanged && changeDirection && (
        <div
          key={`${hoverId}-${changeSeq}`}
          aria-hidden="true"
          className={`pointer-events-none absolute inset-0 z-20 animate-draw-flash ${
            changeDirection === "up"
              ? "bg-gradient-to-r from-emerald-400/45 via-emerald-300/15 to-transparent shadow-[inset_0_0_14px_rgba(52,211,153,0.42)]"
              : "bg-gradient-to-r from-amber-200/55 via-amber-100/20 to-transparent shadow-[inset_0_0_14px_rgba(251,191,36,0.45)]"
          }`}
        />
      )}

      {/* Layer 3: Foreground flex strip */}
      <div
        className="h-full w-[3px] shrink-0 z-10"
        style={{ backgroundColor: stripeColor }}
      />

      <div className="relative z-10 flex min-w-0 flex-1 items-center gap-1.5 px-2">
        <span
          title={displayName}
          className="min-w-0 flex-1 truncate py-[1px] text-[12px] font-medium leading-[1.35] text-text-primary"
        >
          {displayName}
        </span>

        {inlineBadges && inlineBadges.length > 0 && (
          <div className="flex shrink-0 items-center gap-1">
            {inlineBadges.map((badge, i) => (
              <span
                key={i}
                className={`inline-flex items-center rounded border px-1 py-[1px] text-[10px] font-semibold leading-none ${badge.className}`}
              >
                {badge.label}
              </span>
            ))}
          </div>
        )}

        <ManaCost manaCost={card.manaCost} />

        {(rightText || rightSubtext || highlightTier === "S" || highlightTier === "A") && (
          <div
            key={`count-${changeSeq}`}
            className={`flex shrink-0 items-center gap-1 rounded-full border px-1.5 py-[2px] text-[10px] leading-[1.25] tabular-nums ${
              rightTagClassName ?? "border-white/10 bg-black/55"
            } ${
              recentlyChanged
                ? `animate-count-pop ${
                    changeDirection === "up" ? "text-emerald-300" : "text-amber-200"
                  }`
                : ""
            }`}
          >
            {(highlightTier === "S" || highlightTier === "A") && (
              <span
                className={`font-bold ${
                  highlightTier === "S" ? "text-threat-S" : "text-threat-A"
                }`}
              >
                {highlightTier}
              </span>
            )}
            {rightText && (
              <span
                className={
                  rightTagClassName
                    ? "font-semibold"
                    : "font-semibold text-text-primary"
                }
              >
                {rightText}
              </span>
            )}
            {rightSubtext && (
              <span className="text-text-secondary">{rightSubtext}</span>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
