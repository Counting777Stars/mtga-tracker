#!/usr/bin/env python3
"""MTGA Tracker 可扩展架构与文件管理程序化审查引擎（零外部依赖，纯 Python 3 标准库）。

设计思路：
    借鉴 ArchUnit / dependency-cruiser / Semgrep 的“架构适应度函数（Fitness Functions）”理念，
    将项目红线、模块依赖边界、单文件膨胀上限、安全配置断言与合规规则声明在 `tools/arch_rules.json` 中，
    并支持在 `tools/rules/*.py` 放置自定义插件规则。

用法：
    python tools/arch_guard.py [项目根] [--rules tools/arch_rules.json] [--phase all|phase1..phase6] [--strict] [--json]

退出码：
    0  通过（无 P1/P2 失败、无插件异常；--strict 模式下 P3 警告也算失败）
    1  存在未豁免的规则违规
    2  引擎自身无法完成审查（规则清单缺失、或插件加载/执行异常）
"""

from __future__ import annotations

import argparse
import fnmatch
import importlib.util
import json
import os
import re
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

DEFAULT_IGNORE_DIRS = {
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    "venv",
    ".idea",
    ".vscode",
    "out",
    "_scratch",
}


@dataclass
class Finding:
    rule_id: str
    severity: str  # "P1" | "P2" | "P3"
    path: str
    line: int | None
    message: str
    hint: str = ""
    baselined: bool = False


def _rel_posix(path: Path, root: Path) -> str:
    return path.relative_to(root).as_posix()


def _expand_braces(pattern: str) -> list[str]:
    m = re.search(r"\{([^}]+)\}", pattern)
    if not m:
        return [pattern]
    prefix, suffix = pattern[: m.start()], pattern[m.end() :]
    expanded: list[str] = []
    for opt in m.group(1).split(","):
        expanded.extend(_expand_braces(f"{prefix}{opt.strip()}{suffix}"))
    return expanded


def _matches_any(rel_path: str, patterns: list[str]) -> bool:
    for raw_pat in patterns:
        for pat in _expand_braces(raw_pat):
            candidates = [pat]
            if "/**/" in pat:
                candidates.append(pat.replace("/**/", "/"))
            if pat.startswith("**/"):
                candidates.append(pat[3:])
            for cand in candidates:
                if fnmatch.fnmatch(rel_path, cand):
                    return True
    return False


def _walk_files(root: Path, ignore_dirs: set[str]) -> list[tuple[str, Path]]:
    result: list[tuple[str, Path]] = []
    stack = [root]
    while stack:
        current = stack.pop()
        try:
            entries = list(os.scandir(current))
        except OSError:
            continue
        for entry in entries:
            p = Path(entry.path)
            if entry.is_dir(follow_symlinks=False):
                if entry.name in ignore_dirs or p.is_symlink():
                    continue
                stack.append(p)
            elif entry.is_file(follow_symlinks=False):
                result.append((_rel_posix(p, root), p))
    result.sort(key=lambda item: item[0])
    return result


def _filter_files(
    all_files: list[tuple[str, Path]],
    paths: list[str],
    exclude: list[str],
) -> list[tuple[str, Path]]:
    matched: list[tuple[str, Path]] = []
    for rel, full in all_files:
        if paths and not _matches_any(rel, paths):
            continue
        if exclude and _matches_any(rel, exclude):
            continue
        matched.append((rel, full))
    return matched


def _strip_rust_cfg_test(lines: list[str]) -> list[tuple[int, str]]:
    """Return (1-based line_no, text) excluding #[cfg(test)] mod tests { ... } blocks."""
    out: list[tuple[int, str]] = []
    in_test_mod = False
    awaiting_brace = False
    brace_depth = 0
    for idx, line in enumerate(lines, start=1):
        stripped = line.strip()
        if not in_test_mod and not awaiting_brace and stripped.startswith("#[cfg(test)]"):
            awaiting_brace = True
            continue
        if awaiting_brace:
            if "{" in line:
                brace_depth = line.count("{") - line.count("}")
                awaiting_brace = False
                in_test_mod = brace_depth > 0
            elif stripped.endswith(";"):
                awaiting_brace = False
            continue
        if in_test_mod:
            brace_depth += line.count("{") - line.count("}")
            if brace_depth <= 0:
                in_test_mod = False
                brace_depth = 0
            continue
        out.append((idx, line))
    return out


