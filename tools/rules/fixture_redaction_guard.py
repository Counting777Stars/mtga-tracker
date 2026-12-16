"""arch_guard 插件：REDACT-001 —— 公开测试 fixture 脱敏静态扫描（Issue #84）。

自动被 ``tools/arch_guard.py`` 发现（``tools/rules/*.py``），零第三方依赖、只读。

背景：公开仓库禁止出现原始 ``Player.log``、本机路径、token、真实 UUID/邮箱/账号。
本插件对已入库的测试 fixture 做静态扫描，命中即 **P1 FAIL**：

- 扫描 ``src-tauri/tests/fixtures/**`` 下的 ``.log`` / ``.json`` / ``.txt``；
- 类别：Windows 盘符路径、邮箱、GitHub token（``ghp_``/``gho_`` 等与 ``github_pat_``）、
  非合成 UUID（仅放行 ``00000000-`` 前缀的确定性占位 UUID）；
- **只报文件 + 违规类别 + 计数，绝不打印命中的原文**，避免守卫自身把敏感内容带进日志；
- 自测：``python tools/rules/fixture_redaction_guard.py``（临时目录，不触碰真实 fixture）。
"""

from __future__ import annotations

import json
import re
import tempfile
from pathlib import Path

RULE_ID = "REDACT-001-fixture-redaction"
SEVERITY = "P1"
FIXTURES_DIR = "src-tauri/tests/fixtures"
SUFFIXES = {".log", ".json", ".txt"}

_WIN_PATH = re.compile(r"[A-Za-z]:\\[^\s\"',}\]]+")
_EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
_TOKEN = re.compile(
    r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b"
)
_UUID = re.compile(
    r"(?<![0-9A-Fa-f-])[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}"
    r"-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}(?![0-9A-Fa-f-])"
)
_SYNTHETIC_UUID = re.compile(r"0{8}-", re.IGNORECASE)

# (key, 类别文案, 正则, 放行判定)
_CATEGORIES = (
    ("windows-path", "Windows 本地路径", _WIN_PATH, None),
    ("email", "邮箱地址", _EMAIL, None),
    ("token", "GitHub token / PAT", _TOKEN, None),
    ("uuid", "非合成占位 UUID", _UUID, lambda value: bool(_SYNTHETIC_UUID.match(value))),
)


def _scan_file(path: Path, root: Path) -> list[dict]:
    try:
        text = path.read_text(encoding="utf-8", errors="ignore")
    except OSError:
        return []
    rel = path.relative_to(root).as_posix()
    findings: list[dict] = []
    for _key, label, pattern, allow in _CATEGORIES:
        count = 0
        first_line: int | None = None
        for lineno, line in enumerate(text.splitlines(), start=1):
            for match in pattern.finditer(line):
                if allow is not None and allow(match.group(0)):
                    continue
                count += 1
                if first_line is None:
                    first_line = lineno
        if not count:
            continue
        findings.append(
            {
                "rule_id": RULE_ID,
                "severity": SEVERITY,
                "path": rel,
                "line": first_line,
                "message": f"公开测试 fixture 含疑似敏感内容：{label}（{count} 处）",
                "hint": (
                    "提交前脱敏为确定性占位值（真实 UUID 仅允许 00000000- 前缀的合成 UUID）；"
                    "本守卫只报类别与计数，不打印原文。"
                ),
            }
        )
    return findings


def check(root: Path, phase: str) -> list[dict]:
    """arch_guard 插件契约入口。"""
    base = Path(root) / FIXTURES_DIR
    if not base.is_dir():
        return []
    findings: list[dict] = []
    for path in sorted(base.rglob("*")):
        if not path.is_file() or path.suffix.lower() not in SUFFIXES:
            continue
        findings.extend(_scan_file(path, Path(root)))
    return findings


def _self_test() -> None:
    """零依赖内嵌自测：python tools/rules/fixture_redaction_guard.py"""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        fixtures = root / FIXTURES_DIR
        fixtures.mkdir(parents=True)
        (fixtures / "clean.log").write_text(
            '"sessionId":"00000000-0000-4000-8000-000000000000",'
            '"playerName":"TestPlayer","id":"REDACTED_ID"',
            encoding="utf-8",
        )
        assert check(root, "all") == [], "合成占位 UUID 必须放行"

        (fixtures / "bad.log").write_text(
            "\n".join(
                [
                    r'{"path":"C:\Users\Alice\Player.log"}',
                    '"email":"alice@example.com"',
                    '"token":"ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"',
                    '"matchId":"123e4567-e89b-12d3-a456-426614174000"',
                ]
            ),
            encoding="utf-8",
        )
        findings = check(root, "all")
        assert len(findings) == 4, findings
        assert all(item["rule_id"] == RULE_ID for item in findings), findings
        assert all(item["severity"] == "P1" for item in findings), findings
        messages = " ".join(item["message"] for item in findings)
        assert "Windows 本地路径" in messages, messages
        assert "邮箱" in messages, messages
        assert "token" in messages, messages
        assert "UUID" in messages, messages
        # 守卫输出不得包含任何命中原文
        combined = json.dumps(findings, ensure_ascii=False)
        for secret in ("Alice", "alice@example.com", "ghp_", "123e4567-e89b"):
            assert secret not in combined, f"守卫输出泄露原文: {secret}"

        assert check(root / "missing", "all") == []

    print("[fixture_redaction_guard] self-test passed")


if __name__ == "__main__":
    _self_test()
