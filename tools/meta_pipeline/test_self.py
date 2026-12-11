"""Phase 4B-1 Meta 快照管线自测：100% 离线、零网络。

运行方式（任选其一）::

    python tools/meta_pipeline/test_self.py
    python tools/meta_pipeline/pipeline.py --self-test

覆盖：
- 解析：最近赛事区域/干扰项、赛事侧栏（名次/去重/上限）、主牌-SIDEBOARD 分区、
  COMMANDER 归属、HTML 实体、ISO-8859-1 解码、坏页面不抛异常；
- 聚合：原型门槛（>=2 份）、metaShare、inclusionRate、avgCopies、signature 上限、
  id 稳定性/去重、Brawl staples；
- 预算：Crawl-delay 生效、总请求上限、pioneer 补 Explorer 的预算守卫；
- 保留策略：单赛制 <8 份保留旧快照、全程失败/任一缺失 -> 不写任何输出；
- 输出：timeless 占位、manifest sizeBytes、严格 schema、确定性字节与 sha256。
- 全程只用合成 fixture（``fixtures/site_model.json``），不读取任何真实抓取内容。
"""

from __future__ import annotations

import copy
import json
import os
import socket
import sys
import tempfile
import unittest
import urllib.request
from pathlib import Path
from unittest import mock

if __package__ in (None, ""):  # 允许 python tools/meta_pipeline/test_self.py 直接运行
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from meta_pipeline import aggregate, config, fetcher, fixture_site, mtg_parse, pipeline, schema  # noqa: E402

_HERE = Path(__file__).resolve().parent
_FIXTURES = _HERE / "fixtures"


def _load_base_model() -> dict:
    return fixture_site.load_site_model(_FIXTURES)


def _noop(_message: str) -> None:
    return None


def _model_with(base: dict, **changes: dict) -> dict:
    """深拷贝模型并覆盖某些站内格式的字段。"""
    model = copy.deepcopy(base)
    for format_code, overrides in changes.items():
        model["formats"][format_code].update(overrides)
    return model


def _write_fixtures(root: Path, model: dict, name: str = "fixtures") -> str:
    directory = root / name
    directory.mkdir(parents=True, exist_ok=True)
    (directory / fixture_site.MODEL_FILENAME).write_text(
        json.dumps(model, ensure_ascii=False), encoding="utf-8"
    )
    return str(directory)


def _read_meta(meta_dir: Path) -> dict:
    return {
        key: (meta_dir / f"{key}.json").read_bytes()
        for key in config.FROZEN_FORMAT_KEYS
    }


