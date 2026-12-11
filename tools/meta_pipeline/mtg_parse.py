"""MTGTop8 页面解析（纯正则 + 标准库 ``html``，不依赖第三方 HTML 库）。

解析口径以 2026-12 实测的服务端渲染 HTML 为准（页面全部为 ISO-8859-1，
关键结构见 :mod:`meta_pipeline.fetcher` 与 README 的"解析口径"一节）：

1. **赛制页** ``/format?f=ST``
   - ``<div class=w_title align=center>LAST 20 EVENTS`` 之后、``MOST PLAYED CARDS``
     （或分页/下一标题）之前为最近赛事表；
   - 行内是 ``<a href=event?e=<id>&f=ST>``，同一行可能重复（地点链接）需去重。
   - 页面其他位置（归档下拉、Decks to Beat/Rogue Corner）也有 event 链接，必须排除。

2. **赛事页** ``/event?e=<id>&f=ST``
   - 左侧栏每份牌表固定为：
     ``<div ... align=center class=S14>名次</div>`` +
     ``<div style="width:80px;height:40px;background:black;"><a href=?e=..&d=..&f=..><img ...></a></div>`` +
     ``<div style="flex:1;"><div class=S14 ...><a href=?e=..&d=..&f=..>原型名</a>``；
   - 名次可能是 ``1`` / ``3-4`` / ``5-8``；侧栏顺序即名次顺序。
   - 牌手名在 ``<a class=player ...>`` 中，本模块**从不捕获**。

3. **牌表页** ``/event?e=<id>&d=<deck>&f=ST``
   - 文本牌表区从 ``align-content:stretch`` 到 ``id=card_div`` 之前；
   - 分区标题 ``<div class=O14 ...>20 LANDS</div>`` / ``SIDEBOARD`` /
     ``COMMANDER``（Duel Commander 指挥官行与构筑主牌同在文本区；指挥官行的
     id 前缀可能是 ``sb``，因此必须按分区标题而不是 id 前缀区分主/备）；
   - 牌行 ``<div id=md... class="deck_line hover_tr" ...>4 <span class=L14>卡名</span>``。

解析失败时返回空结果/跳过该行，绝不抛异常；调用方统计失败数并决定是否保留旧快照。
"""

from __future__ import annotations

import html as html_lib
import re
from dataclasses import dataclass, field
from typing import List, Optional, Tuple

from meta_pipeline import config

# ---------------------------------------------------------------------------
# 赛制页：最近赛事列表
# ---------------------------------------------------------------------------

_FORMAT_EVENTS_START = re.compile(r"LAST\s+\d+\s+EVENTS", re.IGNORECASE)
_FORMAT_EVENTS_END = re.compile(
    r"MOST\s+PLAYED\s+CARDS|Decks\s+to\s+[Bb]eat|Rogue\s+[Cc]orner|Nav_PN_no|<div class=w_title",
    re.IGNORECASE,
)


def parse_format_events(
    html: str, site_code: str, max_events: int = 20
) -> List[str]:
    """返回赛制页"最近赛事"列表中的 event id（原顺序、去重、最多 max_events）。"""
    marker = _FORMAT_EVENTS_START.search(html)
    if not marker:
        return []
    tail = html[marker.end() : marker.end() + 60000]
    end = _FORMAT_EVENTS_END.search(tail)
    block = tail[: end.start()] if end else tail
    pattern = re.compile(
        r"event\?e=(\d+)&(?:amp;)?f=" + re.escape(site_code) + r"(?=[&\"'\s>])"
    )
    events: List[str] = []
    for match in pattern.finditer(block):
        event_id = match.group(1)
        if event_id not in events:
            events.append(event_id)
            if len(events) >= max_events:
                break
    return events


# ---------------------------------------------------------------------------
# 赛事页：Top 8 牌表引用
# ---------------------------------------------------------------------------

_EVENT_DECK_ROW = re.compile(
    # 名次 div（S14 与 align=center 的前后顺序可能变化，容忍两种写法）
    r'<div[^>]*class=["\']?S14["\']?[^>]*>\s*[0-9][0-9\-]*\s*</div>\s*'
    # 牌表缩略图（侧栏行独有；页头箭头链接没有 img）
    r'<div style="width:80px;height:40px;background:black;">\s*'
    r"<a href=\?e=(\d+)&d=(\d+)&f=([A-Za-z0-9]+)><img[^>]*>\s*</a></div>\s*"
    # 原型名链接
    r'<div style="flex:1;">\s*<div[^>]*class=["\']?S14["\']?[^>]*>\s*'
    r"<a href=\?e=\1&d=\2&f=\3>([^<]*)</a>",
    re.DOTALL,
)


