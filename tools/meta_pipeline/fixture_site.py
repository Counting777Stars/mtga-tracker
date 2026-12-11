"""离线 fixture 站点：根据合成数据模型渲染出"类 MTGTop8"页面（零网络）。

用途：
- ``python tools/meta_pipeline/pipeline.py --offline-fixtures <dir> ...`` 本地演示/验收；
- ``test_self.py`` 的端到端测试用同一套渲染器（完全离线、不触网）。

**这里生成的所有赛事、牌表、卡名、牌手名都是合成数据**（``Fixture ...``），
不来自任何真实站点抓取；仓库里不允许放真实抓取内容。

数据模型文件：``<fixtures_dir>/site_model.json``，结构见 ``fixtures/site_model.json``。
渲染出的 HTML 结构刻意对齐 MTGTop8 的真实 DOM（最近赛事表、侧栏牌表行、
O14 分区标题、md/sb 牌行），其中还带归档下拉/Decks to Beat 等干扰项，
用来验证解析器只挑"最近赛事"区域、只认侧栏行。
"""

from __future__ import annotations

import html as html_lib
import json
from pathlib import Path
from typing import Dict, List, Tuple

from meta_pipeline import config

DEFAULT_FIXTURES_DIR = Path(__file__).resolve().parent / "fixtures"
MODEL_FILENAME = "site_model.json"

_DISPLAY_NAMES = {
    "ST": "Standard",
    "PI": "Pioneer",
    "HI": "Historic",
    "EDH": "Duel Commander",
    "EXP": "Explorer",
}

# 构筑主牌 21 行共 60 张（行数/总张数都过有效性门槛）。
_MAINBOARD_COPIES = [4] * 8 + [3] * 5 + [2] * 5 + [1] * 3
_SIDEBOARD_SIZE = 7


class FixtureModelError(ValueError):
    """fixture 数据模型不合法。"""


# ---------------------------------------------------------------------------
# 数据模型
# ---------------------------------------------------------------------------


def load_site_model(fixtures_dir) -> dict:
    """加载并粗校验 ``site_model.json``。"""
    path = Path(fixtures_dir) / MODEL_FILENAME
    if not path.is_file():
        raise FixtureModelError(f"缺少 fixture 数据模型: {path}")
    try:
        model = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise FixtureModelError(f"{path} 不是合法 JSON: {exc}") from exc
    validate_site_model(model)
    return model


def validate_site_model(model: dict) -> None:
    if not isinstance(model, dict):
        raise FixtureModelError("fixture 模型顶层必须是对象")
    pool = model.get("card_pool")
    if not isinstance(pool, list) or not pool or not all(
        isinstance(card, str) and card.strip() for card in pool
    ):
        raise FixtureModelError("card_pool 必须是非空字符串数组")
    formats = model.get("formats")
    if not isinstance(formats, dict) or not formats:
        raise FixtureModelError("formats 必须是非空对象")
    for code, fmt in formats.items():
        if not isinstance(fmt, dict):
            raise FixtureModelError(f"formats.{code} 必须是对象")
        kind = fmt.get("kind")
        if kind not in ("constructed", "brawl"):
            raise FixtureModelError(f"formats.{code}.kind 必须是 constructed 或 brawl")
        for key in ("event_base_id", "event_count", "decks_per_event"):
            if not isinstance(fmt.get(key), int) or fmt[key] < 0:
                raise FixtureModelError(f"formats.{code}.{key} 必须是非负整数")
        if kind == "brawl":
            commanders = fmt.get("commanders")
            if not isinstance(commanders, list) or not commanders:
                raise FixtureModelError(f"formats.{code}.commanders 必须是非空数组")
        else:
            names = fmt.get("archetype_names")
            if not isinstance(names, list) or not names:
                raise FixtureModelError(f"formats.{code}.archetype_names 必须是非空数组")


# ---------------------------------------------------------------------------
# 合成牌表
# ---------------------------------------------------------------------------


