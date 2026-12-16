import { createContext, useContext, useLayoutEffect, useRef, useState } from "react";
import type { Dispatch, ReactNode, SetStateAction } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { getDisplayFrontName } from "@/components/card/colorStyle";
import { previewBox } from "@/lib/dashboardPreview";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CardMeta } from "@/types/tracker";
import { CardImageSlot } from "./CardImageSlot";

type Target = { node: HTMLElement; id: number };
const Preview = createContext<{
  active: Target | null;
  setActive: Dispatch<SetStateAction<Target | null>>;
} | null>(null);

export function DashboardPreview({ route, children }: { route: string; children: ReactNode }) {
  const [active, setActive] = useState<Target | null>(null);
  useLayoutEffect(() => setActive(null), [route]);
  useLayoutEffect(() => {
    const clear = () => setActive(null);
    const escape = (e: KeyboardEvent) => { if (e.key === "Escape") clear(); };
    window.addEventListener("keydown", escape);
    window.addEventListener("scroll", clear, true);
    window.addEventListener("resize", clear);
    window.addEventListener("blur", clear);
    document.addEventListener("visibilitychange", clear);
    return () => {
      window.removeEventListener("keydown", escape);
      window.removeEventListener("scroll", clear, true);
      window.removeEventListener("resize", clear);
      window.removeEventListener("blur", clear);
      document.removeEventListener("visibilitychange", clear);
    };
  }, []);
  return <Preview.Provider value={{ active, setActive }}>{children}</Preview.Provider>;
}

/** Keep the current card prop live for image hydration and card-language changes. */
export function PreviewTarget({ card, children }: { card: CardMeta; children: ReactNode }) {
  const context = useContext(Preview);
  const lang = useSettingsStore((s) => s.preferredArtLang);
  const ref = useRef<HTMLDivElement>(null);
  const setActive = context?.setActive;
  const id = card.arenaId;
  useLayoutEffect(() => {
    const node = ref.current;
    return () => setActive?.(old => old?.node === node && old.id === id ? null : old);
  }, [id, setActive]);
  const show = () => { if (ref.current) setActive?.({ node: ref.current, id }); };
  const hide = () => {
    const node = ref.current;
    setActive?.(old => old?.node === node ? null : old);
  };
  const active = context?.active;
  const name = getDisplayFrontName(card, lang);
  return <div ref={ref} tabIndex={0} role="group" aria-label={name}
    className="min-w-0 rounded focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent-trick"
    onPointerEnter={show} onPointerLeave={hide} onPointerCancel={hide}
    onFocus={show} onBlur={hide}>
    {children}
    {active && active.node === ref.current && active.id === id &&
      createPortal(<Faces card={card} name={name} node={active.node} />, document.body)}
  </div>;
}

function Faces({ card, name, node }: { card: CardMeta; name: string; node: HTMLElement }) {
  const { t } = useTranslation();
  const lang = useSettingsStore((s) => s.preferredArtLang);
  const back = (lang === "zh" && card.backZhName) || card.nameEn.split(" // ")[1] || t("overlay.backFace");
  const bounds = previewBox(node.getBoundingClientRect(), innerWidth, innerHeight, card.isDfc);
  const faces = [{ label: name, path: card.localFrontImgPath }];
  if (card.isDfc) faces.push({ label: back, path: card.localBackImgPath });
  const isCardZh = lang === "zh";
  const needsZhSupplemental =
    isCardZh && Boolean(card.localFrontImgPath) && card.frontImgLang === "en" && Boolean(card.zhText);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [totalHeight, setTotalHeight] = useState(bounds.height);

  useLayoutEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const measure = () => {
      const h = el.getBoundingClientRect().height;
      setTotalHeight((prev) => (Math.abs(prev - h) < 0.5 ? prev : h));
    };
    measure();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(el);
    return () => observer?.disconnect();
  }, [bounds.height, needsZhSupplemental, card.arenaId, lang]);

  const clampedTop = Math.max(8, Math.min(innerHeight - 8 - totalHeight, bounds.top));

  return <div ref={containerRef} aria-hidden="true"
    style={{ left: bounds.left, top: clampedTop, width: bounds.width }}
    className="pointer-events-none fixed z-50 space-y-2">
    <div style={{ height: bounds.height }} className="flex gap-2 rounded-lg bg-surface shadow-2xl">
      {faces.map(({ label, path }, index) => <CardImageSlot key={index}
        localPath={path} alt={label} emptyLabel={label} colors={card.colors}
        aspectClass="min-w-0 flex-1 h-full break-words" />)}
    </div>
    {needsZhSupplemental && (
      <div className="max-h-[38vh] overflow-y-auto rounded-lg frosted-panel px-3 py-2 text-[10px] leading-relaxed text-text-primary shadow-xl">
        <div className="mb-0.5 text-[10px] font-semibold text-accent-trick">
          {t("overlay.zhOracleToggle")} · {name}
        </div>
        <div className="whitespace-pre-line">{card.zhText}</div>
        {card.isDfc && card.backZhText && (
          <div className="mt-1.5 border-t border-hairline pt-1.5">
            <div className="mb-0.5 text-[10px] font-semibold text-accent-trick">{back}</div>
            <div className="whitespace-pre-line">{card.backZhText}</div>
          </div>
        )}
      </div>
    )}
  </div>;
}
