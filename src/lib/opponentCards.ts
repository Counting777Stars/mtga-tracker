import type { CardMeta, DeckCardEntry, MatchOverlayState } from "@/types/tracker";

export interface MergedOpponentCard {
  card: CardMeta;
  count: number;
  justChanged?: "drawn" | "added" | "played";
}

type OpponentHandSlots = MatchOverlayState["opponentHandSlots"];
type OpponentThreats = MatchOverlayState["opponentThreats"];

/** 合并键：规范化英文牌名（同名异画合并，UX-1 口径）；占位卡/空名回退 arenaId。 */
export function opponentCardKey(card: CardMeta): string {
  const name = card.nameEn.trim().toLowerCase();
  return name.length > 0 && !card.nameEn.startsWith("Card #")
    ? name
    : `arena:${card.arenaId}`;
}

/**
 * 合并「对方牌库」列表的三个数据源（FIX-OPP-COUNT 前端收口）。
 *
 * - `opponentPlayed`：引擎给的「全对局已证实并存张数上界」，**已包含** revealed_hand 条目；
 * - `opponentHandSlots[].revealedCard`：当前已亮手牌子集（同一张牌可能同时出现在上面）；
 * - `opponentThreats`：补漏（避免同名/同 arenaId 重复 +1）。
 *
 * 同键合并必须用 `Math.max`（取上界）而不是相加：此前直接相加导致
 * 「回手 / 被亮明的手牌」被算两次显示 ×2（圣堂猫案例）。Math.max 在
 * 「1 张回手亮明=1」「真 2 张=2」等 5 类边界均数学无损。
 */
export function mergeOpponentCards(
  played: DeckCardEntry[],
  handSlots: OpponentHandSlots,
  threats: OpponentThreats
): MergedOpponentCard[] {
  const byName = new Map<string, MergedOpponentCard>();
  const seenArenaIds = new Set<number>();

  for (const entry of played) {
    const key = opponentCardKey(entry.card);
    seenArenaIds.add(entry.card.arenaId);
    const previous = byName.get(key);
    if (previous) {
      previous.count += entry.remainingCount;
      previous.justChanged = previous.justChanged ?? entry.justChanged;
      continue;
    }
    byName.set(key, {
      card: entry.card,
      count: entry.remainingCount,
      justChanged: entry.justChanged,
    });
  }

  const revealedByKey = new Map<string, MergedOpponentCard>();
  for (const slot of handSlots) {
    const card = slot.revealedCard;
    if (!card) {
      continue;
    }
    const key = opponentCardKey(card);
    const previous = revealedByKey.get(key);
    if (previous) {
      previous.count += 1;
      continue;
    }
    revealedByKey.set(key, { card, count: 1 });
  }

  for (const [key, revealed] of revealedByKey) {
    seenArenaIds.add(revealed.card.arenaId);
    const previous = byName.get(key);
    if (previous) {
      previous.count = Math.max(previous.count, revealed.count);
      continue;
    }
    byName.set(key, revealed);
  }

  for (const threat of threats) {
    const card = threat.card;
    const key = opponentCardKey(card);
    if (seenArenaIds.has(card.arenaId) || byName.has(key)) {
      continue;
    }
    seenArenaIds.add(card.arenaId);
    byName.set(key, { card, count: 1 });
  }

  return [...byName.values()];
}