def _constructed_cards(
    model: dict, format_code: str, archetype_index: int, serial: int
) -> Tuple[Dict[str, int], Dict[str, int]]:
    pool: List[str] = model["card_pool"]
    fmt = model["formats"][format_code]
    names: List[str] = fmt["archetype_names"]
    # 每个原型用池子里一段连续卡（错开，减少原型间重叠）。
    offset = archetype_index * 5
    mainboard: Dict[str, int] = {}
    for line, copies in enumerate(_MAINBOARD_COPIES):
        name = pool[(offset + line) % len(pool)]
        mainboard[name] = mainboard.get(name, 0) + copies
    # 按牌表序号做确定性扰动：部分牌少一张/整行缺席 -> inclusionRate 在样本内有梯度。
    if serial % 4 == 1 and mainboard:
        first = next(iter(mainboard))
        if mainboard[first] > 1:
            mainboard[first] -= 1
    if serial % 3 == 2:
        last = next(reversed(mainboard))
        if len(mainboard) > config.MIN_VALID_MAINBOARD_LINES:
            del mainboard[last]
    if serial % 5 == 3 and len(mainboard) > config.MIN_VALID_MAINBOARD_LINES:
        last = next(reversed(mainboard))
        del mainboard[last]
    sideboard: Dict[str, int] = {}
    for line in range(_SIDEBOARD_SIZE):
        name = pool[(offset + len(_MAINBOARD_COPIES) + line) % len(pool)]
        sideboard[name] = sideboard.get(name, 0) + 2
    if serial % 2 == 1:
        last = next(reversed(sideboard))
        del sideboard[last]
    # 原型名只放在 fixture 数据里供事件页展示；这里不返回。
    _ = names
    return mainboard, sideboard


def _brawl_cards(
    model: dict, format_code: str, commander: str, serial: int
) -> Tuple[Dict[str, int], Dict[str, int]]:
    pool: List[str] = model["card_pool"]
    mainboard: Dict[str, int] = {commander: 1, "Fixture Command Tower": 1}
    target = 100 - sum(mainboard.values())
    card_index = 0
    while target > 0:
        name = pool[(serial * 7 + card_index) % len(pool)]
        copies = 3 if card_index < 30 else 1
        copies = min(copies, target)
        if name in mainboard:
            mainboard[name] += copies
        else:
            mainboard[name] = copies
        target -= copies
        card_index += 1
    return mainboard, {}


# ---------------------------------------------------------------------------
# 事件/牌表模型
# ---------------------------------------------------------------------------


def _rank_for(index: int) -> str:
    if index == 0:
        return "1"
    if index == 1:
        return "2"
    if index in (2, 3):
        return "3-4"
    if 4 <= index <= 7:
        return "5-8"
    return str(index + 1)


def build_events(model: dict, format_code: str) -> List[dict]:
    """生成某站内格式的赛事列表（每场含既定数量的牌表）。"""
    fmt = model["formats"][format_code]
    event_base = int(fmt["event_base_id"])
    event_count = int(fmt["event_count"])
    decks_per_event = int(fmt["decks_per_event"])
    events: List[dict] = []
    for event_index in range(event_count):
        event_id = event_base + event_index
        decks = []
        for deck_index in range(decks_per_event):
            serial = event_index * max(decks_per_event, 1) + deck_index
            deck_id = event_base * 1000 + event_index * 100 + deck_index
            player = f"FixturePlayer{serial + 1:02d}"
            if fmt["kind"] == "brawl":
                commanders = fmt["commanders"]
                commander = commanders[serial % len(commanders)]
                mainboard, sideboard = _brawl_cards(
                    model, format_code, commander, serial
                )
                archetype = commander
            else:
                names = fmt["archetype_names"]
                archetype_index = serial % len(names)
                archetype = names[archetype_index]
                mainboard, sideboard = _constructed_cards(
                    model, format_code, archetype_index, serial
                )
            decks.append(
                {
                    "deck_id": str(deck_id),
                    "rank": _rank_for(deck_index),
                    "archetype": archetype,
                    "player": player,
                    "mainboard": mainboard,
                    "sideboard": sideboard,
                }
            )
        events.append({"event_id": str(event_id), "decks": decks})
    return events


# ---------------------------------------------------------------------------
# HTML 渲染
# ---------------------------------------------------------------------------


