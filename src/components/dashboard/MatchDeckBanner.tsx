import { useState, type ReactNode } from "react";
import { toAssetUrl } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CardMeta, ManaColor } from "@/types/tracker";
import {
  buildCardRadialGradient,
  getDisplayFrontName,
} from "@/components/card/colorStyle";

function parseColorList(colors: string | null | undefined): ManaColor[] {
  if (!colors) return [];
  const valid = new Set<ManaColor>(["W", "U", "B", "R", "G", "C"]);
  return Array.from(colors).filter((c): c is ManaColor => valid.has(c as ManaColor));
}

export function resolveDeckDisplayTitle(
  deckName: string | null | undefined,
  coverCard: CardMeta | undefined,
  preferredArtLang: "zh" | "en",
  fallbackFormatLabel: string,
): string {
  const cleaned = deckName?.trim();
  if (cleaned) return cleaned;
  if (coverCard) return getDisplayFrontName(coverCard, preferredArtLang);
  return fallbackFormatLabel;
}

export function CoverArtBackdrop({
  coverCard,
  colors,
}: {
  coverCard?: CardMeta;
  colors?: string | null;
}) {
  const [failedPath, setFailedPath] = useState<string | null>(null);
  const artPath = coverCard?.localArtCropPath ?? null;
  const artUrl = artPath && failedPath !== artPath ? toAssetUrl(artPath) : "";
  const gradient = buildCardRadialGradient(
    coverCard?.colors?.length ? coverCard.colors : parseColorList(colors),
    coverCard?.types ?? [],
  );

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 overflow-hidden"
      style={{ backgroundImage: gradient }}
    >
      {artUrl && (
        <img
          src={artUrl}
          alt=""
          loading="lazy"
          decoding="async"
          onError={() => setFailedPath(artPath)}
          className="h-full w-full object-cover object-[center_26%] opacity-40 transition-transform duration-300 group-hover:scale-105"
        />
      )}
      <div className="absolute inset-0 bg-gradient-to-r from-[#0b1220]/95 via-[#0b1220]/80 to-[#0b1220]/45" />
    </div>
  );
}

export function DeckBannerShell({
  coverCard,
  colors,
  selected = false,
  children,
}: {
  coverCard?: CardMeta;
  colors?: string | null;
  selected?: boolean;
  children: ReactNode;
}) {
  return (
    <div
      className={`group relative overflow-hidden rounded-lg border transition-colors ${
        selected
          ? "border-accent-trick bg-accent-trick/10"
          : "border-hairline bg-card-bar hover:border-accent-trick"
      }`}
    >
      <CoverArtBackdrop coverCard={coverCard} colors={colors} />
      <div className="relative z-10">{children}</div>
    </div>
  );
}

export function usePreferredArtLang(): "zh" | "en" {
  return useSettingsStore((s) => s.preferredArtLang);
}
