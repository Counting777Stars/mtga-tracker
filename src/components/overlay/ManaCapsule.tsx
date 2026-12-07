import { useTranslation } from "react-i18next";
import { useMatchStore } from "@/stores/matchStore";
import type { ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

const COLORS: { color: ManaColor; bg: string }[] = [
  { color: "W", bg: "bg-mana-W text-black" },
  { color: "U", bg: "bg-mana-U text-white" },
  { color: "B", bg: "bg-mana-B text-white" },
  { color: "R", bg: "bg-mana-R text-white" },
  { color: "G", bg: "bg-mana-G text-white" },
];

/**
 * 非限制赛的「对手开放费用」只读微胶囊（ruling D4/Q3）。
 *
 * 只展示 Rust 侧算好的费用总数与 WUBRG 色标，不带 Auto/手动交互，避免闪烁；
 * 限制赛仍由完整的 `LimitedTricksWidget` 负责。
 */
export function ManaCapsule() {
  const { t } = useTranslation();
  const match = useMatchStore((s) => s.matchState);

  if (match.formatCategory === "limited") {
    return null;
  }

  const { totalOpenMana, availableColors } = match.opponentOpenMana;

  return (
    <DraggableOverlayPanel
      panelKey="manaCapsule"
      title={t("overlay.openManaCapsuleToggle")}
      widthPx={240}
      zIndexClass="z-10"
      compactFrame
      zeroPaddingWhenLocked
    >
      <div className="flex items-center justify-between gap-2 rounded-full px-3 py-1 text-[10px] text-text-secondary">
        <span className="truncate tabular-nums">
          {totalOpenMana > 0
            ? t("overlay.openManaCapsule", { total: totalOpenMana })
            : t("overlay.openManaCapsuleEmpty")}
        </span>
        <span className="flex items-center gap-0.5">
          {COLORS.map(({ color, bg }) => {
            const count = availableColors[color] ?? 0;
            return (
              <span
                key={color}
                className={`flex h-3.5 w-3.5 items-center justify-center rounded-full text-[8px] font-semibold tabular-nums ${bg} ${
                  count > 0 ? "" : "opacity-25"
                }`}
              >
                {count}
              </span>
            );
          })}
        </span>
      </div>
    </DraggableOverlayPanel>
  );
}
