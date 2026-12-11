"""输出 JSON 的冻结 schema 构造与严格校验（schemaVersion=1）。

"严格"指：每层只允许白名单键，数值/类型/范围逐项校验；未知键（例如有人误把
牌手名或原始牌表字段塞进来）一律判失败。流水线在写盘前必须用
:func:`validate_output_set` 校验整套文件 + manifest，失败则一个文件都不写。
"""

from __future__ import annotations

import hashlib
import json
import math
from typing import Dict, List, Optional

from meta_pipeline import config

# ---------------------------------------------------------------------------
# 键白名单（冻结 schema）
# ---------------------------------------------------------------------------

SNAPSHOT_BASE_KEYS = (
    "schemaVersion",
    "format",
    "generatedAt",
    "source",
    "license",
    "attribution",
    "quality",
    "sampleSize",
)
CONSTRUCTED_SNAPSHOT_KEYS = SNAPSHOT_BASE_KEYS + ("archetypes",)
BRAWL_SNAPSHOT_KEYS = SNAPSHOT_BASE_KEYS + ("staples",)

ARCHETYPE_KEYS = (
    "id",
    "name",
    "metaShare",
    "signatureCards",
    "mainboardCards",
    "sideboardCards",
)
SIGNATURE_CARD_KEYS = ("nameEn", "inclusionRate", "avgCopies")
CARD_KEYS = ("nameEn", "inclusionRate")
STAPLE_KEYS = ("nameEn", "inclusionRate")

MANIFEST_KEYS = ("schemaVersion", "generatedAt", "formats")
MANIFEST_FORMAT_KEYS = (
    "generatedAt",
    "sizeBytes",
    "schemaVersion",
    "quality",
    "sampleSize",
)

VALID_QUALITIES = ("direct", "proxy", "none")


# ---------------------------------------------------------------------------
# 构造
# ---------------------------------------------------------------------------


def build_snapshot(
    spec: config.FormatSpec,
    generated_at: int,
    sample_size: int,
    archetypes: Optional[List[dict]] = None,
    staples: Optional[List[dict]] = None,
) -> dict:
    """按赛制类型构造一份快照对象（键顺序固定）。"""
    snapshot: dict = {
        "schemaVersion": config.SCHEMA_VERSION,
        "format": spec.key,
        "generatedAt": int(generated_at),
        "source": config.SOURCE,
        "license": config.LICENSE,
        "attribution": spec.attribution,
        "quality": spec.quality,
        "sampleSize": int(sample_size),
    }
    if spec.kind == "brawl":
        snapshot["staples"] = list(staples or [])
    else:
        snapshot["archetypes"] = list(archetypes or [])
    return snapshot


def build_manifest(generated_at: int, entries: Dict[str, dict]) -> dict:
    """entries: formatKey -> {generatedAt,sizeBytes,schemaVersion,quality,sampleSize}。"""
    formats = {key: entries[key] for key in config.FROZEN_FORMAT_KEYS}
    return {
        "schemaVersion": config.SCHEMA_VERSION,
        "generatedAt": int(generated_at),
        "formats": formats,
    }


def render_json_bytes(obj: dict) -> bytes:
    """确定性序列化：UTF-8、紧凑分隔符、固定键序、末尾换行（字节级可复现）。"""
    text = json.dumps(
        obj, ensure_ascii=False, allow_nan=False, separators=(",", ":"), sort_keys=False
    )
    return (text + "\n").encode("utf-8")


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# ---------------------------------------------------------------------------
# 校验
# ---------------------------------------------------------------------------


