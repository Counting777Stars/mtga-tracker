import type { CardMeta, ManaColor } from "@/types/tracker";

export const MANA_COLOR_HEX: Record<ManaColor, string> = {
  W: "#F8F4E3",
  U: "#3B82F6",
  B: "#7C3AED",
  R: "#EF4444",
  G: "#22C55E",
  C: "#94A3B8",
};

export function resolveIdentityStripeColor(card: Pick<CardMeta, "colors" | "types">): string {
  const isLand = card.types.some((t) => t.toLowerCase() === "land");
  const nonColorless = card.colors.filter((c) => c !== "C");
  if (isLand && nonColorless.length === 0) {
    return "#A16207";
  }
  if (nonColorless.length >= 2) {
    return "#EAB308";
  }
  if (nonColorless.length === 1) {
    return MANA_COLOR_HEX[nonColorless[0]];
  }
  return "#94A3B8";
}

export function buildCardRadialGradient(colors: ManaColor[], types: string[] = []): string {
  const nonColorless = colors.filter((c) => c !== "C");
  const c1 = nonColorless[0]
    ? MANA_COLOR_HEX[nonColorless[0]]
    : types.some((t) => t.toLowerCase() === "land")
      ? "#A16207"
      : "#94A3B8";
  const c2 = nonColorless[1] ? MANA_COLOR_HEX[nonColorless[1]] : c1;
  return `radial-gradient(circle at 76% 32%, ${c1}36 0%, ${c2}1c 44%, #181A20 100%)`;
}

export function getDisplayFrontName(
  card: Pick<CardMeta, "nameEn" | "nameZh">,
  cardLang: "zh" | "en"
): string {
  const raw = cardLang === "zh" && card.nameZh ? card.nameZh : card.nameEn;
  const frontOnly = raw.split(" // ")[0]?.trim();
  return frontOnly || raw;
}
