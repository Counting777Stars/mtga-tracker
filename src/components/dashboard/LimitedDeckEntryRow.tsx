import type { LimitedDeckEntry } from "@/types/tracker";

export function LimitedDeckEntryRow({
  entry,
  onClick,
}: {
  entry: LimitedDeckEntry;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex w-full items-center justify-between gap-2 rounded-md bg-black/20 px-2 py-1 text-left text-[11px] ${
        onClick ? "hover:bg-white/10" : ""
      }`}
    >
      <span className="truncate text-text-primary">{entry.nameEn}</span>
      <span className="shrink-0 tabular-nums text-text-secondary">
        ×{entry.count}
      </span>
    </button>
  );
}