def _is_int(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _is_number(value) -> bool:
    return (
        isinstance(value, (int, float))
        and not isinstance(value, bool)
        and math.isfinite(float(value))
    )


def _check_rate(errors: List[str], path: str, value) -> None:
    if not _is_number(value) or not (0.0 <= float(value) <= 1.0):
        errors.append(f"{path}: inclusionRate/metaShare 必须是 0..1 的数字")


def _check_name(errors: List[str], path: str, value) -> None:
    if not isinstance(value, str) or not value.strip():
        errors.append(f"{path}: nameEn 必须是非空字符串")
        return
    if len(value) > 200:
        errors.append(f"{path}: nameEn 过长")
    if any(ord(ch) < 0x20 for ch in value):
        errors.append(f"{path}: nameEn 含控制字符")


def _check_card_list(
    errors: List[str], path: str, cards, with_copies: bool, require_non_empty: bool
) -> None:
    if not isinstance(cards, list):
        errors.append(f"{path}: 必须是数组")
        return
    if require_non_empty and not cards:
        errors.append(f"{path}: 不能为空")
    expected_keys = SIGNATURE_CARD_KEYS if with_copies else CARD_KEYS
    seen = set()
    for index, card in enumerate(cards):
        item_path = f"{path}[{index}]"
        if not isinstance(card, dict):
            errors.append(f"{item_path}: 必须是对象")
            continue
        if tuple(card.keys()) != expected_keys:
            errors.append(f"{item_path}: 键必须恰好是 {expected_keys}，实际 {tuple(card.keys())}")
            continue
        _check_name(errors, f"{item_path}.nameEn", card["nameEn"])
        if card["nameEn"] in seen:
            errors.append(f"{item_path}: 卡名重复 {card['nameEn']!r}")
        seen.add(card["nameEn"])
        _check_rate(errors, f"{item_path}.inclusionRate", card["inclusionRate"])
        if with_copies:
            if not _is_number(card["avgCopies"]) or float(card["avgCopies"]) < 0:
                errors.append(f"{item_path}.avgCopies: 必须是 >=0 的数字")


def validate_snapshot(
    snapshot,
    expected_format: Optional[str] = None,
    expected_quality: Optional[str] = None,
    min_sample_size: Optional[int] = None,
) -> List[str]:
    """逐项校验单份快照；返回错误列表（空 = 通过）。"""
    errors: List[str] = []
    if not isinstance(snapshot, dict):
        return ["snapshot: 顶层必须是对象"]

    fmt = snapshot.get("format")
    spec = config.FORMAT_BY_KEY.get(fmt) if isinstance(fmt, str) else None
    if spec is None:
        errors.append(f"format: 非法赛制键 {fmt!r}")
        return errors
    if expected_format is not None and fmt != expected_format:
        errors.append(f"format: 期望 {expected_format!r}，实际 {fmt!r}")

    expected_keys = (
        BRAWL_SNAPSHOT_KEYS if spec.kind == "brawl" else CONSTRUCTED_SNAPSHOT_KEYS
    )
    if tuple(snapshot.keys()) != expected_keys:
        errors.append(
            f"顶层键必须恰好是 {expected_keys}，实际 {tuple(snapshot.keys())}"
        )
        # 继续做类型检查（键集合不符时仍尽量给出具体错误）
        return errors

    if snapshot["schemaVersion"] != config.SCHEMA_VERSION:
        errors.append(f"schemaVersion: 必须是 {config.SCHEMA_VERSION}")
    if not _is_int(snapshot["generatedAt"]) or snapshot["generatedAt"] <= 0:
        errors.append("generatedAt: 必须是正整数（UTC unix 秒）")
    for field in ("source", "license", "attribution"):
        value = snapshot[field]
        if not isinstance(value, str) or not value.strip():
            errors.append(f"{field}: 必须是非空字符串")
    if snapshot["attribution"] not in (config.BASE_URL, spec.attribution):
        errors.append(f"attribution: 必须指向 source 的 MTGTop8 页面（{spec.attribution}）")

    quality = snapshot["quality"]
    if quality not in VALID_QUALITIES:
        errors.append(f"quality: 必须是 {VALID_QUALITIES} 之一")
    if expected_quality is not None and quality != expected_quality:
        errors.append(f"quality: 期望 {expected_quality!r}，实际 {quality!r}")
    if spec.quality != "none" and quality == "none":
        errors.append("quality: 有数据的赛制不允许为 none")

    if not _is_int(snapshot["sampleSize"]) or snapshot["sampleSize"] < 0:
        errors.append("sampleSize: 必须是 >=0 的整数")
    elif min_sample_size is not None and snapshot["sampleSize"] < min_sample_size:
        errors.append(
            f"sampleSize: 有数据赛制必须 >= {min_sample_size}，实际 {snapshot['sampleSize']}"
        )

    if spec.kind == "brawl":
        staples = snapshot["staples"]
        if not isinstance(staples, list):
            errors.append("staples: 必须是数组")
        else:
            if quality == "proxy" and not staples:
                errors.append("staples: proxy 赛制不能为空数组")
            seen = set()
            for index, staple in enumerate(staples):
                item_path = f"staples[{index}]"
                if not isinstance(staple, dict):
                    errors.append(f"{item_path}: 必须是对象")
                    continue
                if tuple(staple.keys()) != STAPLE_KEYS:
                    errors.append(
                        f"{item_path}: 键必须恰好是 {STAPLE_KEYS}，实际 {tuple(staple.keys())}"
                    )
                    continue
                _check_name(errors, f"{item_path}.nameEn", staple["nameEn"])
                if staple["nameEn"] in seen:
                    errors.append(f"{item_path}: 卡名重复 {staple['nameEn']!r}")
                seen.add(staple["nameEn"])
                _check_rate(errors, f"{item_path}.inclusionRate", staple["inclusionRate"])
        return errors

    archetypes = snapshot["archetypes"]
    if not isinstance(archetypes, list):
        errors.append("archetypes: 必须是数组")
        return errors
    if spec.quality == "none":
        if archetypes:
            errors.append("archetypes: quality=none 的占位快照必须为空数组")
        if snapshot["sampleSize"] != 0:
            errors.append("sampleSize: quality=none 的占位快照必须为 0")
        return errors
    if not archetypes:
        errors.append("archetypes: 有数据的构筑赛制不能为空数组")

    seen_ids = set()
    seen_names = set()
    for index, archetype in enumerate(archetypes):
        item_path = f"archetypes[{index}]"
        if not isinstance(archetype, dict):
            errors.append(f"{item_path}: 必须是对象")
            continue
        if tuple(archetype.keys()) != ARCHETYPE_KEYS:
            errors.append(
                f"{item_path}: 键必须恰好是 {ARCHETYPE_KEYS}，实际 {tuple(archetype.keys())}"
            )
            continue
        for field in ("id", "name"):
            if not isinstance(archetype[field], str) or not archetype[field].strip():
                errors.append(f"{item_path}.{field}: 必须是非空字符串")
        if archetype["id"] in seen_ids:
            errors.append(f"{item_path}.id: 重复 {archetype['id']!r}")
        if archetype["name"] in seen_names:
            errors.append(f"{item_path}.name: 重复 {archetype['name']!r}")
        seen_ids.add(archetype["id"])
        seen_names.add(archetype["name"])
        _check_rate(errors, f"{item_path}.metaShare", archetype["metaShare"])
        _check_card_list(
            errors,
            f"{item_path}.signatureCards",
            archetype["signatureCards"],
            with_copies=True,
            require_non_empty=True,
        )
        _check_card_list(
            errors,
            f"{item_path}.mainboardCards",
            archetype["mainboardCards"],
            with_copies=False,
            require_non_empty=True,
        )
        _check_card_list(
            errors,
            f"{item_path}.sideboardCards",
            archetype["sideboardCards"],
            with_copies=False,
            require_non_empty=False,
        )
    return errors


def validate_manifest(
    manifest,
    file_sizes: Dict[str, int],
    expected_keys=config.FROZEN_FORMAT_KEYS,
) -> List[str]:
    errors: List[str] = []
    if not isinstance(manifest, dict):
        return ["manifest: 顶层必须是对象"]
    if tuple(manifest.keys()) != MANIFEST_KEYS:
        errors.append(f"manifest 顶层键必须恰好是 {MANIFEST_KEYS}")
        return errors
    if manifest["schemaVersion"] != config.SCHEMA_VERSION:
        errors.append("manifest.schemaVersion: 必须是 1")
    if not _is_int(manifest["generatedAt"]) or manifest["generatedAt"] <= 0:
        errors.append("manifest.generatedAt: 必须是正整数")
    formats = manifest["formats"]
    if not isinstance(formats, dict):
        return errors + ["manifest.formats: 必须是对象"]
    if tuple(formats.keys()) != tuple(expected_keys):
        errors.append(
            f"manifest.formats: 键必须恰好是 {tuple(expected_keys)}，实际 {tuple(formats.keys())}"
        )
    for key in expected_keys:
        entry = formats.get(key)
        if not isinstance(entry, dict):
            errors.append(f"manifest.formats.{key}: 必须是对象")
            continue
        if tuple(entry.keys()) != MANIFEST_FORMAT_KEYS:
            errors.append(
                f"manifest.formats.{key}: 键必须恰好是 {MANIFEST_FORMAT_KEYS}"
            )
            continue
        if entry["schemaVersion"] != config.SCHEMA_VERSION:
            errors.append(f"manifest.formats.{key}.schemaVersion: 必须是 1")
        if not _is_int(entry["generatedAt"]) or entry["generatedAt"] <= 0:
            errors.append(f"manifest.formats.{key}.generatedAt: 必须是正整数")
        if not _is_int(entry["sizeBytes"]) or entry["sizeBytes"] <= 0:
            errors.append(f"manifest.formats.{key}.sizeBytes: 必须是正整数")
        elif key in file_sizes and entry["sizeBytes"] != file_sizes[key]:
            errors.append(
                f"manifest.formats.{key}.sizeBytes: 期望 {file_sizes[key]}，"
                f"实际 {entry['sizeBytes']}"
            )
        if entry["quality"] not in VALID_QUALITIES:
            errors.append(f"manifest.formats.{key}.quality: 非法值")
        if not _is_int(entry["sampleSize"]) or entry["sampleSize"] < 0:
            errors.append(f"manifest.formats.{key}.sampleSize: 必须是 >=0 的整数")
    return errors


def validate_output_set(files: Dict[str, bytes], manifest) -> List[str]:
    """校验"整套输出"：5 份快照 + manifest 自洽（schema/format/quality/sizeBytes）。"""
    errors: List[str] = []
    if tuple(files.keys()) != config.FROZEN_FORMAT_KEYS:
        errors.append(f"输出文件键必须恰好是 {config.FROZEN_FORMAT_KEYS}")
        return errors

    snapshots: Dict[str, dict] = {}
    file_sizes: Dict[str, int] = {}
    for key in config.FROZEN_FORMAT_KEYS:
        data = files[key]
        file_sizes[key] = len(data)
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError as exc:
            errors.append(f"{key}: 输出不是合法 UTF-8（{exc}）")
            continue
        try:
            snapshot = json.loads(text)
        except json.JSONDecodeError as exc:
            errors.append(f"{key}: 不是合法 JSON（{exc}）")
            continue
        snapshots[key] = snapshot
        spec = config.FORMAT_BY_KEY[key]
        errors.extend(
            f"{key}.json: {message}"
            for message in validate_snapshot(
                snapshot,
                expected_format=key,
                expected_quality=spec.quality,
                min_sample_size=(
                    None if spec.quality == "none" else config.MIN_DECKS_PER_FORMAT
                ),
            )
        )

    errors.extend(validate_manifest(manifest, file_sizes))

    if isinstance(manifest, dict):
        formats = manifest.get("formats") or {}
        for key, snapshot in snapshots.items():
            entry = formats.get(key)
            if not isinstance(entry, dict):
                continue
            if entry.get("generatedAt") != snapshot.get("generatedAt"):
                errors.append(f"{key}: manifest.generatedAt 与快照不一致")
            if entry.get("quality") != snapshot.get("quality"):
                errors.append(f"{key}: manifest.quality 与快照不一致")
            if entry.get("sampleSize") != snapshot.get("sampleSize"):
                errors.append(f"{key}: manifest.sampleSize 与快照不一致")
            if isinstance(entry.get("sizeBytes"), int) and entry["sizeBytes"] != file_sizes[key]:
                errors.append(f"{key}: manifest.sizeBytes 与文件字节数不一致")
    return errors
