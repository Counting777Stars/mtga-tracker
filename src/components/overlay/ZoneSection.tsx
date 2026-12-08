import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { CardBar } from "@/components/card/CardBar";
import { useInteractiveHotzone } from "@/hooks/useInteractiveHotzone";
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
  // D-Q2：热区注册 + pointer-events-auto 双绑定，否则 DOM 继承 pointer-events:none 会吞点击。
  const headerRef = useInteractiveHotzone<HTMLButtonElement>(hotzoneId);

  if (entries.length === 0) {
    return null;
  }

  return (
    <div className="border-t border-hairline pt-1">
      <button
        ref={headerRef}
        type="button"
        onClick={() => setOpen((value) => !value)}
        className="pointer-events-auto flex w-full items-center justify-between gap-1 rounded px-1 py-0.5 text-[10px] text-text-secondary transition-colors hover:bg-white/5 hover:text-text-primary"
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
