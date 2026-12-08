import { useEffect, useRef, useState } from "react";
import { toAssetUrl } from "@/lib/tauri";
import { registerHoverTarget, unregisterHoverTarget } from "@/stores/hoverStore";
import { useLayoutStore } from "@/stores/layoutStore";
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
  remainingCount,
  depleted = false,
  justChanged,
  highlightTier = null,
  draftCandidate,
  threatItem,
  trickTags,
}: CardBarProps) {
  const cardScale = useLayoutStore((s) => s.overlayLayout.cardScale);
  const preferredArtLang = useSettingsStore((s) => s.preferredArtLang);
  const barRef = useRef<HTMLDivElement | null>(null);
  const [failedPath, setFailedPath] = useState<string | null>(null);
  // Phase 3e R1：状态驱动的抽牌/数量变化高亮（不依赖 animation，reduced-motion 下也可见）。
  const [recentlyChanged, setRecentlyChanged] = useState(false);
  const [changeDelta, setChangeDelta] = useState<number | null>(null);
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
    // 连抽同名牌时 remainingCount 连续变化：每次都重置计时器并刷新动画 key。
    const delta = countChanged ? remainingCount - previous : null;
    setChangeDelta(delta);
    setRecentlyChanged(true);
    setChangeSeq((seq) => seq + 1);
    const timer = window.setTimeout(() => {
      setRecentlyChanged(false);
      setChangeDelta(null);
    }, 1200);
    return () => window.clearTimeout(timer);
  }, [justChanged, hoverId, remainingCount]);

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
      className={`group relative flex items-center overflow-hidden rounded border bg-card-bar select-none transition duration-300 ease-hdt-ease ${borderStyle} ${
        recentlyChanged ? "bg-accent-trick/15 ring-1 ring-inset ring-accent-trick/60" : ""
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

      {/* Draw / add shimmer（550ms，扫过整行） */}
      {recentlyChanged && (
        <div
          key={`${hoverId}-${changeSeq}`}
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 w-full bg-gradient-to-r from-accent-trick/45 via-white/20 to-transparent animate-card-sweep"
        />
      )}

      {/* 状态驱动的左侧高亮条（reduced-motion 下也可见） */}
      {recentlyChanged && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 z-20 w-[3px] bg-accent-trick"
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

        <ManaCost manaCost={card.manaCost} />

        {(rightText || rightSubtext || highlightTier === "S" || highlightTier === "A") && (
          <div className="flex shrink-0 items-center gap-1 rounded-full border border-white/10 bg-black/55 px-1.5 py-[2px] text-[10px] leading-[1.25] tabular-nums">
            {(highlightTier === "S" || highlightTier === "A") && (
              <span
                className={`font-bold ${
                  highlightTier === "S" ? "text-threat-S" : "text-threat-A"
                }`}
              >
                {highlightTier}
              </span>
            )}
            {changeDelta !== null && changeDelta !== 0 && (
              <span
                className={`font-bold ${
                  changeDelta < 0 ? "text-threat-A" : "text-accent-picked"
                }`}
              >
                {changeDelta > 0 ? `+${changeDelta}` : `${changeDelta}`}
              </span>
            )}
            {rightText && (
              <span className="font-semibold text-text-primary">{rightText}</span>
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
