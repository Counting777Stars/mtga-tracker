"""HTTP 抓取层：礼貌延迟、总请求预算、固定 UA、连接/读取分离超时、ISO-8859-1 解码。

设计要点：

- ``Transport`` 只负责"把 URL 变成 HTML 文本"，真实实现是 :class:`NetworkTransport`，
  离线 fixture 用 :class:`FixtureTransport`（零网络）；
- :class:`Fetcher` 在其上强制 Crawl-delay 与总请求上限（失败请求也计数）；
- 超时拆成连接 10s / 读取 30s：自建 ``HTTP(S)Connection`` 子类，在 ``connect()``
  期间临时使用连接超时，连上后恢复为读取超时；
- 响应一律按 ISO-8859-1 解码（MTGTop8 响应头即该编码）。
"""

from __future__ import annotations

import http.client
import time
import urllib.error
import urllib.request
from typing import Dict, Optional, Protocol

from meta_pipeline import config


class FetchError(RuntimeError):
    """单次抓取失败（网络/HTTP 状态/超时）。"""

    def __init__(self, message: str, url: str = "", status: Optional[int] = None):
        super().__init__(f"{message} [{url or '?'}]")
        self.url = url
        self.status = status


class BudgetExceeded(FetchError):
    """达到整轮管线的请求总上限。"""


class Transport(Protocol):
    """URL -> 页面文本。失败抛 :class:`FetchError`。"""

    def fetch(self, url: str) -> str:  # pragma: no cover - 协议定义
        ...


def decode_iso8859_1(raw: bytes) -> str:
    """按源站声明解码；ISO-8859-1 永不抛错。"""
    return raw.decode(config.HTTP_ENCODING, "replace")


class _ConnectTimeoutMixin:
    """让 ``http.client`` 连接阶段的超时与后续读取超时分离。"""

    connect_timeout: float

    def connect(self) -> None:  # type: ignore[override]
        original = self.timeout
        try:
            self.timeout = self.connect_timeout
            super().connect()  # type: ignore[misc]
        finally:
            self.timeout = original
            if self.sock is not None:
                self.sock.settimeout(original)


class _ConnectTimeoutHTTPConnection(_ConnectTimeoutMixin, http.client.HTTPConnection):
    def __init__(self, *args, connect_timeout: float = config.CONNECT_TIMEOUT_SECONDS, **kwargs):
        super().__init__(*args, **kwargs)
        self.connect_timeout = connect_timeout


class _ConnectTimeoutHTTPSConnection(_ConnectTimeoutMixin, http.client.HTTPSConnection):
    def __init__(self, *args, connect_timeout: float = config.CONNECT_TIMEOUT_SECONDS, **kwargs):
        super().__init__(*args, **kwargs)
        self.connect_timeout = connect_timeout


class _HTTPHandler(urllib.request.HTTPHandler):
    def __init__(self, connect_timeout: float, read_timeout: float):
        super().__init__()
        self._connect_timeout = connect_timeout
        self._read_timeout = read_timeout

    def http_open(self, req):  # noqa: ANN001 - urllib 协议
        return self.do_open(self._connection, req)

    def _connection(self, host, timeout=None, **kwargs):  # noqa: ANN001
        return _ConnectTimeoutHTTPConnection(
            host,
            timeout=timeout or self._read_timeout,
            connect_timeout=self._connect_timeout,
            **kwargs,
        )


class _HTTPSHandler(urllib.request.HTTPSHandler):
    def __init__(self, connect_timeout: float, read_timeout: float):
        super().__init__()
        self._connect_timeout = connect_timeout
        self._read_timeout = read_timeout

    def https_open(self, req):  # noqa: ANN001 - urllib 协议
        # Python 3.12 的 HTTPSHandler 只暴露 self._context（check_hostname 已烘进 context）。
        return self.do_open(
            self._connection,
            req,
            context=self._context,
        )

    def _connection(self, host, timeout=None, **kwargs):  # noqa: ANN001
        return _ConnectTimeoutHTTPSConnection(
            host,
            timeout=timeout or self._read_timeout,
            connect_timeout=self._connect_timeout,
            **kwargs,
        )


class NetworkTransport:
    """真实网络传输。

    ``ProxyHandler`` 默认读取 ``HTTP(S)_PROXY`` 环境变量（本地调试时设置代理即可）。
    """

    def __init__(
        self,
        user_agent: str = config.USER_AGENT,
        connect_timeout: float = config.CONNECT_TIMEOUT_SECONDS,
        read_timeout: float = config.READ_TIMEOUT_SECONDS,
    ):
        self._user_agent = user_agent
        self._read_timeout = read_timeout
        self._opener = urllib.request.build_opener(
            urllib.request.ProxyHandler(),
            _HTTPHandler(connect_timeout, read_timeout),
            _HTTPSHandler(connect_timeout, read_timeout),
        )

    def fetch(self, url: str) -> str:
        request = urllib.request.Request(
            url,
            headers={
                "User-Agent": self._user_agent,
                "Accept": "text/html,application/xhtml+xml",
                "Accept-Language": "en",
            },
        )
        try:
            with self._opener.open(request, timeout=self._read_timeout) as response:
                status = getattr(response, "status", None) or 200
                if status != 200:
                    raise FetchError(f"HTTP {status}", url=url, status=status)
                raw = response.read()
        except FetchError:
            raise
        except urllib.error.HTTPError as exc:
            raise FetchError(f"HTTP {exc.code}", url=url, status=exc.code) from exc
        except (urllib.error.URLError, http.client.HTTPException, TimeoutError, OSError) as exc:
            raise FetchError(f"{type(exc).__name__}: {exc}", url=url) from exc
        return decode_iso8859_1(raw)


class FixtureTransport:
    """离线 fixture：URL -> 预渲染 HTML。任何未知 URL 视为 404。"""

    def __init__(self, routes: Dict[str, str]):
        self.routes = dict(routes)
        self.calls: list[str] = []

    def fetch(self, url: str) -> str:
        self.calls.append(url)
        try:
            return self.routes[url]
        except KeyError as exc:
            raise FetchError("fixture missing", url=url, status=404) from exc


def build_network_transport() -> NetworkTransport:
    """工厂函数：self-test 会 monkeypatch 本函数来证明离线路径不触网。"""
    return NetworkTransport()


class Fetcher:
    """在 Transport 之上强制 Crawl-delay 与总请求预算。"""

    def __init__(
        self,
        transport: Transport,
        max_requests: int = config.MAX_REQUESTS,
        delay: float = config.CRAWL_DELAY_SECONDS,
        sleep=time.sleep,
        clock=time.monotonic,
    ):
        self.transport = transport
        self.max_requests = max_requests
        self.delay = delay
        self._sleep = sleep
        self._clock = clock
        self.requests_made = 0
        self.budget_exhausted = False
        self.urls: list[str] = []
        self._last_request_at: Optional[float] = None

    @property
    def remaining(self) -> int:
        return max(0, self.max_requests - self.requests_made)

    def get(self, url: str) -> str:
        if self.requests_made >= self.max_requests:
            self.budget_exhausted = True
            raise BudgetExceeded(
                f"request budget exhausted ({self.max_requests})", url=url
            )
        if self.delay > 0 and self._last_request_at is not None:
            wait = self.delay - (self._clock() - self._last_request_at)
            if wait > 0:
                self._sleep(wait)
        self.requests_made += 1
        self.urls.append(url)
        self._last_request_at = self._clock()
        return self.transport.fetch(url)
