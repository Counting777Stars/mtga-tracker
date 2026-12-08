import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { Hotzone } from "./Hotzone";
import { requestHotzoneResync } from "@/stores/hotzoneStore";
import type { DeckCardEntry } from "@/types/tracker";

interface ZoneSectionProps {
  title: string;
  entries: DeckCardEntry[];
  /** 每块区域独立的 heat id（锁定态只有热区可点）。 */
  hotzoneId: string;
  defaultOpen?: boolean;
}

/** 折叠式坟场/放逐区（3c-2 / ruling D5）；表头是热区，锁定态也能点开。 */
export function ZoneSection({
  title,
  entries,
  hotzoneId,
  defaultOpen = false,
}: ZoneSectionProps) {
  const [open, setOpen] = useState(defaultOpen);

  useEffect(() => {
    // D-R4：展开/收起会把同面板内下方兄弟热区整体推移（自身宽高不变，
    // ResizeObserver 不触发），这里主动请求一次全局坐标重同步。
    requestHotzoneResync();
  }, [open, entries.length]);

  if (entries.length === 0) {
    return null;
  }

  return (
    <div className="border-t border-hairline pt-1">
      <Hotzone id={hotzoneId} className="rounded">
        <button
          type="button"
          onClick={() => setOpen((value) => !value)}
          className="flex w-full items-center justify-between gap-1 px-1 py-0.5 text-[10px] text-text-secondary transition-colors hover:text-text-primary"
        >
        <span className="flex items-center gap-1 truncate">
          {open ? (
            <ChevronDown className="h-3 w-3 shrink-0" />
          ) : (
            <ChevronRight className="h-3 w-3 shrink-0" />
          )}
          <span className="truncate">{title}</span>
        </span>
          <span className="shrink-0 rounded-full bg-white/10 px-1.5 tabular-nums">
            {entries.reduce((sum, entry) => sum + entry.initialCount, 0)}
          </span>
        </button>
      </Hotzone>
      {open && (
        <div className="overlay-scroll max-h-[180px] space-y-1 overflow-y-auto pr-0.5">
          {entries.map((entry) => (
            <CardBar
              key={`zone-${hotzoneId}-${entry.card.arenaId}`}
              hoverId={`zone-${hotzoneId}-${entry.card.arenaId}`}
              card={entry.card}
              context="match"
              rightText={`×${entry.initialCount}`}
            />
          ))}
        </div>
      )}
    </div>
  );
}
