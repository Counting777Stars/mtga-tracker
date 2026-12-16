import type { LimitedDeckEntry } from "@/types/tracker";

function aggregate(entries: LimitedDeckEntry[]): LimitedDeckEntry[] {
  const map = new Map<number, LimitedDeckEntry>();
  for (const entry of entries) {
    if (entry.count <= 0) continue;
    const current = map.get(entry.arenaId);
    if (current) current.count += entry.count;
    else map.set(entry.arenaId, { ...entry });
  }
  return [...map.values()].sort(
    (left, right) => left.arenaId - right.arenaId || left.nameEn.localeCompare(right.nameEn)
  );
}

function shift(
  source: LimitedDeckEntry[],
  target: LimitedDeckEntry[],
  arenaId: number
): { source: LimitedDeckEntry[]; target: LimitedDeckEntry[] } {
  const entry = source.find((item) => item.arenaId === arenaId);
  if (!entry) return { source, target };
  const nextSource = entry.count > 1
    ? source.map((item) =>
        item.arenaId === arenaId ? { ...item, count: item.count - 1 } : item
      )
    : source.filter((item) => item.arenaId !== arenaId);
  const nextTarget = aggregate([
    ...target,
    { arenaId: entry.arenaId, nameEn: entry.nameEn, count: 1 },
  ]);
  return { source: nextSource, target: nextTarget };
}

/** Move exactly one copy between main deck and sideboard. */
export function moveDeckEntry(
  main: LimitedDeckEntry[],
  sideboard: LimitedDeckEntry[],
  arenaId: number,
  toSideboard: boolean
): { main: LimitedDeckEntry[]; sideboard: LimitedDeckEntry[] } {
  if (toSideboard) {
    const moved = shift(main, sideboard, arenaId);
    return { main: moved.source, sideboard: moved.target };
  }
  const moved = shift(sideboard, main, arenaId);
  return { main: moved.target, sideboard: moved.source };
}