def _eval_file_exists(root: Path, rule: dict[str, Any]) -> list[Finding]:
    findings: list[Finding] = []
    baseline = set(rule.get("baseline") or [])
    for target in rule.get("required_files") or []:
        full = root / target
        if not full.exists():
            findings.append(
                Finding(
                    rule_id=rule["id"],
                    severity=rule["severity"],
                    path=target,
                    line=None,
                    message=rule.get("message") or f"缺少必要文件: {target}",
                    hint=rule.get("hint", ""),
                    baselined=target in baseline,
                )
            )
    return findings


def _eval_max_lines(
    all_files: list[tuple[str, Path]],
    rule: dict[str, Any],
) -> list[Finding]:
    findings: list[Finding] = []
    limit = int(rule.get("max_lines", 600))
    baseline_caps: dict[str, int] = {
        str(k): int(v) for k, v in (rule.get("baseline_caps") or {}).items()
    }
    targets = _filter_files(all_files, rule.get("paths") or [], rule.get("exclude") or [])
    for rel, full in targets:
        try:
            text = full.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        line_count = text.count("\n") + (1 if text and not text.endswith("\n") else 0)
        if line_count <= limit:
            continue
        if rel in baseline_caps and line_count <= baseline_caps[rel]:
            findings.append(
                Finding(
                    rule_id=rule["id"],
                    severity=rule["severity"],
                    path=rel,
                    line=None,
                    message=f"文件行数 {line_count} 超过目标上限 {limit}（在历史欠账封顶 {baseline_caps[rel]} 内，只降不增）",
                    hint=rule.get("hint", ""),
                    baselined=True,
                )
            )
        else:
            cap_note = (
                f"（已突破历史欠账封顶 {baseline_caps[rel]}！）"
                if rel in baseline_caps
                else f"（上限 {limit} 行）"
            )
            findings.append(
                Finding(
                    rule_id=rule["id"],
                    severity=rule["severity"],
                    path=rel,
                    line=None,
                    message=f"单文件行数 {line_count} 超标 {cap_note}",
                    hint=rule.get("hint", ""),
                    baselined=False,
                )
            )
    return findings


def _eval_forbid_pattern(
    all_files: list[tuple[str, Path]],
    rule: dict[str, Any],
) -> list[Finding]:
    findings: list[Finding] = []
    flags = re.IGNORECASE if rule.get("ignore_case") else 0
    pattern = re.compile(rule["pattern"], flags)
    baseline = set(rule.get("baseline") or [])
    skip_rust_tests = bool(rule.get("skip_rust_tests", False))
    targets = _filter_files(all_files, rule.get("paths") or [], rule.get("exclude") or [])
    for rel, full in targets:
        try:
            raw_lines = full.read_text(encoding="utf-8", errors="ignore").splitlines()
        except OSError:
            continue
        indexed_lines = (
            _strip_rust_cfg_test(raw_lines)
            if (skip_rust_tests and rel.endswith(".rs"))
            else list(enumerate(raw_lines, start=1))
        )
        for line_no, text in indexed_lines:
            if pattern.search(text):
                findings.append(
                    Finding(
                        rule_id=rule["id"],
                        severity=rule["severity"],
                        path=rel,
                        line=line_no,
                        message=rule.get("message") or f"命中禁止模式: {rule['pattern']}",
                        hint=rule.get("hint", ""),
                        baselined=rel in baseline,
                    )
                )
                if rule.get("first_match_only", True):
                    break
    return findings


def _eval_import_boundary(
    all_files: list[tuple[str, Path]],
    rule: dict[str, Any],
) -> list[Finding]:
    findings: list[Finding] = []
    forbidden_patterns = [re.compile(p) for p in (rule.get("forbid_imports") or [])]
    baseline = set(rule.get("baseline") or [])
    targets = _filter_files(all_files, rule.get("paths") or [], rule.get("exclude") or [])
    for rel, full in targets:
        try:
            raw_lines = full.read_text(encoding="utf-8", errors="ignore").splitlines()
        except OSError:
            continue
        indexed_lines = (
            _strip_rust_cfg_test(raw_lines)
            if rel.endswith(".rs")
            else list(enumerate(raw_lines, start=1))
        )
        for line_no, text in indexed_lines:
            stripped = text.strip()
            if stripped.startswith("//") or stripped.startswith("*"):
                continue
            for pat in forbidden_patterns:
                if pat.search(text):
                    findings.append(
                        Finding(
                            rule_id=rule["id"],
                            severity=rule["severity"],
                            path=rel,
                            line=line_no,
                            message=rule.get("message") or f"违反模块依赖边界: {stripped}",
                            hint=rule.get("hint", ""),
                            baselined=rel in baseline,
                        )
                    )
                    break
    return findings


