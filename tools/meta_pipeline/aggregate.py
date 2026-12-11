"""把解析后的牌表聚合为冻结 schema 的统计结构。

规则（与 README 的"聚合口径"一致，也是冻结契约的一部分）：

- ``sampleSize``：该赛制本次聚合使用的**有效牌表**总数（含未达原型门槛的单份牌表）；
- 构筑原型至少 ``MIN_ARCHETYPE_DECKS``（2）份牌表才独立入榜，``metaShare`` =
  该原型牌表数 / sampleSize；
- ``inclusionRate`` = 该原型样本内"带这张牌的牌表数 / 该原型牌表数"（主/备分开算）；
- ``avgCopies`` = 该原型样本内该牌总张数 / 该原型牌表数（没带的按 0 计）；
- 排序固定为 (数值降序, 卡名/原型名的 casefold 升序)，保证 JSON 字节稳定；
- Brawl（MTGTop8 EDH = Duel Commander，proxy）只输出 ``staples``：
  所有有效牌表的主牌/指挥官区并集，``inclusionRate`` = 带牌牌表数 / sampleSize。
"""

from __future__ import annotations

import re
import unicodedata
from collections import Counter
from dataclasses import dataclass
from typing import Dict, List, Sequence, Tuple

from meta_pipeline import config


@dataclass
class DeckSample:
    """一份有效牌表的聚合输入（不再是原始牌表文本）。"""

    archetype: str
    mainboard: Dict[str, int]
    sideboard: Dict[str, int]


def _round(value: float, digits: int) -> float:
    return round(float(value), digits)


def _sort_key_name(entry: dict) -> Tuple[float, str]:
    return (-float(entry["inclusionRate"]), entry["nameEn"].casefold())


def slugify_archetype(name: str) -> str:
    """原型名 -> 稳定 ASCII id；纯符号名兜底为 ``archetype``。"""
    normalized = unicodedata.normalize("NFKD", name)
    ascii_name = normalized.encode("ascii", "ignore").decode("ascii")
    slug = re.sub(r"[^a-z0-9]+", "-", ascii_name.lower()).strip("-")
    return slug or "archetype"


def aggregate_constructed(
    samples: Sequence[DeckSample],
) -> Tuple[int, List[dict]]:
    """返回 (sampleSize, archetypes)。原型门槛、占比、卡牌统计都按契约计算。"""
    total = len(samples)
    if total == 0:
        return 0, []

    grouped: Dict[str, List[DeckSample]] = {}
    for sample in samples:
        grouped.setdefault(sample.archetype, []).append(sample)

    archetypes: List[dict] = []
    for name, decks in grouped.items():
        if len(decks) < config.MIN_ARCHETYPE_DECKS:
            continue
        deck_count = len(decks)
        mainboard_decks: Counter = Counter()
        mainboard_copies: Counter = Counter()
        sideboard_decks: Counter = Counter()
        for deck in decks:
            mainboard_decks.update(deck.mainboard.keys())
            mainboard_copies.update(deck.mainboard)
            sideboard_decks.update(deck.sideboard.keys())

        mainboard_cards = [
            {
                "nameEn": card,
                "inclusionRate": _round(
                    copies / deck_count, config.INCLUSION_RATE_DECIMALS
                ),
            }
            for card, copies in mainboard_decks.items()
        ]
        mainboard_cards.sort(key=_sort_key_name)

        sideboard_cards = [
            {
                "nameEn": card,
                "inclusionRate": _round(
                    copies / deck_count, config.INCLUSION_RATE_DECIMALS
                ),
            }
            for card, copies in sideboard_decks.items()
        ]
        sideboard_cards.sort(key=_sort_key_name)

        signature_cards = [
            {
                "nameEn": card["nameEn"],
                "inclusionRate": card["inclusionRate"],
                "avgCopies": _round(
                    mainboard_copies[card["nameEn"]] / deck_count,
                    config.AVG_COPIES_DECIMALS,
                ),
            }
            for card in mainboard_cards[: config.SIGNATURE_CARD_LIMIT]
        ]

        archetypes.append(
            {
                "id": "",  # 排序后统一分配，保证稳定
                "name": name,
                "metaShare": _round(deck_count / total, config.META_SHARE_DECIMALS),
                "signatureCards": signature_cards,
                "mainboardCards": mainboard_cards,
                "sideboardCards": sideboard_cards,
            }
        )

    archetypes.sort(key=lambda item: (-item["metaShare"], item["name"].casefold()))
    _assign_archetype_ids(archetypes)
    return total, archetypes


def _assign_archetype_ids(archetypes: List[dict]) -> None:
    used: Dict[str, int] = {}
    for archetype in archetypes:
        base = slugify_archetype(archetype["name"])
        count = used.get(base, 0) + 1
        used[base] = count
        archetype["id"] = base if count == 1 else f"{base}-{count}"


def aggregate_brawl(samples: Sequence[DeckSample]) -> Tuple[int, List[dict]]:
    """返回 (sampleSize, staples)：跨全部有效牌表统计主牌/指挥官区卡牌命中率。"""
    total = len(samples)
    if total == 0:
        return 0, []
    decks_with_card: Counter = Counter()
    for sample in samples:
        decks_with_card.update(sample.mainboard.keys())
    staples = [
        {
            "nameEn": card,
            "inclusionRate": _round(
                count / total, config.INCLUSION_RATE_DECIMALS
            ),
        }
        for card, count in decks_with_card.items()
    ]
    staples.sort(key=_sort_key_name)
    return total, staples
