import { useEffect, useState } from "react";
import { useSettingsStore } from "@/stores/settingsStore";
import { lookupCardsBatch, onCardsImagesHydrated } from "./tauri";
import type { CardMeta } from "@/types/tracker";
type Cards = Record<number, CardMeta>;
export function useLocalCards(ids: number[], hydrateImages = false, formatKey?: string) {
  const lang = useSettingsStore(s => s.preferredArtLang);
  const [cards, setCards] = useState<Cards>({});
  useEffect(() => {
    let stale = false;
    const wanted = new Set(ids);
    const unique = [...wanted];
    setCards({});
    const off = onCardsImagesHydrated(items => {
      if (stale) return;
      const changed = items.filter(item => wanted.has(item.arenaId) && item.card);
      if (changed.length) setCards(old => {
        const next = { ...old };
        for (const { arenaId, card } of changed) {
          if (!card) continue;
          next[arenaId] = formatKey ? { ...card, limitedRating: old[arenaId]?.limitedRating } : card;
        }
        return next;
      });
    });
    void (async () => {
      for (let i=0; i<unique.length && !stale; i+=200) {
        const items = await lookupCardsBatch(unique.slice(i,i+200),lang,hydrateImages,false,formatKey);
        if (!stale) setCards(old => {
          const next = { ...old };
          for (const { arenaId, card } of items) {
            if (!card) continue;
            const hydrated = old[arenaId];
            next[arenaId] = hydrated && formatKey
              ? { ...hydrated, limitedRating: card.limitedRating }
              : hydrated ?? card;
          }
          return next;
        });
      }
    })().catch(() => undefined);
    return () => { stale=true; void off.then(stop=>stop()); };
  }, [ids, lang, hydrateImages, formatKey]);
  return cards;
}