def _resolve_json_path(data: Any, dot_path: str) -> tuple[bool, Any]:
    cur = data
    for part in dot_path.split("."):
        if isinstance(cur, dict) and part in cur:
            cur = cur[part]
        else:
            return False, None
    return True, cur


def _eval_json_assert(root: Path, rule: dict[str, Any]) -> list[Finding]:
    findings: list[Finding] = []
    rel = rule["file"]
    full = root / rel
    baseline = set(rule.get("baseline") or [])
    if not full.exists():
        findings.append(
            Finding(
                rule_id=rule["id"],
                severity=rule["severity"],
                path=rel,
                line=None,
                message=f"JSON 断言目标文件不存在: {rel}",
                hint=rule.get("hint", ""),
                baselined=rel in baseline,
            )
        )
        return findings

    try:
        data = json.loads(full.read_text(encoding="utf-8-sig"))
    except Exception as exc:
        findings.append(
            Finding(
                rule_id=rule["id"],
                severity=rule["severity"],
                path=rel,
                line=None,
                message=f"JSON 解析失败: {exc}",
                hint=rule.get("hint", ""),
                baselined=False,
            )
        )
        return findings

    for assertion in rule.get("assertions") or []:
        dot_path = assertion["path"]
        exists, val = _resolve_json_path(data, dot_path)
        op = assertion["op"]
        expected = assertion.get("value")
        ok = True
        if op == "equals":
            ok = exists and val == expected
        elif op == "not_contains":
            if exists:
                haystack = json.dumps(val, ensure_ascii=False) if not isinstance(val, str) else val
                ok = str(expected) not in haystack
        elif op == "contains":
            if exists:
                haystack = json.dumps(val, ensure_ascii=False) if not isinstance(val, str) else val
                ok = str(expected) in haystack
            else:
                ok = False
        else:
            ok = False

        if not ok:
            findings.append(
                Finding(
                    rule_id=rule["id"],
                    severity=rule["severity"],
                    path=rel,
                    line=None,
                    message=assertion.get("message")
                    or f"JSON 断言失败: {dot_path} {op} {expected!r}（实际值: {val!r}）",
                    hint=rule.get("hint", ""),
                    baselined=rel in baseline,
                )
            )
    return findings


def _run_custom_plugins(
    root: Path, plugins_dir: Path, phase: str
) -> tuple[list[Finding], list[dict[str, str]]]:
    """加载并执行 `tools/rules/*.py` 插件。

    单个插件的加载/执行/返回值异常一律被隔离：记入 `plugin_errors`，不再向调用方抛出，
    以免一个坏插件把整个审查引擎带崩、或让"插件挂了"看起来像"规则违规"。
    """
    findings: list[Finding] = []
    plugin_errors: list[dict[str, str]] = []
    if not plugins_dir.exists() or not plugins_dir.is_dir():
        return findings, plugin_errors
    for py_file in sorted(plugins_dir.glob("*.py")):
        if py_file.name.startswith("_"):
            continue
        name = py_file.name
        try:
            spec = importlib.util.spec_from_file_location(f"arch_rule_{py_file.stem}", py_file)
            if spec is None or spec.loader is None:
                raise ImportError("无法为该插件创建 import spec")
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
        except Exception as exc:  # noqa: BLE001 - 插件异常必须被隔离
            plugin_errors.append(
                {"plugin": name, "stage": "load", "error": f"{type(exc).__name__}: {exc}"}
            )
            continue

        run_fn = getattr(mod, "check", None)
        if not callable(run_fn):
            continue

        try:
            raw_items = run_fn(root, phase) or []
        except Exception as exc:  # noqa: BLE001 - 插件异常必须被隔离
            plugin_errors.append(
                {"plugin": name, "stage": "run", "error": f"{type(exc).__name__}: {exc}"}
            )
            continue

        for index, item in enumerate(raw_items):
            try:
                if isinstance(item, Finding):
                    findings.append(item)
                elif isinstance(item, dict):
                    findings.append(Finding(**item))
                else:
                    raise TypeError(
                        f"第 {index} 项既不是 Finding 也不是 dict，而是 {type(item).__name__}"
                    )
            except Exception as exc:  # noqa: BLE001 - 插件返回值异常必须被隔离
                plugin_errors.append(
                    {
                        "plugin": name,
                        "stage": "result",
                        "error": f"{type(exc).__name__}: {exc}",
                    }
                )
                break
    return findings, plugin_errors