def _render_format_page(
    format_code: str, events: List[dict]
) -> str:
    display = _DISPLAY_NAMES.get(format_code, format_code)
    rows: List[str] = []
    for index, event in enumerate(events):
        event_id = event["event_id"]
        location = (
            f' @ <a class=und href=event?e={event_id}&f={format_code}>Fixture City</a>'
            if index % 3 == 0
            else ""
        )
        rows.append(
            "<tr class=hover_tr>"
            f'<td width=70% class=S14><a href=event?e={event_id}&f={format_code}>'
            f"Fixture {display} Event {index + 1}</a>{location} "
            '<span class=new>NEW</span></td>'
            '<td align=right width=12% class=S12>01/01/26</td>'
            "</tr>"
        )
    # 干扰项 1：最近赛事表之前的归档下拉（旧 event 链接，解析器必须忽略）。
    archive_options = "".join(
        f'<option value="event?e={9000 + index}&f={format_code}">Old {index}</option>'
        for index in range(3)
    )
    # 干扰项 2：分页 + Most Played Cards + Decks to Beat（区域结束标记之后的旧链接）。
    decks_to_beat = "".join(
        f'<option value="event?e={9500 + index}&f={format_code}">D2B {index}</option>'
        for index in range(3)
    )
    return (
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n<head>\n"
        f"<title>{display} events and metagame @ fixture</title>\n"
        "</head>\n<body>\n"
        f'<select name=archive_d1>{archive_options}</select>\n'
        '<div class=w_title align=center>LAST 20 EVENTS'
        '<div class=c_tl></div><div class=c_tr></div>'
        '<div class=c_bl></div><div class=c_br></div></div>\n'
        '<table border=0 class=Stable width=98% align=center>\n'
        + "\n".join(rows)
        + "\n</table>\n"
        '<div style="display:flex;justify-content:center;margin:5px;">'
        '<div class=Nav_PN_no>Prev</div><div class=Nav_cur>1</div></div>\n'
        '<div class=w_title align=center>MOST PLAYED CARDS'
        '<div class=c_tl></div></div>\n'
        f'<select name=archive_d2b>{decks_to_beat}</select>\n'
        "</body></html>\n"
    )


def _render_deck_row(
    format_code: str, event_id: str, deck: dict, row_class: str
) -> str:
    deck_id = deck["deck_id"]
    return (
        f'<div class={row_class} style="padding:3px 0px 3px 0px;" align=left>\n'
        '  <div style="display:flex;align-items:center;">\n'
        f'    <div style="width:42px;" align=center class=S14>{deck["rank"]}</div>\n'
        '    <div style="width:80px;height:40px;background:black;">'
        f'<a href=?e={event_id}&d={deck_id}&f={format_code}>'
        "<img src=/metas_thumbs/1.jpg></a></div>\n"
        '    <div style="flex:1;">\n'
        '      <div class=S14 style="width:100%;padding-left:4px;margin-bottom:4px;">'
        f'<a href=?e={event_id}&d={deck_id}&f={format_code}>{html_lib.escape(deck["archetype"])}</a> </div>\n'
        '      <div style="margin-right:10px;" align=right class=G11>'
        f'<a class=player href=search?player={deck["player"]}>{deck["player"]}</a></div>\n'
        "    </div>\n"
        "  </div>\n"
        "</div>\n"
    )


def _render_event_page(
    format_code: str, event: dict, event_index: int, has_prev: bool
) -> str:
    display = _DISPLAY_NAMES.get(format_code, format_code)
    decks = event["decks"]
    rows = "\n".join(
        _render_deck_row(
            format_code,
            event["event_id"],
            deck,
            "chosen_tr" if index == 0 else "hover_tr",
        )
        for index, deck in enumerate(decks)
    )
    first = decks[0] if decks else None
    title = f"#1 {first['archetype']} - " if first else ""
    player = first["player"] if first else ""
    return (
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n<head>\n"
        f"<title>{display} event - Fixture Event @ fixture</title>\n"
        "<script>function AffCard(id,pname,MTGO_ID,ch_price){var x=id;}</script>\n"
        "</head>\n<body>\n"
        '<div class=event_title>Fixture event page (synthetic)</div>\n'
        '<div class=w_title align=center>\n'
        '  <div style="display:flex;justify-content:space-evenly;align-items:center;">\n'
        f'    <div class=event_title>Fixture {display} Event {event_index + 1}</div>\n'
        f'    <div class=event_title>{title}'
        f'<a class=player_big href=search?player={player}>{player}</a></div>\n'
        f'    <div class=event_title><a class=arrow href=?e={event["event_id"]}'
        f'&d={first["deck_id"] if first else 0}&f={format_code}>&rarr;</a></div>\n'
        "  </div>\n"
        "</div>\n"
        '<div style="display:flex;">\n'
        '  <div style="width:25%;"><div style="background:#00528b;padding-bottom:4px;">'
        '<div style="margin:0px 4px 0px 4px;">\n'
        '<div class=S14 align=center style="background:white;margin-bottom:4px;">\n'
        f'  <div class=meta_arch style="padding:2px;">{display} <img src=/graph/star.png></div>\n'
        '  <div style="margin-bottom:5px;">8 players - 01/01/26</div>\n'
        '  <div class=S10>Source: <a target=_blank href=https://fixtures.invalid/source>fixture</a></div>\n'
        "</div>\n"
        f"{rows}"
        "</div></div></div>\n"
        '  <div style="width:75%;padding:5px;">event page has no full decklist in text mode</div>\n'
        "</div>\n"
        "</body></html>\n"
    )


