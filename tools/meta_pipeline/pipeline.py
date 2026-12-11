"""Phase 4B-1 离线 Meta 快照管线（MTGTop8 -> 冻结 schemaVersion=1 JSON）。

流程：
1. 依次抓取 ST / PI / HI / EDH 的"最近赛事"聚合页，每场取前 8 份牌表；
   pioneer 在样本不足 8 份时按剩余预算用 Explorer（EXP）兜底（"合并 Explorer"）；
2. 解析每份牌表 -> 聚合原型/卡牌统计（不保留原始牌表、牌手名）；
3. 单赛制有效牌表 < 8 -> 保留 ``--existing`` 里的上期快照（不生成新数据）；
4. 全部就绪后**一次性**写出 ``<out>/meta/{5 个赛制}.json + manifest.json``；
   任何一个必需赛制既无新样本也无旧快照 -> 抛 :class:`PipelineFailure`，一个文件都不写；
5. 写盘前用 :mod:`meta_pipeline.schema` 做严格 schema/quality/sizeBytes 校验。

CLI::

    python tools/meta_pipeline/pipeline.py --out <dir> --existing <dir>
    python tools/meta_pipeline/pipeline.py --out <dir> --offline-fixtures <dir>
    python tools/meta_pipeline/pipeline.py --self-test
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Dict, List, Optional, Tuple

if __package__ in (None, ""):  # 允许 python tools/meta_pipeline/pipeline.py 直接运行
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from meta_pipeline import aggregate, config as config_mod, schema  # noqa: E402
from meta_pipeline import fetcher as fetcher_mod  # noqa: E402
from meta_pipeline import fixture_site, mtg_parse  # noqa: E402


class PipelineFailure(RuntimeError):
    """整轮失败：不写任何输出。"""

    def __init__(self, message: str, details: Optional[List[str]] = None):
        super().__init__(message)
        self.details = list(details or [])


# ---------------------------------------------------------------------------
# 抓取统计
# ---------------------------------------------------------------------------


@dataclass
class CrawlStats:
    format_key: str
    samples: List[aggregate.DeckSample] = field(default_factory=list)
    events_listed: int = 0
    events_fetched: int = 0
    event_fetch_failures: int = 0
    event_parse_failures: int = 0
    deck_refs: int = 0
    deck_fetch_failures: int = 0
    deck_parse_failures: int = 0
    duplicate_decks: int = 0
    supplemental_events: int = 0
    notes: List[str] = field(default_factory=list)

    @property
    def valid_decks(self) -> int:
        return len(self.samples)

    def summary(self) -> str:
        return (
            f"{self.format_key}: valid={self.valid_decks} listed_events={self.events_listed} "
            f"events_ok={self.events_fetched} deck_refs={self.deck_refs} "
            f"deck_fail(fetch={self.deck_fetch_failures},parse={self.deck_parse_failures}) "
            f"event_fail(fetch={self.event_fetch_failures},parse={self.event_parse_failures})"
        )


class Crawler:
    """按格式配额抓取并解析，遵守 Fetcher 的延迟/预算。"""

    def __init__(self, fetcher: fetcher_mod.Fetcher):
        self.fetcher = fetcher
        self._seen_deck_ids: set[str] = set()
        self._reserve_provider: Callable[[], int] = lambda: 0

    def set_reserve_provider(self, provider: Callable[[], int]) -> None:
        self._reserve_provider = provider

    def _extra_allowed(self) -> int:
        """给"补充格式"可用的请求数：剩余预算减去后续赛制的最坏预留。"""
        return max(0, self.fetcher.remaining - self._reserve_provider())

    # -- 列表页 ---------------------------------------------------------

    def _list_events(
        self, site_code: str, limit: int, stats: CrawlStats
    ) -> List[str]:
        try:
            html = self.fetcher.get(config_mod.format_url(site_code))
        except fetcher_mod.BudgetExceeded:
            raise
        except fetcher_mod.FetchError as exc:
            stats.notes.append(f"{site_code} 列表页抓取失败: {exc}")
            return []
        events = mtg_parse.parse_format_events(html, site_code, max_events=limit)
        if not events:
            stats.notes.append(f"{site_code} 列表页未解析到最近赛事（页面结构可能已变）")
        return events

    # -- 赛事页/牌表页 ---------------------------------------------------

    def _crawl_event(
        self,
        spec: config_mod.FormatSpec,
        event_id: str,
        stats: CrawlStats,
        site_code: Optional[str] = None,
        extra_limited: bool = False,
    ) -> None:
        code = site_code or spec.site_code or ""
        if extra_limited and self._extra_allowed() < 1:
            return
        try:
            html = self.fetcher.get(config_mod.event_url(event_id, code))
        except fetcher_mod.BudgetExceeded:
            raise
        except fetcher_mod.FetchError as exc:
            stats.event_fetch_failures += 1
            stats.notes.append(f"赛事页 {code}/{event_id} 抓取失败: {exc}")
            return

        refs = mtg_parse.parse_event_deck_refs(
            html, event_id, code, max_decks=spec.decks_per_event
        )
        if not refs:
            stats.event_parse_failures += 1
            stats.notes.append(f"赛事页 {code}/{event_id} 未解析到牌表行")
            return
        stats.events_fetched += 1
        for ref in refs:
            stats.deck_refs += 1
            if ref.deck_id in self._seen_deck_ids:
                stats.duplicate_decks += 1
                continue
            if extra_limited and self._extra_allowed() < 1:
                return
            try:
                deck_html = self.fetcher.get(
                    config_mod.deck_url(ref.event_id, ref.deck_id, ref.site_code)
                )
            except fetcher_mod.BudgetExceeded:
                raise
            except fetcher_mod.FetchError as exc:
                stats.deck_fetch_failures += 1
                stats.notes.append(
                    f"牌表页 {ref.site_code}/{ref.event_id}/{ref.deck_id} 抓取失败: {exc}"
                )
                continue
            self._seen_deck_ids.add(ref.deck_id)
            parsed = mtg_parse.parse_decklist(deck_html)
            if not mtg_parse.is_valid_deck(parsed):
                stats.deck_parse_failures += 1
                stats.notes.append(
                    f"牌表页 {ref.site_code}/{ref.event_id}/{ref.deck_id} 解析结果无效"
                    f"（主牌 {parsed.mainboard_lines} 行 / {parsed.mainboard_cards} 张）"
                )
                continue
            stats.samples.append(
                aggregate.DeckSample(
                    archetype=ref.archetype,
                    mainboard=_sum_cards(parsed.mainboard),
                    sideboard=_sum_cards(parsed.sideboard),
                )
            )

    # -- 单赛制 ---------------------------------------------------------

    def crawl_format(self, spec: config_mod.FormatSpec) -> CrawlStats:
        stats = CrawlStats(format_key=spec.key)
        if not spec.site_code:
            return stats
        events = self._list_events(spec.site_code, spec.max_events, stats)
        stats.events_listed = len(events)
        for event_id in events:
            self._crawl_event(spec, event_id, stats)
        if (
            spec.supplemental_codes
            and stats.valid_decks < config_mod.MIN_DECKS_PER_FORMAT
        ):
            self._supplement(spec, stats)
        return stats

    def _supplement(self, spec: config_mod.FormatSpec, stats: CrawlStats) -> None:
        """样本不足时按剩余预算补充站内旧格式（当前只有 pioneer 补 Explorer）。"""
        for code in spec.supplemental_codes:
            if stats.valid_decks >= config_mod.MIN_DECKS_PER_FORMAT:
                break
            # 最省的一次补充也要 1 列表页 + 1 赛事页 + 至少 1 牌表页。
            if self._extra_allowed() < 10:
                stats.notes.append(
                    f"补充格式 {code} 跳过：剩余可支配请求 {self._extra_allowed()} < 10"
                )
                continue
            try:
                listing = self.fetcher.get(config_mod.format_url(code))
            except fetcher_mod.BudgetExceeded:
                raise
            except fetcher_mod.FetchError as exc:
                stats.notes.append(f"补充格式 {code} 列表页抓取失败: {exc}")
                continue
            events = mtg_parse.parse_format_events(
                listing, code, max_events=spec.max_events
            )
            stats.notes.append(f"补充格式 {code}: 候选赛事 {len(events)} 场")
            for event_id in events:
                if stats.valid_decks >= config_mod.MIN_DECKS_PER_FORMAT:
                    break
                if self._extra_allowed() < 2:
                    break
                before = len(stats.samples)
                self._crawl_event(
                    spec,
                    event_id,
                    stats,
                    site_code=code,
                    extra_limited=True,
                )
                if len(stats.samples) > before:
                    stats.supplemental_events += 1


def _sum_cards(cards: List[Tuple[str, int]]) -> Dict[str, int]:
    merged: Dict[str, int] = {}
    for name, copies in cards:
        merged[name] = merged.get(name, 0) + copies
    return merged


# ---------------------------------------------------------------------------
# 上期快照（保留策略）
# ---------------------------------------------------------------------------


@dataclass
class ExistingSnapshots:
    meta_root: Optional[Path] = None
    manifest: Optional[dict] = None
    files: Dict[str, bytes] = field(default_factory=dict)
    snapshots: Dict[str, dict] = field(default_factory=dict)
    warnings: List[str] = field(default_factory=list)

    def has(self, key: str) -> bool:
        return key in self.files and key in self.snapshots


def resolve_existing_meta_root(existing_dir: Path) -> Path:
    """兼容两种传参：meta-data 仓库根（含 meta/）或 meta/ 目录本身。"""
    nested = existing_dir / "meta"
    if nested.is_dir() or (nested / "manifest.json").is_file():
        return nested
    return existing_dir


def load_existing(existing_dir: Optional[str]) -> ExistingSnapshots:
    result = ExistingSnapshots()
    if not existing_dir:
        return result
    root_path = Path(existing_dir)
    if not root_path.is_dir():
        result.warnings.append(f"--existing 目录不存在，按无上期快照处理: {root_path}")
        return result
    result.meta_root = resolve_existing_meta_root(root_path)
    manifest_path = result.meta_root / "manifest.json"
    if manifest_path.is_file():
        try:
            loaded = json.loads(manifest_path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                result.manifest = loaded
            else:
                result.warnings.append("旧 manifest 顶层不是对象（忽略）")
        except (json.JSONDecodeError, OSError, UnicodeDecodeError) as exc:
            result.warnings.append(f"旧 manifest 解析失败（忽略）: {exc}")
    old_formats: Dict[str, dict] = {}
    if isinstance(result.manifest, dict) and isinstance(
        result.manifest.get("formats"), dict
    ):
        old_formats = result.manifest["formats"]
    for spec in config_mod.FORMATS:
        if spec.kind == "placeholder":
            continue  # timeless 每轮重新生成占位，不需要旧数据
        path = result.meta_root / f"{spec.key}.json"
        if not path.is_file():
            continue
        try:
            raw = path.read_bytes()
            snapshot = json.loads(raw.decode("utf-8"))
        except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
            result.warnings.append(f"旧快照 {path.name} 读取/解析失败（忽略）: {exc}")
            continue
        errors = schema.validate_snapshot(
            snapshot,
            expected_format=spec.key,
            expected_quality=spec.quality,
            min_sample_size=config_mod.MIN_DECKS_PER_FORMAT,
        )
        if errors:
            result.warnings.append(
                f"旧快照 {path.name} schema 校验失败（忽略）: {errors[0]}"
            )
            continue
        old_entry = old_formats.get(spec.key)
        if result.manifest is not None:
            if not isinstance(old_entry, dict):
                result.warnings.append(f"旧 manifest 缺少 {spec.key} 项（以快照文件为准）")
            elif (
                old_entry.get("generatedAt") != snapshot.get("generatedAt")
                or old_entry.get("sizeBytes") != len(raw)
                or old_entry.get("quality") != snapshot.get("quality")
                or old_entry.get("sampleSize") != snapshot.get("sampleSize")
            ):
                result.warnings.append(
                    f"旧 manifest.{spec.key} 与旧快照不一致（以快照文件为准）"
                )
        result.files[spec.key] = raw
        result.snapshots[spec.key] = snapshot
    return result


# ---------------------------------------------------------------------------
# 结果解析 / 写盘
# ---------------------------------------------------------------------------


@dataclass
class FormatResolution:
    key: str
    status: str  # "new" | "retained" | "placeholder"
    snapshot: dict
    data: bytes
    generated_at: int
    quality: str
    sample_size: int
    note: str = ""

    @property
    def size_bytes(self) -> int:
        return len(self.data)


@dataclass
class RunResult:
    generated_at: int
    formats: Dict[str, FormatResolution]
    manifest: dict
    manifest_bytes: bytes
    requests_made: int
    crawl_stats: Dict[str, CrawlStats]
    warnings: List[str]
    out_meta_dir: Optional[Path] = None


def resolve_outputs(
    crawl_stats: Dict[str, CrawlStats],
    existing: ExistingSnapshots,
    generated_at: int,
) -> Tuple[Dict[str, FormatResolution], List[str]]:
    resolutions: Dict[str, FormatResolution] = {}
    missing: List[str] = []
    for spec in config_mod.FORMATS:
        if spec.kind == "placeholder":
            snapshot = schema.build_snapshot(
                spec, generated_at, 0, archetypes=[]
            )
            resolutions[spec.key] = FormatResolution(
                key=spec.key,
                status="placeholder",
                snapshot=snapshot,
                data=schema.render_json_bytes(snapshot),
                generated_at=generated_at,
                quality=snapshot["quality"],
                sample_size=0,
                note="占位：不抓取、无数据",
            )
            continue

        stats = crawl_stats.get(spec.key) or CrawlStats(format_key=spec.key)
        if stats.valid_decks >= config_mod.MIN_DECKS_PER_FORMAT:
            if spec.kind == "brawl":
                sample_size, staples = aggregate.aggregate_brawl(stats.samples)
                snapshot = schema.build_snapshot(
                    spec, generated_at, sample_size, staples=staples
                )
            else:
                sample_size, archetypes = aggregate.aggregate_constructed(stats.samples)
                snapshot = schema.build_snapshot(
                    spec, generated_at, sample_size, archetypes=archetypes
                )
            resolutions[spec.key] = FormatResolution(
                key=spec.key,
                status="new",
                snapshot=snapshot,
                data=schema.render_json_bytes(snapshot),
                generated_at=generated_at,
                quality=snapshot["quality"],
                sample_size=sample_size,
            )
            continue

        if existing.has(spec.key):
            old = existing.snapshots[spec.key]
            resolutions[spec.key] = FormatResolution(
                key=spec.key,
                status="retained",
                snapshot=old,
                data=existing.files[spec.key],
                generated_at=int(old["generatedAt"]),
                quality=str(old["quality"]),
                sample_size=int(old["sampleSize"]),
                note=(
                    f"新样本仅 {stats.valid_decks} 份（< {config_mod.MIN_DECKS_PER_FORMAT}），"
                    f"保留上期快照"
                ),
            )
            continue

        missing.append(f"{spec.key}(valid={stats.valid_decks})")
    return resolutions, missing


def _atomic_write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temp_path = tempfile.mkstemp(prefix=f".{path.name}.", dir=str(path.parent))
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
        os.replace(temp_path, path)
    finally:
        if os.path.exists(temp_path):
            os.unlink(temp_path)


def write_output(
    out_dir, files: Dict[str, bytes], manifest: dict, manifest_bytes: bytes
) -> Path:
    meta_dir = Path(out_dir) / "meta"
    meta_dir.mkdir(parents=True, exist_ok=True)
    for key in config_mod.FROZEN_FORMAT_KEYS:
        _atomic_write(meta_dir / f"{key}.json", files[key])
    # manifest 最后写：保证它指向的文件都已落盘。
    _atomic_write(meta_dir / "manifest.json", manifest_bytes)
    return meta_dir


# ---------------------------------------------------------------------------
# 主流程
# ---------------------------------------------------------------------------


@dataclass
class RunConfig:
    out_dir: Optional[str] = None
    existing_dir: Optional[str] = None
    offline_fixtures: Optional[str] = None
    now: Optional[int] = None
    max_requests: int = config_mod.MAX_REQUESTS
    log: Callable[[str], None] = print


def _default_log(message: str) -> None:
    print(message, flush=True)


def run_pipeline(run: RunConfig) -> RunResult:
    """抓取 + 聚合 + 校验 + 写出。失败抛 :class:`PipelineFailure`（不写任何文件）。"""
    log = run.log or _default_log
    generated_at = int(run.now if run.now is not None else time.time())
    if generated_at <= 0:
        raise PipelineFailure(f"--now 必须是正整数，实际 {generated_at}")

    if run.offline_fixtures is not None:
        try:
            routes = fixture_site.load_and_render(run.offline_fixtures)
        except fixture_site.FixtureModelError as exc:
            raise PipelineFailure(f"offline fixtures 加载失败: {exc}") from exc
        transport = fetcher_mod.FixtureTransport(routes)
        crawl_delay = 0.0
        log(
            f"[meta-pipeline] mode=offline-fixtures dir={run.offline_fixtures} "
            f"routes={len(routes)} (crawl delay disabled: 无网络请求)"
        )
    else:
        transport = fetcher_mod.build_network_transport()
        crawl_delay = config_mod.CRAWL_DELAY_SECONDS
        log(
            f"[meta-pipeline] mode=live source={config_mod.SOURCE} "
            f"delay={crawl_delay}s budget={run.max_requests}"
        )

    fetcher = fetcher_mod.Fetcher(
        transport,
        max_requests=run.max_requests,
        delay=crawl_delay,
        sleep=time.sleep if run.offline_fixtures is None else (lambda _seconds: None),
    )
    existing = load_existing(run.existing_dir)
    for warning in existing.warnings:
        log(f"[meta-pipeline] WARN {warning}")

    crawler = Crawler(fetcher)
    crawl_stats: Dict[str, CrawlStats] = {}
    specs_with_code = [spec for spec in config_mod.FORMATS if spec.site_code]
    try:
        for index, spec in enumerate(specs_with_code):
            later_specs = specs_with_code[index + 1 :]
            reserve = sum(
                config_mod.single_format_network_requests(later) for later in later_specs
            )
            crawler.set_reserve_provider(lambda value=reserve: value)
            crawl_stats[spec.key] = crawler.crawl_format(spec)
            log(f"[meta-pipeline] {crawl_stats[spec.key].summary()}")
    except fetcher_mod.BudgetExceeded as exc:
        raise PipelineFailure(
            "请求预算超限（MAX_REQUESTS），按原子性要求不写任何输出",
            details=[str(exc)],
        ) from exc

    resolutions, missing = resolve_outputs(crawl_stats, existing, generated_at)
    if missing:
        raise PipelineFailure(
            "以下赛制既无新样本也无上期快照，按原子性要求不写任何输出",
            details=missing,
        )

    files = {
        key: resolutions[key].data for key in config_mod.FROZEN_FORMAT_KEYS
    }
    manifest_entries = {
        key: {
            "generatedAt": resolutions[key].generated_at,
            "sizeBytes": resolutions[key].size_bytes,
            "schemaVersion": config_mod.SCHEMA_VERSION,
            "quality": resolutions[key].quality,
            "sampleSize": resolutions[key].sample_size,
        }
        for key in config_mod.FROZEN_FORMAT_KEYS
    }
    manifest = schema.build_manifest(generated_at, manifest_entries)
    errors = schema.validate_output_set(files, manifest)
    if errors:
        raise PipelineFailure("输出 JSON 自检失败，不写任何输出", details=errors)

    manifest_bytes = schema.render_json_bytes(manifest)
    out_meta_dir: Optional[Path] = None
    if run.out_dir is not None:
        out_meta_dir = write_output(run.out_dir, files, manifest, manifest_bytes)

    result = RunResult(
        generated_at=generated_at,
        formats=resolutions,
        manifest=manifest,
        manifest_bytes=manifest_bytes,
        requests_made=fetcher.requests_made,
        crawl_stats=crawl_stats,
        warnings=list(existing.warnings),
        out_meta_dir=out_meta_dir,
    )
    for spec in config_mod.FORMATS:
        resolution = resolutions[spec.key]
        message = (
            f"[meta-pipeline] {spec.key}: {resolution.status} "
            f"sampleSize={resolution.sample_size} quality={resolution.quality} "
            f"sizeBytes={resolution.size_bytes}"
        )
        if resolution.note:
            message += f" ({resolution.note})"
        log(message)
    log(
        f"[meta-pipeline] requests={fetcher.requests_made}/{run.max_requests} "
        f"budget_exhausted={fetcher.budget_exhausted}"
    )
    if out_meta_dir is not None:
        log(f"[meta-pipeline] wrote {len(files) + 1} files -> {out_meta_dir}")
    else:
        log("[meta-pipeline] out_dir=None: 只做校验/演练，不写盘")
    return result


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="meta_pipeline",
        description=(
            "Phase 4B-1 Meta 快照管线：从 MTGTop8 离线聚合构筑/争锋 Meta 统计，"
            "产出冻结 schemaVersion=1 的静态 JSON（只含聚合统计）。"
        ),
    )
    parser.add_argument(
        "--out",
        metavar="DIR",
        help="输出根目录；实际写入 <DIR>/meta/{5 个赛制}.json + manifest.json",
    )
    parser.add_argument(
        "--existing",
        metavar="DIR",
        help=(
            "上期快照位置：meta-data 仓库根（含 meta/）或 meta/ 目录本身；"
            "单赛制有效牌表 <8 时保留其旧快照"
        ),
    )
    parser.add_argument(
        "--offline-fixtures",
        nargs="?",
        const=str(fixture_site.DEFAULT_FIXTURES_DIR),
        metavar="DIR",
        help=(
            "完全离线模式：用合成 fixture 站点替代真实网络"
            f"（省略 DIR 时用内置 {fixture_site.DEFAULT_FIXTURES_DIR}）"
        ),
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="运行完全离线的自测（零网络）后退出",
    )
    parser.add_argument(
        "--now",
        type=int,
        metavar="UNIX_SECONDS",
        help="覆盖 generatedAt（仅测试/复现用，默认系统时间）",
    )
    return parser


def main(argv: Optional[List[str]] = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)
    if args.self_test:
        from meta_pipeline.test_self import main as self_test_main

        return self_test_main([])
    if not args.out:
        parser.error("--out 是必填参数（除非使用 --self-test）")
    run = RunConfig(
        out_dir=args.out,
        existing_dir=args.existing,
        offline_fixtures=args.offline_fixtures,
        now=args.now,
    )
    try:
        run_pipeline(run)
    except PipelineFailure as exc:
        print(f"[meta-pipeline] FAIL {exc}", file=sys.stderr, flush=True)
        for detail in exc.details:
            print(f"[meta-pipeline]   - {detail}", file=sys.stderr, flush=True)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