class _FakeClock:
    def __init__(self) -> None:
        self.now = 1000.0
        self.sleeps = []

    def monotonic(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.sleeps.append(round(seconds, 3))
        self.now += seconds


class _CountingTransport:
    def __init__(self) -> None:
        self.calls = []

    def fetch(self, url: str) -> str:
        self.calls.append(url)
        return "<html>fixture</html>"


# ---------------------------------------------------------------------------
# 配置契约
# ---------------------------------------------------------------------------


class ConfigTests(unittest.TestCase):
    def test_frozen_format_keys_and_qualities(self) -> None:
        self.assertEqual(
            config.FROZEN_FORMAT_KEYS,
            ("standard", "pioneer", "historic", "historic_brawl", "timeless"),
        )
        expected = {
            "standard": ("ST", "direct", "constructed"),
            "pioneer": ("PI", "direct", "constructed"),
            "historic": ("HI", "direct", "constructed"),
            "historic_brawl": ("EDH", "proxy", "brawl"),
            "timeless": (None, "none", "placeholder"),
        }
        for key, (site_code, quality, kind) in expected.items():
            spec = config.FORMAT_BY_KEY[key]
            self.assertEqual(spec.site_code, site_code, key)
            self.assertEqual(spec.quality, quality, key)
            self.assertEqual(spec.kind, kind, key)
        self.assertEqual(config.SCHEMA_VERSION, 1)
        self.assertEqual(config.MIN_DECKS_PER_FORMAT, 8)
        self.assertEqual(config.MIN_ARCHETYPE_DECKS, 2)

    def test_request_budget_constants(self) -> None:
        self.assertEqual(config.CRAWL_DELAY_SECONDS, 5.0)
        self.assertEqual(config.CONNECT_TIMEOUT_SECONDS, 10.0)
        self.assertEqual(config.READ_TIMEOUT_SECONDS, 30.0)
        self.assertEqual(config.MAX_REQUESTS, 280)
        # ST/PI/HI 8 场、EDH 6 场、每场 1 赛事页 + 8 牌表页；再加补充列表页。
        self.assertEqual(config.single_format_network_requests(config.FORMAT_BY_KEY["standard"]), 73)
        self.assertEqual(config.single_format_network_requests(config.FORMAT_BY_KEY["historic_brawl"]), 55)
        self.assertEqual(config.worst_case_network_requests(), 275)
        self.assertLessEqual(config.worst_case_network_requests(), config.MAX_REQUESTS)

    def test_urls(self) -> None:
        self.assertEqual(config.format_url("ST"), "https://mtgtop8.com/format?f=ST")
        self.assertEqual(
            config.event_url("1", "ST"), "https://mtgtop8.com/event?e=1&f=ST"
        )
        self.assertEqual(
            config.deck_url("1", "2", "ST"),
            "https://mtgtop8.com/event?e=1&d=2&f=ST",
        )
        self.assertEqual(
            config.FORMAT_BY_KEY["historic_brawl"].attribution,
            "https://mtgtop8.com/format?f=EDH",
        )


# ---------------------------------------------------------------------------
# HTML 解析
# ---------------------------------------------------------------------------


class ParseTests(unittest.TestCase):
    def test_format_events_region_ignores_decoys_and_dedupes(self) -> None:
        html = """
        <select><option value="event?e=111&f=ST">Old</option></select>
        <div class=w_title align=center>LAST 20 EVENTS</div>
        <table>
          <tr><td><a href=event?e=555&f=ST>Latest</a> @ <a class=und href=event?e=555&f=ST>Place</a></td></tr>
          <tr><td><a href=event?e=444&f=ST>Second</a></td></tr>
        </table>
        <div class=Nav_PN_no>Prev</div>
        <div class=w_title align=center>MOST PLAYED CARDS</div>
        <select><option value="event?e=222&f=ST">Decks to beat</option></select>
        """
        self.assertEqual(mtg_parse.parse_format_events(html, "ST"), ["555", "444"])

    def test_format_events_respects_limit_and_missing_marker(self) -> None:
        rows = "".join(f"<a href=event?e={100 + i}&f=PI>x</a>" for i in range(12))
        html = f"<div>LAST 20 EVENTS</div>{rows}<div>MOST PLAYED CARDS</div>"
        self.assertEqual(
            mtg_parse.parse_format_events(html, "PI", max_events=8),
            [str(100 + i) for i in range(8)],
        )
        self.assertEqual(mtg_parse.parse_format_events("<html>no marker</html>", "PI"), [])

    def test_event_deck_refs_caps_top8_and_never_captures_players(self) -> None:
        model = _model_with(
            _load_base_model(), ST={"event_count": 1, "decks_per_event": 10}
        )
        routes = fixture_site.render_site(model)
        event_id = fixture_site.build_events(model, "ST")[0]["event_id"]
        html = routes[config.event_url(event_id, "ST")]
        self.assertIn("FixturePlayer01", html)  # fixture 确实带牌手名
        refs = mtg_parse.parse_event_deck_refs(html, event_id, "ST", max_decks=8)
        self.assertEqual(len(refs), 8)
        self.assertTrue(all(ref.archetype for ref in refs))
        self.assertFalse(any("FixturePlayer" in ref.archetype for ref in refs))
        self.assertFalse(hasattr(refs[0], "player"))
        self.assertEqual(len({ref.deck_id for ref in refs}), 8)
        # 侧栏顺序保持（fixture 第 3/4 行名次为 3-4，不影响顺序/上限）。
        self.assertEqual(refs[0].archetype, "Fixture Aggro")

    def test_event_deck_refs_broken_html_is_empty(self) -> None:
        self.assertEqual(mtg_parse.parse_event_deck_refs("<html></html>", "1", "ST"), [])

    def test_parse_decklist_matches_rendered_model(self) -> None:
        model = _load_base_model()
        routes = fixture_site.render_site(model)
        events = fixture_site.build_events(model, "ST")
        deck = events[0]["decks"][0]
        html = routes[config.deck_url(events[0]["event_id"], deck["deck_id"], "ST")]
        parsed = mtg_parse.parse_decklist(html)
        self.assertEqual(dict(parsed.mainboard), deck["mainboard"])
        self.assertEqual(dict(parsed.sideboard), deck["sideboard"])
        self.assertIn("SIDEBOARD", parsed.sections)
        self.assertTrue(mtg_parse.is_valid_deck(parsed))

    def test_parse_decklist_commander_is_mainboard(self) -> None:
        model = _load_base_model()
        routes = fixture_site.render_site(model)
        events = fixture_site.build_events(model, "EDH")
        deck = events[0]["decks"][0]
        html = routes[config.deck_url(events[0]["event_id"], deck["deck_id"], "EDH")]
        parsed = mtg_parse.parse_decklist(html)
        self.assertEqual(parsed.sideboard, [])
        self.assertIn(deck["archetype"], {name for name, _ in parsed.mainboard})
        self.assertIn("COMMANDER", parsed.sections)
        self.assertEqual(sum(copies for _, copies in parsed.mainboard), 100)
        self.assertTrue(mtg_parse.is_valid_deck(parsed))

    def test_parse_decklist_unescapes_entities(self) -> None:
        html = """
        <div style="display:flex;align-content:stretch;">
          <div class=O14>28 INSTANTS and SORC.</div>
          <div id=md001 class="deck_line hover_tr" onclick="AffCard('a','Fixture+Rune+%26+Sigil','','');">4 <span class=L14>Fixture Rune &amp; Sigil</span> </div>
          <div class=O14>SIDEBOARD</div>
          <div id=sb001 class="deck_line hover_tr" onclick="AffCard('b','Fixture+Caf%C3%A9','','');">2 <span class=L14>Fixture Caf&#233;</span> </div>
        </div>
        <div id=card_div></div>
        """
        parsed = mtg_parse.parse_decklist(html)
        self.assertEqual(parsed.mainboard, [("Fixture Rune & Sigil", 4)])
        self.assertEqual(parsed.sideboard, [("Fixture Café", 2)])
        # 分区标题缺失时（畸形页面）退回 id 前缀判断。
        no_section = mtg_parse.parse_decklist(
            '<div style="align-content:stretch;">'
            '<div id=md001 class="deck_line">1 <span class=L14>A</span></div>'
            '<div id=sb001 class="deck_line">1 <span class=L14>B</span></div>'
            "</div><div id=card_div></div>"
        )
        self.assertEqual(no_section.mainboard, [("A", 1)])
        self.assertEqual(no_section.sideboard, [("B", 1)])

    def test_parse_decklist_broken_html_does_not_raise(self) -> None:
        for html in ("", "<html><body>nope</body></html>", "<div id=bomb"):
            parsed = mtg_parse.parse_decklist(html)
            self.assertEqual(parsed.mainboard, [])
            self.assertEqual(parsed.sideboard, [])

    def test_decode_iso8859_1(self) -> None:
        self.assertEqual(fetcher.decode_iso8859_1(b"Fixture Caf\xe9"), "Fixture Café")


# ---------------------------------------------------------------------------
# 聚合
# ---------------------------------------------------------------------------


def _sample(archetype: str, mainboard: dict, sideboard: dict | None = None):
    return aggregate.DeckSample(
        archetype=archetype,
        mainboard=dict(mainboard),
        sideboard=dict(sideboard or {}),
    )


class AggregateTests(unittest.TestCase):
    def test_constructed_aggregation(self) -> None:
        samples = [
            _sample("Archetype A", {"Fixture Bolt": 4, "Fixture Golem": 2}, {"Ward": 2}),
            _sample("Archetype A", {"Fixture Bolt": 3, "Fixture Golem": 2}, {"Ward": 1}),
            _sample("Archetype A", {"Fixture Bolt": 4}, {}),
            _sample("Archetype B", {"Fixture Bolt": 4}),
        ]
        total, archetypes = aggregate.aggregate_constructed(samples)
        self.assertEqual(total, 4)  # 单份牌表原型不计入 archetypes，但计入 sampleSize
        self.assertEqual(len(archetypes), 1)
        only = archetypes[0]
        self.assertEqual(only["name"], "Archetype A")
        self.assertEqual(only["id"], "archetype-a")
        self.assertAlmostEqual(only["metaShare"], 0.75)
        cards = {card["nameEn"]: card for card in only["mainboardCards"]}
        self.assertAlmostEqual(cards["Fixture Bolt"]["inclusionRate"], 1.0)
        self.assertAlmostEqual(cards["Fixture Golem"]["inclusionRate"], round(2 / 3, 4))
        signature = {card["nameEn"]: card for card in only["signatureCards"]}
        self.assertAlmostEqual(signature["Fixture Bolt"]["avgCopies"], round(11 / 3, 2))
        self.assertAlmostEqual(signature["Fixture Golem"]["avgCopies"], round(4 / 3, 2))
        self.assertEqual(
            [card["nameEn"] for card in only["mainboardCards"]],
            ["Fixture Bolt", "Fixture Golem"],  # 命中率降序，同率按名称
        )
        self.assertEqual(
            [card["nameEn"] for card in only["sideboardCards"]], ["Ward"]
        )

    def test_signature_cards_limited_and_sorted(self) -> None:
        cards = {f"Card {index:02d}": (1 if index % 2 else 4) for index in range(20)}
        total, archetypes = aggregate.aggregate_constructed(
            [_sample("Big", cards), _sample("Big", cards)]
        )
        self.assertEqual(total, 2)
        signature = archetypes[0]["signatureCards"]
        self.assertEqual(len(signature), config.SIGNATURE_CARD_LIMIT)
        rates = [card["inclusionRate"] for card in signature]
        self.assertEqual(rates, sorted(rates, reverse=True))

    def test_archetype_id_collision_is_suffixed(self) -> None:
        samples = [
            _sample("A/B", {"X": 1}),
            _sample("A/B", {"X": 1}),
            _sample("A B", {"X": 1}),
            _sample("A B", {"X": 1}),
        ]
        _, archetypes = aggregate.aggregate_constructed(samples)
        ids = [item["id"] for item in archetypes]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertTrue(any(item.endswith("-2") for item in ids))

    def test_min_archetype_decks_threshold(self) -> None:
        total, archetypes = aggregate.aggregate_constructed(
            [_sample("Only One", {"X": 1})]
        )
        self.assertEqual(total, 1)
        self.assertEqual(archetypes, [])

    def test_brawl_staples(self) -> None:
        samples = [
            _sample("Commander A", {"Staple": 1, "Rare": 1}),
            _sample("Commander B", {"Staple": 1}),
        ]
        total, staples = aggregate.aggregate_brawl(samples)
        self.assertEqual(total, 2)
        by_name = {item["nameEn"]: item["inclusionRate"] for item in staples}
        self.assertAlmostEqual(by_name["Staple"], 1.0)
        self.assertAlmostEqual(by_name["Rare"], 0.5)
        self.assertEqual([item["nameEn"] for item in staples], ["Staple", "Rare"])

    def test_empty_samples(self) -> None:
        self.assertEqual(aggregate.aggregate_constructed([]), (0, []))
        self.assertEqual(aggregate.aggregate_brawl([]), (0, []))


# ---------------------------------------------------------------------------
# schema
# ---------------------------------------------------------------------------


class SchemaTests(unittest.TestCase):
    def _valid_constructed(self) -> tuple[dict, bytes]:
        samples = [
            _sample("Fixture Aggro", {"Fixture Bolt": 4}, {"Ward": 2}),
            _sample("Fixture Aggro", {"Fixture Bolt": 3}, {"Ward": 1}),
        ]
        size, archetypes = aggregate.aggregate_constructed(samples)
        snapshot = schema.build_snapshot(
            config.FORMAT_BY_KEY["standard"], 1700000000, size, archetypes=archetypes
        )
        return snapshot, schema.render_json_bytes(snapshot)

    def test_valid_snapshot_passes(self) -> None:
        snapshot, _ = self._valid_constructed()
        self.assertEqual(schema.validate_snapshot(snapshot), [])
        self.assertEqual(
            schema.validate_snapshot(
                snapshot,
                expected_format="standard",
                expected_quality="direct",
                min_sample_size=2,
            ),
            [],
        )

    def test_extra_fields_are_rejected(self) -> None:
        snapshot, _ = self._valid_constructed()
        snapshot["playerName"] = "leak"
        errors = schema.validate_snapshot(snapshot)
        self.assertTrue(errors)

    def test_timeless_placeholder(self) -> None:
        snapshot = schema.build_snapshot(
            config.FORMAT_BY_KEY["timeless"], 1700000000, 0, archetypes=[]
        )
        self.assertEqual(snapshot["quality"], "none")
        self.assertEqual(snapshot["sampleSize"], 0)
        self.assertEqual(snapshot["archetypes"], [])
        self.assertEqual(
            schema.validate_snapshot(
                snapshot, expected_format="timeless", expected_quality="none"
            ),
            [],
        )

    def test_wrong_quality_and_rate_are_rejected(self) -> None:
        snapshot, _ = self._valid_constructed()
        snapshot["quality"] = "proxy"
        self.assertTrue(
            schema.validate_snapshot(snapshot, expected_quality="direct")
        )
        snapshot, _ = self._valid_constructed()
        snapshot["archetypes"][0]["mainboardCards"][0]["inclusionRate"] = 1.5
        self.assertTrue(schema.validate_snapshot(snapshot))

    def test_manifest_and_size_bytes(self) -> None:
        snapshot, data = self._valid_constructed()
        snapshot2 = schema.build_snapshot(
            config.FORMAT_BY_KEY["timeless"], 1700000000, 0, archetypes=[]
        )
        data2 = schema.render_json_bytes(snapshot2)
        files = {key: b"" for key in config.FROZEN_FORMAT_KEYS}
        files["standard"] = data
        files["timeless"] = data2
        # 其余赛制用占位数据满足键集合（仅用于 manifest 校验路径）。
        for key in config.FROZEN_FORMAT_KEYS:
            if key not in ("standard", "timeless"):
                spec = config.FORMAT_BY_KEY[key]
                files[key] = schema.render_json_bytes(
                    schema.build_snapshot(spec, 1700000000, 0, archetypes=[])
                )
        entries = {
            key: {
                "generatedAt": 1700000000,
                "sizeBytes": len(files[key]),
                "schemaVersion": 1,
                "quality": config.FORMAT_BY_KEY[key].quality,
                "sampleSize": 0,
            }
            for key in config.FROZEN_FORMAT_KEYS
        }
        manifest = schema.build_manifest(1700000000, entries)
        self.assertEqual(schema.validate_manifest(manifest, {k: len(v) for k, v in files.items()}), [])
        manifest["formats"]["standard"]["sizeBytes"] += 1
        self.assertTrue(schema.validate_manifest(manifest, {k: len(v) for k, v in files.items()}))

    def test_render_is_deterministic(self) -> None:
        snapshot, data = self._valid_constructed()
        again = schema.render_json_bytes(snapshot)
        self.assertEqual(data, again)
        self.assertEqual(schema.sha256_hex(data), schema.sha256_hex(again))
        self.assertTrue(data.decode("utf-8").endswith("\n"))
        self.assertEqual(data.decode("utf-8").count("\n"), 1)


# ---------------------------------------------------------------------------
# 抓取预算/延迟
# ---------------------------------------------------------------------------


class FetcherTests(unittest.TestCase):
    def test_request_budget_cap(self) -> None:
        transport = _CountingTransport()
        fetch = fetcher.Fetcher(transport, max_requests=2, delay=0)
        fetch.get("https://fixture.invalid/a")
        fetch.get("https://fixture.invalid/b")
        self.assertEqual(fetch.remaining, 0)
        with self.assertRaises(fetcher.BudgetExceeded):
            fetch.get("https://fixture.invalid/c")
        self.assertEqual(len(transport.calls), 2)
        self.assertTrue(fetch.budget_exhausted)

    def test_crawl_delay_between_requests(self) -> None:
        clock = _FakeClock()
        transport = _CountingTransport()
        fetch = fetcher.Fetcher(
            transport,
            max_requests=3,
            delay=5.0,
            sleep=clock.sleep,
            clock=clock.monotonic,
        )
        for index in range(3):
            fetch.get(f"https://fixture.invalid/{index}")
        self.assertEqual(clock.sleeps, [5.0, 5.0])  # 首次不等；之后每次 >=5s
        self.assertEqual(fetch.requests_made, 3)

    def test_fixture_transport_missing_url_is_fetch_error(self) -> None:
        transport = fetcher.FixtureTransport({"https://fixture.invalid/a": "<html>"})
        self.assertEqual(transport.fetch("https://fixture.invalid/a"), "<html>")
        with self.assertRaises(fetcher.FetchError):
            transport.fetch("https://fixture.invalid/missing")


# ---------------------------------------------------------------------------
# fixture 站点
# ---------------------------------------------------------------------------


class FixtureSiteTests(unittest.TestCase):
    def test_render_covers_expected_routes(self) -> None:
        model = _load_base_model()
        routes = fixture_site.render_site(model)
        expected = 0
        for code, fmt in model["formats"].items():
            expected += 1 + fmt["event_count"] + fmt["event_count"] * fmt["decks_per_event"]
            self.assertIn(config.format_url(code), routes)
        self.assertEqual(len(routes), expected)
        # 页面里确实带牌手名（证明"输出不含牌手名"的断言有意义）。
        sample_url = next(url for url in routes if "/event?" in url)
        self.assertIn("FixturePlayer", routes[sample_url])

    def test_render_is_deterministic(self) -> None:
        model = _load_base_model()
        self.assertEqual(
            fixture_site.render_site(model), fixture_site.render_site(model)
        )


# ---------------------------------------------------------------------------
# 端到端（离线）
# ---------------------------------------------------------------------------


class PipelineTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.base_model = _load_base_model()

    def test_offline_full_run_schema_manifest_size_and_no_leaks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fixtures_dir = _write_fixtures(tmp_path, self.base_model)
            out_dir = tmp_path / "out"
            result = pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(out_dir),
                    offline_fixtures=fixtures_dir,
                    now=1700000000,
                    log=_noop,
                )
            )
            self.assertEqual(result.requests_made, 274)  # 静态最坏 275 之内
            self.assertLessEqual(result.requests_made, config.MAX_REQUESTS)
            self.assertEqual(
                [result.formats[key].status for key in config.FROZEN_FORMAT_KEYS],
                ["new", "new", "new", "new", "placeholder"],
            )
            meta_dir = out_dir / "meta"
            self.assertTrue(meta_dir.is_dir())
            self.assertEqual(
                sorted(path.name for path in meta_dir.iterdir()),
                sorted([f"{key}.json" for key in config.FROZEN_FORMAT_KEYS] + ["manifest.json"]),
            )
            files = _read_meta(meta_dir)
            manifest = json.loads((meta_dir / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(schema.validate_output_set(files, manifest), [])
            self.assertEqual(manifest["schemaVersion"], 1)
            self.assertEqual(manifest["generatedAt"], 1700000000)
            for key in config.FROZEN_FORMAT_KEYS:
                entry = manifest["formats"][key]
                self.assertEqual(entry["sizeBytes"], len(files[key]))
                snapshot = json.loads(files[key].decode("utf-8"))
                self.assertEqual(snapshot["generatedAt"], 1700000000)
                self.assertEqual(snapshot["format"], key)
                if key == "timeless":
                    self.assertEqual(snapshot["quality"], "none")
                    self.assertEqual(snapshot["sampleSize"], 0)
                    self.assertEqual(snapshot["archetypes"], [])
                elif key == "historic_brawl":
                    self.assertEqual(snapshot["quality"], "proxy")
                    self.assertEqual(snapshot["sampleSize"], 48)
                    self.assertTrue(snapshot["staples"])
                else:
                    self.assertEqual(snapshot["quality"], "direct")
                    self.assertEqual(snapshot["sampleSize"], 64)
                    self.assertTrue(snapshot["archetypes"])
                    self.assertLessEqual(
                        sum(item["metaShare"] for item in snapshot["archetypes"]), 1.0 + 1e-9
                    )
                    for archetype in snapshot["archetypes"]:
                        self.assertGreaterEqual(len(archetype["mainboardCards"]), 1)
                        self.assertLessEqual(len(archetype["signatureCards"]), config.SIGNATURE_CARD_LIMIT)
            # 红线：输出不允许出现牌手名/原始牌表字段。
            combined = b"".join(files.values())
            self.assertNotIn(b"FixturePlayer", combined)
            self.assertNotIn(b"player", combined.lower())

            # 确定性：同一 now 再跑一次，字节与 sha256 完全一致。
            out_dir2 = tmp_path / "out2"
            pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(out_dir2),
                    offline_fixtures=fixtures_dir,
                    now=1700000000,
                    log=_noop,
                )
            )
            files2 = _read_meta(out_dir2 / "meta")
            for key in config.FROZEN_FORMAT_KEYS:
                self.assertEqual(files[key], files2[key])
                self.assertEqual(
                    schema.sha256_hex(files[key]), schema.sha256_hex(files2[key])
                )
            self.assertEqual(
                (meta_dir / "manifest.json").read_bytes(),
                (out_dir2 / "meta" / "manifest.json").read_bytes(),
            )

    def test_below_minimum_retains_previous_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            full_dir = _write_fixtures(tmp_path, self.base_model, name="full")
            first_out = tmp_path / "first"
            pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(first_out),
                    offline_fixtures=full_dir,
                    now=1700000000,
                    log=_noop,
                )
            )
            first_meta = first_out / "meta"
            old_standard = (first_meta / "standard.json").read_bytes()
            old_manifest = json.loads(
                (first_meta / "manifest.json").read_text(encoding="utf-8")
            )

            deficient = _model_with(
                self.base_model, ST={"event_count": 1, "decks_per_event": 7}
            )
            deficient_dir = _write_fixtures(tmp_path, deficient, name="deficient")
            second_out = tmp_path / "second"
            result = pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(second_out),
                    existing_dir=str(first_out),
                    offline_fixtures=deficient_dir,
                    now=1700000000 + 1000,
                    log=_noop,
                )
            )
            self.assertEqual(result.formats["standard"].status, "retained")
            self.assertEqual(result.formats["standard"].sample_size, 64)
            second_meta = second_out / "meta"
            self.assertEqual(
                (second_meta / "standard.json").read_bytes(), old_standard
            )
            manifest = json.loads(
                (second_meta / "manifest.json").read_text(encoding="utf-8")
            )
            self.assertEqual(
                manifest["formats"]["standard"]["generatedAt"],
                old_manifest["formats"]["standard"]["generatedAt"],
            )
            self.assertEqual(
                manifest["formats"]["standard"]["sizeBytes"],
                len(old_standard),
            )
            self.assertEqual(manifest["formats"]["pioneer"]["generatedAt"], 1700001000)
            self.assertEqual(manifest["generatedAt"], 1700001000)
            files = _read_meta(second_meta)
            self.assertEqual(schema.validate_output_set(files, manifest), [])

    def test_all_formats_fail_writes_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            empty_model = copy.deepcopy(self.base_model)
            for fmt in empty_model["formats"].values():
                fmt["event_count"] = 0
            fixtures_dir = _write_fixtures(tmp_path, empty_model)
            out_dir = tmp_path / "out"
            with self.assertRaises(pipeline.PipelineFailure) as ctx:
                pipeline.run_pipeline(
                    pipeline.RunConfig(
                        out_dir=str(out_dir),
                        offline_fixtures=fixtures_dir,
                        now=1700000000,
                        log=_noop,
                    )
                )
            self.assertIn("不写任何输出", str(ctx.exception))
            self.assertFalse(out_dir.exists())
            # CLI 同样返回非零且不落盘。
            with mock.patch("sys.stderr"), mock.patch("sys.stdout"):
                exit_code = pipeline.main(
                    ["--out", str(out_dir), "--offline-fixtures", fixtures_dir]
                )
            self.assertEqual(exit_code, 1)
            self.assertFalse(out_dir.exists())

    def test_missing_one_format_fails_atomically(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            deficient = _model_with(self.base_model, ST={"event_count": 0})
            fixtures_dir = _write_fixtures(tmp_path, deficient)
            out_dir = tmp_path / "out"
            with self.assertRaises(pipeline.PipelineFailure) as ctx:
                pipeline.run_pipeline(
                    pipeline.RunConfig(
                        out_dir=str(out_dir),
                        offline_fixtures=fixtures_dir,
                        now=1700000000,
                        log=_noop,
                    )
                )
            self.assertTrue(any("standard" in detail for detail in ctx.exception.details))
            self.assertFalse(out_dir.exists())

    def test_all_deficient_retains_all_before_timeless_refresh(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            full_dir = _write_fixtures(tmp_path, self.base_model, name="full")
            first_out = tmp_path / "first"
            pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(first_out),
                    offline_fixtures=full_dir,
                    now=1700000000,
                    log=_noop,
                )
            )
            deficient = copy.deepcopy(self.base_model)
            for fmt in deficient["formats"].values():
                fmt["event_count"] = 0
            deficient_dir = _write_fixtures(tmp_path, deficient, name="deficient")
            second_out = tmp_path / "second"
            result = pipeline.run_pipeline(
                pipeline.RunConfig(
                    out_dir=str(second_out),
                    existing_dir=str(first_out),
                    offline_fixtures=deficient_dir,
                    now=1700005000,
                    log=_noop,
                )
            )
            for key in ("standard", "pioneer", "historic", "historic_brawl"):
                self.assertEqual(result.formats[key].status, "retained", key)
                self.assertEqual(result.formats[key].generated_at, 1700000000)
            self.assertEqual(result.formats["timeless"].status, "placeholder")
            self.assertEqual(result.formats["timeless"].generated_at, 1700005000)

    def test_pioneer_supplements_explorer_within_budget(self) -> None:
        model = _model_with(
            self.base_model,
            PI={"event_count": 1, "decks_per_event": 2},
            EXP={"event_count": 2, "decks_per_event": 4},
        )
        routes = fixture_site.render_site(model)
        transport = fetcher.FixtureTransport(routes)
        fetch = fetcher.Fetcher(transport, delay=0)
        crawler = pipeline.Crawler(fetch)
        crawler.set_reserve_provider(lambda: 0)
        stats = crawler.crawl_format(config.FORMAT_BY_KEY["pioneer"])
        self.assertGreaterEqual(stats.valid_decks, config.MIN_DECKS_PER_FORMAT)
        self.assertGreaterEqual(stats.supplemental_events, 1)
        self.assertTrue(any("format?f=EXP" in url for url in fetch.urls))

    def test_pioneer_skips_explorer_when_budget_reserved(self) -> None:
        model = _model_with(
            self.base_model,
            PI={"event_count": 1, "decks_per_event": 2},
            EXP={"event_count": 2, "decks_per_event": 4},
        )
        routes = fixture_site.render_site(model)
        transport = fetcher.FixtureTransport(routes)
        fetch = fetcher.Fetcher(transport, delay=0)
        crawler = pipeline.Crawler(fetch)
        crawler.set_reserve_provider(lambda: max(0, fetch.remaining - 5))
        stats = crawler.crawl_format(config.FORMAT_BY_KEY["pioneer"])
        self.assertLess(stats.valid_decks, config.MIN_DECKS_PER_FORMAT)
        self.assertEqual(stats.supplemental_events, 0)
        self.assertFalse(any("format?f=EXP" in url for url in fetch.urls))

    def test_offline_run_never_builds_network_transport(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fixtures_dir = _write_fixtures(tmp_path, self.base_model)
            out_dir = tmp_path / "out"
            with mock.patch.object(
                fetcher,
                "build_network_transport",
                side_effect=AssertionError("offline run must not touch network"),
            ):
                result = pipeline.run_pipeline(
                    pipeline.RunConfig(
                        out_dir=str(out_dir),
                        offline_fixtures=fixtures_dir,
                        now=1700000000,
                        log=_noop,
                    )
                )
            self.assertEqual(result.formats["standard"].status, "new")


# ---------------------------------------------------------------------------
# self-test 入口
# ---------------------------------------------------------------------------


def main(argv=None) -> int:
    """运行全部离线测试；返回 0/1。"""
    import argparse

    parser = argparse.ArgumentParser(
        prog="test_self", description="Meta pipeline 离线自测（零网络）"
    )
    parser.add_argument("-v", "--verbose", action="store_true", help="逐条打印用例")
    args = parser.parse_args(argv)

    # 全局网络闸门：自测期间任何真实 socket/urllib 连接都会直接失败。
    def _blocked_open(*_args, **_kwargs):
        raise AssertionError("self-test must be fully offline: network access blocked")

    loader = unittest.TestLoader()
    suite = loader.loadTestsFromModule(sys.modules[__name__])
    with mock.patch.object(urllib.request.OpenerDirector, "open", _blocked_open), mock.patch.object(
        socket.socket, "connect", _blocked_open
    ):
        result = unittest.TextTestRunner(
            stream=sys.stdout, verbosity=2 if args.verbose else 1
        ).run(suite)

    total = result.testsRun
    failures = len(result.failures) + len(result.errors)
    if result.wasSuccessful():
        print(f"[test_self] OK：{total} 个离线用例全部通过（零网络）")
        return 0
    print(f"[test_self] FAIL：{failures}/{total} 个用例失败")
    return 1


if __name__ == "__main__":
    sys.exit(main())
