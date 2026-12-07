import { useState } from "react";
import { toAssetUrl } from "@/lib/tauri";
import type { ManaColor } from "@/types/tracker";

const COLOR_HEX: Record<ManaColor, string> = {
  W: "#F8F4E3",
  U: "#3B82F6",
  B: "#7C3AED",
  R: "#EF4444",
  G: "#22C55E",
  C: "#94A3B8",
};

function buildFallbackGradient(colors: ManaColor[]): string {
  const c1 = colors[0] ? COLOR_HEX[colors[0]] : "#94A3B8";
  const c2 = colors[1] ? COLOR_HEX[colors[1]] : c1;
  return `radial-gradient(circle at 75% 30%, ${c1}2b 0%, ${c2}14 45%, #181A20 100%)`;
}

export interface CardImageSlotProps {
  localPath: string | null;
  alt: string;
  colors: ManaColor[];
  emptyLabel: string;
  aspectClass: string;
}

export function CardImageSlot({
  localPath,
  alt,
  colors,
  emptyLabel,
  aspectClass,
}: CardImageSlotProps) {
  const [failedPath, setFailedPath] = useState<string | null>(null);
  const imgFailed = failedPath !== null && failedPath === localPath;
  const src = !imgFailed ? toAssetUrl(localPath) : null;

  if (src) {
    return (
      <div
        className={`relative overflow-hidden rounded-lg border border-hairline bg-card-bar ${aspectClass}`}
      >
        <img
          src={src}
          alt={alt}
          onError={() => setFailedPath(localPath)}
          className="h-full w-full object-cover"
        />
      </div>
    );
  }

  return (
    <div
      className={`flex items-center justify-center rounded-lg border border-hairline p-4 text-center text-xs text-text-secondary ${aspectClass}`}
      style={{ backgroundImage: buildFallbackGradient(colors) }}
    >
      <span>{emptyLabel}</span>
    </div>
  );
}