@dataclass(frozen=True)
class DeckRef:
    """一份牌表的引用：赛事 id + 牌表 id + 站内格式码 + 原型名。绝不包含牌手名。"""

    event_id: str
    deck_id: str
    site_code: str
    archetype: str


def parse_event_deck_refs(
    html: str, event_id: str, site_code: str, max_decks: int = 8
) -> List[DeckRef]:
    """解析赛事页侧栏的前 max_decks 份牌表（侧栏顺序即名次顺序）。"""
    refs: List[DeckRef] = []
    seen = set()
    for match in _EVENT_DECK_ROW.finditer(html):
        row_event, deck_id, row_code, raw_name = match.groups()
        if row_event != str(event_id):
            continue
        if deck_id in seen:
            continue
        name = normalize_archetype_name(raw_name)
        if not name:
            continue
        seen.add(deck_id)
        refs.append(
            DeckRef(
                event_id=row_event,
                deck_id=deck_id,
                site_code=row_code or site_code,
                archetype=name,
            )
        )
        if len(refs) >= max_decks:
            break
    return refs


# ---------------------------------------------------------------------------
# 牌表页：主牌 / SIDEBOARD
# ---------------------------------------------------------------------------

_DECK_REGION_START = "align-content:stretch"
_DECK_REGION_END = "id=card_div"

_DECKLINE_TOKEN = re.compile(
    # 分区标题：<div class=O14 ...>20 LANDS</div>
    r"<div class=O14[^>]*>\s*([^<]+?)\s*</div>"
    # 牌行：<div id=md... class="deck_line...">4 <span class=L14>Card Name</span>
    r"|<div id=(md|sb)[A-Za-z0-9_]+ class=\"?deck_line[^>]*>\s*(\d+)\s*"
    r"<span class=L14>(.*?)</span>",
    re.DOTALL,
)

_SIDEBOARD_MARKERS = ("SIDEBOARD", "SIDE BOARD")


@dataclass
class ParsedDeck:
    """一份牌表解析结果（已分主/备，卡名已 HTML 反转义）。"""

    mainboard: List[Tuple[str, int]] = field(default_factory=list)
    sideboard: List[Tuple[str, int]] = field(default_factory=list)
    sections: List[str] = field(default_factory=list)

    @property
    def mainboard_cards(self) -> int:
        return sum(copies for _, copies in self.mainboard)

    @property
    def mainboard_lines(self) -> int:
        return len(self.mainboard)


def parse_decklist(html: str) -> ParsedDeck:
    """解析牌表页的文本牌表区；结构缺失时返回空结果。"""
    start = html.find(_DECK_REGION_START)
    if start < 0:
        return ParsedDeck()
    end = html.find(_DECK_REGION_END, start)
    region = html[start:end] if end >= 0 else html[start:]

    deck = ParsedDeck()
    zone: Optional[bool] = None  # True=sideboard, False=mainboard, None=未知（按 id 前缀兜底）
    for match in _DECKLINE_TOKEN.finditer(region):
        section, row_prefix, count_text, name_text = match.groups()
        if section is not None:
            title = normalize_whitespace(html_lib.unescape(section))
            if title:
                deck.sections.append(title)
                zone = any(marker in title.upper() for marker in _SIDEBOARD_MARKERS)
            continue
        try:
            copies = int(count_text)
        except (TypeError, ValueError):
            continue
        if copies <= 0 or copies > 99:
            continue
        name = normalize_card_name(name_text)
        if not name:
            continue
        # 真实站点里 Duel Commander 指挥官行也用 sb 前缀，所以优先看分区标题；
        # 只有分区缺失（畸形页面）时才退回 id 前缀判断。
        is_sideboard = zone if zone is not None else row_prefix == "sb"
        if is_sideboard:
            deck.sideboard.append((name, copies))
        else:
            deck.mainboard.append((name, copies))
    return deck


# ---------------------------------------------------------------------------
# 规范化辅助
# ---------------------------------------------------------------------------


def normalize_whitespace(value: str) -> str:
    return re.sub(r"\s+", " ", html_lib.unescape(value or "")).strip()


def normalize_archetype_name(value: str) -> str:
    return normalize_whitespace(value)


def normalize_card_name(value: str) -> str:
    # 卡名可能含 &（&amp;）、撇号等；HTML 反转义后统一空白。
    return normalize_whitespace(value)


def is_valid_deck(deck: ParsedDeck) -> bool:
    """有效牌表门槛：主牌去重行数 + 总张数都达到下限。"""
    return (
        deck.mainboard_lines >= config.MIN_VALID_MAINBOARD_LINES
        and deck.mainboard_cards >= config.MIN_VALID_MAINBOARD_CARDS
    )
