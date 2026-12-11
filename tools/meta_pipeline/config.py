"""Phase 4B-1 离线 Meta 快照管线的冻结常量。

本模块只放"契约"：赛制键、抓取预算、超时/延迟、聚合门槛、输出 schema 版本。
所有抓取与输出逻辑都从这些常量取值，禁止在别处散落魔法数字。

数据来源：MTGTop8（https://mtgtop8.com/）。仓库里只允许出现聚合统计，
禁止写入原始牌表、牌手名、卡图或规则文本；抓取到的页面内容只在内存中
用于解析，不落盘。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Dict, Optional, Tuple

# ---------------------------------------------------------------------------
# 输出契约（Neon 冻结 schemaVersion=1）
# ---------------------------------------------------------------------------

SCHEMA_VERSION = 1

SOURCE = "MTGTop8"
LICENSE = "详见源站；仅聚合统计"
BASE_URL = "https://mtgtop8.com"

# 冻结赛制键（顺序即 manifest.formats 的写出顺序）
FROZEN_FORMAT_KEYS: Tuple[str, ...] = (
    "standard",
    "pioneer",
    "historic",
    "historic_brawl",
    "timeless",
)

TIMELESS_KEY = "timeless"

# ---------------------------------------------------------------------------
# 抓取礼貌与预算（必须生效）
# ---------------------------------------------------------------------------

#: 每次 HTTP 请求之间的最小间隔（MTGTop8 robots/Crawl-delay 为 5 秒）。
CRAWL_DELAY_SECONDS = 5.0

#: 固定 User-Agent（不随请求变化，便于源站识别与限流）。
USER_AGENT = (
    "mtga-tracker-meta-pipeline/1.0 "
    "(+https://github.com/Counting777Stars/mtga-tracker; meta aggregation; contact via issues)"
)

#: TCP 连接超时（秒）。
CONNECT_TIMEOUT_SECONDS = 10.0

#: 单次读取超时（秒）。
READ_TIMEOUT_SECONDS = 30.0

#: 整轮管线的 HTTP 请求总上限（含失败请求；超限即 BudgetExceeded）。
MAX_REQUESTS = 280

#: 写死 ISO-8859-1：MTGTop8 响应头即 charset=ISO-8859-1，且页面按该编码输出。
HTTP_ENCODING = "iso-8859-1"

# ---------------------------------------------------------------------------
# 每个赛制的抓取配额
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class FormatSpec:
    """一个冻结赛制键对应的抓取/输出规则。"""

    key: str
    site_code: Optional[str]
    kind: str  # "constructed" | "brawl" | "placeholder"
    max_events: int
    decks_per_event: int
    quality: str  # "direct" | "proxy" | "none"
    #: 主赛制样本不足时按顺序尝试的补充站内格式（当前仅 pioneer 补 Explorer）。
    supplemental_codes: Tuple[str, ...] = ()

    @property
    def attribution(self) -> str:
        if self.site_code:
            return f"{BASE_URL}/format?f={self.site_code}"
        return BASE_URL


FORMATS: Tuple[FormatSpec, ...] = (
    FormatSpec(
        key="standard",
        site_code="ST",
        kind="constructed",
        max_events=8,
        decks_per_event=8,
        quality="direct",
    ),
    FormatSpec(
        key="pioneer",
        site_code="PI",
        kind="constructed",
        max_events=8,
        decks_per_event=8,
        quality="direct",
        # MTGTop8 的 Explorer（EXP）是 Pioneer 在 MTGO/Arena 的前身格式；
        # 仅当 Pioneer 样本不足 8 份时按预算剩余补充，作为"合并 Explorer"的兜底。
        supplemental_codes=("EXP",),
    ),
    FormatSpec(
        key="historic",
        site_code="HI",
        kind="constructed",
        max_events=8,
        decks_per_event=8,
        quality="direct",
    ),
    FormatSpec(
        key="historic_brawl",
        site_code="EDH",
        kind="brawl",
        max_events=6,
        decks_per_event=8,
        # MTGTop8 的 EDH = Duel Commander，不是 Arena Brawl；只能作为 Brawl 的 proxy。
        quality="proxy",
    ),
    FormatSpec(
        key="timeless",
        site_code=None,
        kind="placeholder",
        max_events=0,
        decks_per_event=0,
        quality="none",
    ),
)

FORMAT_BY_KEY: Dict[str, FormatSpec] = {spec.key: spec for spec in FORMATS}

# ---------------------------------------------------------------------------
# 聚合与清洗门槛
# ---------------------------------------------------------------------------

#: 单赛制有效牌表下限；不足则保留上期快照（早期首次运行无旧数据 -> 整体失败）。
MIN_DECKS_PER_FORMAT = 8

#: 构筑原型至少命中这么多个有效牌表才独立入榜。
MIN_ARCHETYPE_DECKS = 2

#: signatureCards 只取主牌命中率最高的前 N 张。
SIGNATURE_CARD_LIMIT = 8

#: 牌表"有效"的最低门槛：主牌区去重行数与总张数。
MIN_VALID_MAINBOARD_LINES = 8
MIN_VALID_MAINBOARD_CARDS = 20

#: 浮点输出精度（固定小数位，保证 JSON 字节稳定）。
META_SHARE_DECIMALS = 4
INCLUSION_RATE_DECIMALS = 4
AVG_COPIES_DECIMALS = 2

# ---------------------------------------------------------------------------
# 便捷函数
# ---------------------------------------------------------------------------


def format_url(site_code: str) -> str:
    """赛制聚合页（含最近赛事列表）。"""
    return f"{BASE_URL}/format?f={site_code}"


def event_url(event_id: str, site_code: str) -> str:
    """赛事页（含该赛事已公开牌表的侧栏列表）。"""
    return f"{BASE_URL}/event?e={event_id}&f={site_code}"


def deck_url(event_id: str, deck_id: str, site_code: str) -> str:
    """单份牌表页（主牌/SIDEBOARD 文本区）。"""
    return f"{BASE_URL}/event?e={event_id}&d={deck_id}&f={site_code}"


def single_format_network_requests(spec: FormatSpec) -> int:
    """一个站内格式在配额内最坏情况的请求数：1 个列表页 + 每场(赛事页 + 8 牌表页)。"""
    if not spec.site_code:
        return 0
    return 1 + spec.max_events * (1 + spec.decks_per_event)


def worst_case_network_requests() -> int:
    """静态最坏请求数（不含按剩余预算才启用的补充赛事抓取）。

    期望值 = ST/PI/HI 各 73 + EDH 55 + 补充列表页 1 = 275 <= MAX_REQUESTS(280)。
    """
    total = sum(single_format_network_requests(spec) for spec in FORMATS)
    supplemental_listings = sum(len(spec.supplemental_codes) for spec in FORMATS)
    return total + supplemental_listings
