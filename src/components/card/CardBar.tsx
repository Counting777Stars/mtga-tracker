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
  // Phase 3e R1：状态驱动的抽牌高亮（不依赖 animation，reduced-motion 下也可见）。
  const [recentlyChanged, setRecentlyChanged] = useState(false);

  useEffect(() => {
    if (!justChanged) {
      return;
    }
    setRecentlyChanged(true);
    const timer = window.setTimeout(() => setRecentlyChanged(false), 1200);
    return () => window.clearTimeout(timer);
  }, [justChanged, hoverId]);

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

      {/* Draw / add 250ms shimmer */}
      {justChanged && (
        <div
          key={`${hoverId}-${justChanged}`}
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 w-1/2 bg-gradient-to-r from-accent-trick/35 via-white/15 to-transparent animate-card-sweep"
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
