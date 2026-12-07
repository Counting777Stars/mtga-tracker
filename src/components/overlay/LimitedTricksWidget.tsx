import { useCallback, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { RotateCcw, Sparkles } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { removeHotzoneRect, upsertHotzoneRect } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import type { ManaColor } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";

const HOTZONE_ID = "limited-tricks-controls";
const COLOR_DOTS: { color: ManaColor; bg: string; ring: string }[] = [
  { color: "W", bg: "bg-mana-W text-black", ring: "ring-mana-W" },
  { color: "U", bg: "bg-mana-U text-white", ring: "ring-mana-U" },
  { color: "B", bg: "bg-mana-B text-white", ring: "ring-mana-B" },
  { color: "R", bg: "bg-mana-R text-white", ring: "ring-mana-R" },
  { color: "G", bg: "bg-mana-G text-white", ring: "ring-mana-G" },
];

export function LimitedTricksWidget() {
  const { t } = useTranslation();
  const isEditMode = useLayoutStore((s) => s.isEditMode);
  const tricksAnchor = useLayoutStore((s) => s.overlayLayout.limitedTricks);
  const gameRect = useLayoutStore((s) => s.gameRect);
  const openMana = useMatchStore((s) => s.matchState.opponentOpenMana);
  const tricks = useMatchStore((s) => s.matchState.limitedTricks);
  const toggleManualColor = useMatchStore((s) => s.toggleManualColor);
  const stepManualTotal = useMatchStore((s) => s.stepManualTotal);
  const resetAutoMana = useMatchStore((s) => s.resetAutoMana);

  const controlsRef = useRef<HTMLDivElement | null>(null);

  const syncHotzone = useCallback(() => {
    const el = controlsRef.current;
    if (!el) {
      return;
    }
    const rect = el.getBoundingClientRect();
    upsertHotzoneRect(HOTZONE_ID, {
      x: rect.left,
      y: rect.top,
      width: rect.width,
      height: rect.height,
    });
  }, []);

  useEffect(() => {
    // Wait one animation frame so edit-mode drag header mount/unmount reflow settles before measuring DOMRect.
    const rafId = window.requestAnimationFrame(() => syncHotzone());
    const el = controlsRef.current;
    if (!el || typeof ResizeObserver === "undefined") {
      return () => {
        window.cancelAnimationFrame(rafId);
        removeHotzoneRect(HOTZONE_ID);
      };
    }
    const observer = new ResizeObserver(() => syncHotzone());
    observer.observe(el);
    return () => {
      window.cancelAnimationFrame(rafId);
      observer.disconnect();
      removeHotzoneRect(HOTZONE_ID);
    };
  }, [
    syncHotzone,
    isEditMode,
    tricksAnchor.x,
    tricksAnchor.y,
    gameRect.width,
    gameRect.height,
    openMana.totalOpenMana,
    openMana.isAutoMode,
  ]);

  const isCollapsed = openMana.isAutoMode && openMana.totalOpenMana === 0;

  return (
    <DraggableOverlayPanel
      panelKey="limitedTricks"
      title={t("overlay.tricksTitle")}
      widthPx={272}
      zIndexClass="z-20"
      compactFrame
      zeroPaddingWhenLocked={isCollapsed}
      onMoved={syncHotzone}
    >
      <div className="space-y-1">
        {/* Interactive hotzone strip: exact 28px single-line pill when 0 auto mana */}
        <div
          ref={controlsRef}
          className={`pointer-events-auto flex items-center justify-between gap-1 px-2 transition duration-180 ease-hdt-ease ${
            isCollapsed
              ? "h-[28px] rounded-full bg-card-bar/90"
              : "h-[32px] rounded-lg border border-accent-trick/30 bg-card-bar/95"
          } ${isEditMode ? "pointer-events-none opacity-80" : ""}`}
        >
          <div className="flex items-center gap-1 min-w-0">
            <Sparkles className="h-3 w-3 shrink-0 text-accent-trick" />
            {COLOR_DOTS.map(({ color, bg, ring }) => {
              const active = (openMana.availableColors[color] ?? 0) > 0;
              return (
                <button
                  key={color}
                  type="button"
                  onClick={() => toggleManualColor(color)}
                  className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[9px] font-bold transition duration-150 ease-hdt-ease ${
                    active
                      ? `${bg} ring-1 ${ring} ring-offset-1 ring-offset-card-bar opacity-100`
                      : "bg-white/10 text-text-secondary opacity-55 hover:opacity-90"
                  }`}
                  title={color}
                >
                  {color}
                </button>
              );
            })}
          </div>

          <div className="flex items-center gap-1 text-[10px] tabular-nums shrink-0">
            <button
              type="button"
              onClick={() => stepManualTotal(-1)}
              className="flex h-4 w-4 items-center justify-center rounded bg-white/10 text-text-primary hover:bg-white/20"
              aria-label="decrease open mana"
            >
              -
            </button>
            <span className="min-w-[16px] text-center font-semibold text-accent-trick">
              {openMana.totalOpenMana}
            </span>
            <button
              type="button"
              onClick={() => stepManualTotal(1)}
              className="flex h-4 w-4 items-center justify-center rounded bg-white/10 text-text-primary hover:bg-white/20"
              aria-label="increase open mana"
            >
              +
            </button>
            <button
              type="button"
              onClick={resetAutoMana}
              className={`ml-1 inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[9px] font-semibold transition duration-150 ${
                openMana.isAutoMode
                  ? "border-accent-trick/45 bg-accent-trick/15 text-accent-trick"
                  : "border-threat-A/50 bg-threat-A/15 text-threat-A hover:bg-threat-A/25"
              }`}
            >
              <RotateCcw className="h-2.5 w-2.5" />
              <span>{openMana.isAutoMode ? t("overlay.auto") : t("overlay.manual")}</span>
            </button>
          </div>
        </div>

        {/* Expanded Top 4-5 castable tricks when >= 1 open mana or manual override */}
        {!isCollapsed && (
          <div className="space-y-1 transition-all duration-180 ease-hdt-ease">
            <div className="flex items-center justify-between px-1 text-[10px] text-text-secondary tabular-nums">
              <span className="font-medium text-text-primary">
                {t("overlay.tricksTitle")}
              </span>
              <span>{t("overlay.tricksOpen", { mana: openMana.totalOpenMana })}</span>
            </div>
            {tricks.length === 0 ? (
              <div className="rounded bg-black/30 px-2 py-1 text-[10px] text-text-secondary">
                {t("overlay.tricksCollapsed")}
              </div>
            ) : (
              tricks.map((trick) => (
                <CardBar
                  key={`trick-${trick.card.arenaId}`}
                  hoverId={`trick-${trick.card.arenaId}`}
                  card={trick.card}
                  context="trick"
                  trickTags={trick.tags}
                  rightText={trick.tags[0]}
                />
              ))
            )}
          </div>
        )}
      </div>
    </DraggableOverlayPanel>
  );
}