def _split_sections(
    mainboard: Dict[str, int], brawl: bool
) -> List[Tuple[str, List[Tuple[str, int]]]]:
    items = list(mainboard.items())
    if brawl:
        commander = items[0]
        rest = items[1:]
        third = max(1, len(rest) // 3)
        return [
            ("COMMANDER", [commander]),
            (f"{third} LANDS", rest[:third]),
            (f"{len(rest) - third} CREATURES", rest[third:]),
        ]
    third = max(1, len(items) // 3)
    return [
        ("20 LANDS", items[:third]),
        ("12 CREATURES", items[third : 2 * third]),
        ("28 INSTANTS and SORC.", items[2 * third :]),
    ]


def _render_card_row(
    row_prefix: str, deck_id: str, index: int, name: str, copies: int
) -> str:
    encoded = html_lib.escape(name, quote=True)
    set_code = f"fix{index % 10:02d}"
    return (
        f'<div id={row_prefix}{deck_id}_{index} class="deck_line hover_tr" '
        f"onclick=\"AffCard('{set_code}','{encoded}','','');\">"
        f"{copies} <span class=L14>{encoded}</span> </div>"
    )


def _render_deck_page(
    format_code: str, event: dict, deck: dict, event_index: int
) -> str:
    display = _DISPLAY_NAMES.get(format_code, format_code)
    brawl = format_code == "EDH"
    sections = _split_sections(deck["mainboard"], brawl)
    mainboard_html: List[str] = []
    row_index = 0
    for title, cards in sections:
        mainboard_html.append(f'<div class=O14 style="margin-top:5px;">{title}</div>')
        for name, copies in cards:
            # Duel Commander 的指挥官行在真实站点里 id 前缀是 sb，用分区标题区分主/备。
            prefix = (
                "sb"
                if brawl and title.upper().startswith("COMMANDER")
                else "md"
            )
            mainboard_html.append(
                _render_card_row(prefix, deck["deck_id"], row_index, name, copies)
            )
            row_index += 1
    sideboard_html: List[str] = []
    if deck["sideboard"]:
        sideboard_html.append('<div class=O14 style="margin-top:5px;">SIDEBOARD</div>')
        for index, (name, copies) in enumerate(deck["sideboard"].items()):
            sideboard_html.append(
                _render_card_row("sb", deck["deck_id"], 500 + index, name, copies)
            )
    return (
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n<head>\n"
        f"<title>{display} deck - Fixture @ fixture</title>\n"
        "<script>function AffCard(id,pname,MTGO_ID,ch_price){var x=id;}</script>\n"
        "</head>\n<body>\n"
        '<div class=w_title align=center>\n'
        '  <div style="display:flex;justify-content:space-evenly;align-items:center;">\n'
        f'    <div class=event_title>Fixture {display} Event {event_index + 1}</div>\n'
        f'    <div class=event_title>#1 {html_lib.escape(deck["archetype"])} - '
        f'<a class=player_big href=search?player={deck["player"]}>{deck["player"]}</a></div>\n'
        "  </div>\n"
        "</div>\n"
        '<div style="display:flex;justify-content:space-evenly;">'
        '<div class=Nav_buy>Card Kingdom</div>'
        '<div class=S14>MD <span class=O14>'
        f"{sum(deck['mainboard'].values())}</span> SB <span class=O14>"
        f"{sum(deck['sideboard'].values())}</span></div></div>\n"
        '<div style="display:flex;align-content:stretch;">\n'
        '  <div style="margin:3px;flex:1;" align=left>\n'
        + "\n".join(mainboard_html)
        + "\n  </div>\n"
        '  <div style="margin:3px;flex:1;" align=left>\n'
        + "\n".join(sideboard_html)
        + "\n  </div>\n"
        "</div>\n"
        '<div id=card_div style="width:100%;visibility:visible;"></div>\n'
        "</body></html>\n"
    )


# ---------------------------------------------------------------------------
# 站点路由
# ---------------------------------------------------------------------------


def render_site(model: dict) -> Dict[str, str]:
    """渲染整套 fixture 站点：URL（与真实站点同构）-> HTML 文本。"""
    pages: Dict[str, str] = {}
    for format_code in model["formats"]:
        events = build_events(model, format_code)
        pages[config.format_url(format_code)] = _render_format_page(
            format_code, events
        )
        for event_index, event in enumerate(events):
            pages[config.event_url(event["event_id"], format_code)] = (
                _render_event_page(format_code, event, event_index, event_index > 0)
            )
            for deck in event["decks"]:
                pages[
                    config.deck_url(event["event_id"], deck["deck_id"], format_code)
                ] = _render_deck_page(format_code, event, deck, event_index)
    return pages


def load_and_render(fixtures_dir) -> Dict[str, str]:
    return render_site(load_site_model(fixtures_dir))