def _phase_matches(rule_phase: str, active_phase: str) -> bool:
    if active_phase == "all" or rule_phase == "all":
        return True
    return rule_phase.lower() == active_phase.lower()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="MTGA Tracker 可扩展架构与文件管理审查引擎")
    parser.add_argument("root", nargs="?", default=".", help="项目根目录（默认当前目录）")
    parser.add_argument("--rules", default="tools/arch_rules.json", help="规则清单 JSON 路径")
    parser.add_argument("--plugins", default="tools/rules", help="自定义 Python 规则插件目录")
    parser.add_argument("--phase", default="all", help="仅运行指定 phase 的规则（默认 all）")
    parser.add_argument("--strict", action="store_true", help="严格模式：P3 警告也返回非零退出码")
    parser.add_argument("--json", dest="as_json", action="store_true", help="以 JSON 格式输出结果")
    args = parser.parse_args(argv)

    root = Path(args.root).resolve()
    rules_path = Path(args.rules)
    if not rules_path.is_absolute():
        candidate = root / rules_path
        rules_path = candidate if candidate.exists() else rules_path.resolve()
    if not rules_path.exists():
        print(f"[arch_guard] 找不到规则清单: {rules_path}", file=sys.stderr)
        return 2

    config = json.loads(rules_path.read_text(encoding="utf-8-sig"))
    ignore_dirs = DEFAULT_IGNORE_DIRS | set(config.get("ignore_dirs") or [])
    all_files = _walk_files(root, ignore_dirs)

    findings: list[Finding] = []
    executed_rules = 0

    for rule in config.get("rules") or []:
        if not rule.get("enabled", True):
            continue
        if not _phase_matches(str(rule.get("phase", "all")), args.phase):
            continue
        executed_rules += 1
        rtype = rule.get("type")
        if rtype == "file_exists":
            findings.extend(_eval_file_exists(root, rule))
        elif rtype == "max_lines":
            findings.extend(_eval_max_lines(all_files, rule))
        elif rtype == "forbid_pattern":
            findings.extend(_eval_forbid_pattern(all_files, rule))
        elif rtype == "import_boundary":
            findings.extend(_eval_import_boundary(all_files, rule))
        elif rtype == "json_assert":
            findings.extend(_eval_json_assert(root, rule))
        else:
            findings.append(
                Finding(
                    rule_id=rule.get("id", "unknown"),
                    severity="P3",
                    path=str(rules_path.name),
                    line=None,
                    message=f"未知规则类型: {rtype}",
                )
            )

    plugins_dir = Path(args.plugins)
    if not plugins_dir.is_absolute():
        plugins_dir = root / plugins_dir
    plugin_findings, plugin_errors = _run_custom_plugins(root, plugins_dir, args.phase)
    findings.extend(plugin_findings)

    active_failures = [
        f
        for f in findings
        if not f.baselined and (f.severity in ("P1", "P2") or (args.strict and f.severity == "P3"))
    ]
    active_warnings = [
        f for f in findings if not f.baselined and f.severity == "P3" and not args.strict
    ]
    baselined_items = [f for f in findings if f.baselined]

    if args.as_json:
        print(
            json.dumps(
                {
                    "root": str(root),
                    "rules_executed": executed_rules,
                    "passed": len(active_failures) == 0 and len(plugin_errors) == 0,
                    "failures": [asdict(f) for f in active_failures],
                    "warnings": [asdict(f) for f in active_warnings],
                    "baselined": [asdict(f) for f in baselined_items],
                    "plugin_errors": plugin_errors,
                },
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        print(
            f"[arch_guard] 已执行 {executed_rules} 条规则 | 违规: {len(active_failures)} | 警告: {len(active_warnings)} | 历史欠账(baseline): {len(baselined_items)} | 插件异常: {len(plugin_errors)}"
        )
        for label, group in (
            ("FAIL", active_failures),
            ("WARN", active_warnings),
            ("DEBT", baselined_items),
        ):
            for f in group:
                loc = f"{f.path}:{f.line}" if f.line else f.path
                print(f"  [{label}][{f.severity}][{f.rule_id}] {loc} -> {f.message}")
                if f.hint and label != "DEBT":
                    print(f"      建议: {f.hint}")
        for err in plugin_errors:
            print(
                f"  [PLUGIN_ERROR] {err['plugin']}（{err['stage']}）-> {err['error']}"
            )

    # 2 = 引擎自身没跑完（插件炸了），与 1 = 规则违规 严格区分
    if plugin_errors:
        return 2
    return 0 if len(active_failures) == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())