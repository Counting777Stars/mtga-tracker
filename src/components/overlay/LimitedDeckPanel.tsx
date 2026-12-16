import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CardBar } from "@/components/card/CardBar";
import { buildCardRadialGradient, resolveIdentityStripeColor } from "@/components/card/colorStyle";
import { limitedDeckRows, type LimitedDeckRow } from "@/lib/limitedDeckRows";
import { limitedDeckOverlaySourceKey } from "@/lib/limitedDeckSource";
import { getOverlayLimitedDeck, onLimitedDeck } from "@/lib/tauri";
import { useAppearanceStore } from "@/stores/appearanceStore";
import { useDraftStore } from "@/stores/draftStore";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import { useLayoutStore } from "@/stores/layoutStore";
import { useMatchStore } from "@/stores/matchStore";
import { useSettingsStore } from "@/stores/settingsStore";
import type { BuiltLimitedDeck } from "@/types/tracker";
import { DraggableOverlayPanel } from "./DraggableOverlayPanel";
import { Hotzone } from "./Hotzone";

function DeckRow({ row }: { row: LimitedDeckRow }) {
  if (row.card) {
    return (
      <CardBar
        hoverId={`limited-${row.key}`}
        card={row.card}
        context="match"
        rightText={`×${row.count}`}
      />
    );
  }

  // 无真实元数据时不注册悬停目标。外观沿用卡条的调色和缩放。
  return (
    <div
      className="flex items-center overflow-hidden rounded border border-hairline bg-card-bar text-text-primary"
      style={{
        height: "calc(28px * var(--overlay-card-scale, 1))",
        backgroundImage: buildCardRadialGradient(row.colors),
      }}
    >
      <span className="h-full w-[3px] shrink-0"
        style={{ backgroundColor: resolveIdentityStripeColor({ colors: row.colors, types: [] }) }}
      />
      <span className="flex-1 truncate px-2 text-[12px] font-medium">{row.name}</span>
      <span className="mr-2 rounded-full border border-white/10 bg-black/55 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums">
        ×{row.count}
      </span>
    </div>
  );
}

function DeckList({ deck }: { deck: BuiltLimitedDeck }) {
  const cache = useMatchStore((s) => s.cardCache);
  const lang = useSettingsStore((s) => s.preferredArtLang);
  const rows = useMemo(() => limitedDeckRows(deck, cache, lang), [deck, cache, lang]);
  const scroll = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const [overflowing, setOverflowing] = useState(false);

  useLayoutEffect(() => {
    const el = scroll.current!;
    el.scrollTop = 0;
    const sync = () => setOverflowing(el.scrollHeight > el.clientHeight);
    sync();
    const observer = new ResizeObserver(sync);
    observer.observe(el);
    observer.observe(content.current!);
    return () => observer.disconnect();
  }, [deck]);

  useEffect(() => {
    requestHotzoneResync();
    return requestHotzoneResync;
  }, [deck, overflowing]);

  return (
    <Hotzone id="limited-deck-scroll" enabled={overflowing}>
      <div
        ref={scroll}
        data-no-drag
        data-hover-clip
        className="overlay-scroll max-h-[min(55vh,1200px)] cursor-default overflow-y-auto pr-0.5"
      >
        <div ref={content} className="space-y-1">
          {rows.map((row) => <DeckRow key={row.key} row={row} />)}
        </div>
      </div>
    </Hotzone>
  );
}

export function LimitedDeckPanel() {
  const { t } = useTranslation();
  const [deck, setDeck] = useState<BuiltLimitedDeck | null>(null);
  const panel = useLayoutStore((s) => s.overlayLayout.limitedDeckPanel);
  const setPanel = useLayoutStore((s) => s.setLimitedDeckPanel);
  const width = useAppearanceStore((s) => s.appearance.panelWidth);
  const inMatch = useMatchStore((s) => s.liveSnapshot?.inMatch === true);
  const draftActive = useDraftStore((s) => s.liveSnapshot?.active === true);
  const visible = panel.visible && !inMatch && !draftActive;

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void onLimitedDeck((snapshot) => {
      if (!disposed) setDeck(snapshot);
    }).then((fn) => {
      if (disposed) return fn();
      unlisten = fn;
      void getOverlayLimitedDeck().then((snapshot) => {
        if (!disposed && snapshot) setDeck((current) => current ?? snapshot);
      });
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!deck) return;
    const { cardCache } = useMatchStore.getState();
    const ids = [...new Set([
      ...deck.main.map((entry) => entry.arenaId),
      ...Object.values(cardCache)
        .filter((card) => deck.basics.some((land) => land.nameEn === card.nameEn))
        .map((card) => card.arenaId),
    ])];
    useMatchStore.setState({ limitedDeckCardIds: ids });
    return () => useMatchStore.setState({ limitedDeckCardIds: [] });
  }, [deck]);

  useEffect(() => {
    if (visible && deck && !panel.collapsed) {
      const store = useMatchStore.getState();
      store.ensureCards(store.limitedDeckCardIds);
    }
    requestHotzoneResync();
    return requestHotzoneResync;
  }, [deck, visible, panel.collapsed]);

  if (!deck || !visible) return null;

  const total = (entries: { count: number }[]) => entries.reduce((sum, e) => sum + e.count, 0);
  const source = t(limitedDeckOverlaySourceKey(deck.engineSource));

  return (
    <DraggableOverlayPanel
      panelKey="limitedDeck"
      title={t("overlay.limitedDeckTitle")}
      widthPx={width}
      zIndexClass="z-20"
      alwaysDraggable
      compactFrame
      onMoved={requestHotzoneResync}
    >
      <div className="space-y-1.5">
        <Hotzone id="limited-deck-header" hoverHighlight={false}>
          <div className="flex h-8 items-center gap-1 border-b border-hairline">
            <button
              type="button"
              data-no-drag
              onClick={() => setPanel({ collapsed: !panel.collapsed })}
              className="rounded p-1 text-text-secondary hover:text-text-primary"
              aria-expanded={!panel.collapsed}
              aria-label={t(panel.collapsed ? "overlay.limitedDeckExpand" : "overlay.limitedDeckCollapse")}
            >
              {panel.collapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
            </button>
            <span className="min-w-0 flex-1 truncate text-xs font-semibold text-text-primary">
              {t("overlay.limitedDeckTitle")}
            </span>
            <span
              title={deck.modelId ? `${source} · ${deck.modelId}` : source}
              className="truncate rounded-full border border-accent-pro/40 bg-accent-pro/15 px-1.5 py-0.5 text-[9px] text-accent-pro"
            >
              {deck.modelId ? `${source} · ${deck.modelId}` : source}
            </span>
            <button
              type="button"
              data-no-drag
              onClick={() => setPanel({ visible: false })}
              className="rounded p-1 text-text-secondary hover:text-text-primary"
              aria-label={t("overlay.limitedDeckClose")}
            >
              <X size={14} />
            </button>
          </div>
        </Hotzone>
        <div data-no-drag className="flex cursor-default justify-between px-1 text-[10px] tabular-nums text-text-secondary">
          <span>{t("overlay.limitedDeckSummary", { main: total(deck.main), basics: total(deck.basics) })}</span>
          {!panel.collapsed && <span>{t("limited.workbench.sideboard")} {total(deck.sideboard)}</span>}
        </div>
        {!panel.collapsed && <DeckList deck={deck} />}
      </div>
    </DraggableOverlayPanel>
  );
}
