"""arch_guard plugin: DOC-001 —— 活跃文档中的仓库路径死链检查（Issue #35 PR B）。

Auto-discovered by ``tools/arch_guard.py``（零外部依赖、只读）。

Rules:
- DOC-001-dead-repo-ref (P2/FAIL): ``AGENTS.md`` / ``HANDOFF.md`` / ``README.md``
  中反引号行内代码与 Markdown 链接目标里的仓库内路径必须真实存在。

解析约定（与 Issue #35 Mutual Go 定稿一致）：
- 仅扫描上述三份活跃文档；``docs/adr/``、``docs/archive/``、``reviews/``、
  ``docs/mtga_tracker_spec.md`` 不在扫描范围（ADR/冻结历史/蓝图允许引用规划内容）；
- 跳过围栏代码块（``` / ~~~ 之间），避免示例路径误报；
- 前缀白名单：``src/``、``src-tauri/``、``docs/``、``tools/``、``config/``、``reviews/``；
- 归一化：去 ``./`` 前缀、剥离 ``:123``/``:123-456`` 行号与 ``#anchor`` 片段、
  去尾部标点/右括号/引号；
- 占位/通配（含 ``*``、``<``、``>``、``...``、``…``、空格）直接跳过；
  ``{a,b}`` 单层花括号展开后逐个校验（如 ``src/components/{A,B}.tsx``）；
- 以 ``/`` 结尾的引用要求目录存在，否则文件或目录均可；
- **gitignore 构建产物/依赖目录直接跳过**（``node_modules/``、``src-tauri/target/``、
  ``src-tauri/gen/``、``dist/``、``out/``）——干净 clone / CI 下这些目录不存在，
  但文档（如 AGENTS「不入库」清单）会合法引用它们。
"""

from __future__ import annotations

import re
import tempfile
from pathlib import Path

RULE_ID = "DOC-001-dead-repo-ref"
DOC_FILES = ("AGENTS.md", "HANDOFF.md", "README.md")
PREFIXES = ("src/", "src-tauri/", "docs/", "tools/", "config/", "reviews/")

# 干净 clone / CI 中不存在的 gitignore 产物目录：文档（如「不入库」清单）可合法引用。
IGNORED_PREFIXES = (
    "node_modules/",
    "src-tauri/target/",
    "src-tauri/gen/",
    "dist/",
    "out/",
)

_INLINE_CODE = re.compile(r"`([^`\n]+)`")
_MD_LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
_FENCE = re.compile(r"^\s*(```|~~~)")
_LINE_SUFFIX = re.compile(r":\d+(?:-\d+)?$")
_TRAILING = ".,;:!?。，；：、"


def _expand_braces(token: str) -> list[str]:
    """单层（可递归）展开 ``{a,b}`` 简写。"""
    match = re.search(r"\{([^{}]*)\}", token)
    if not match:
        return [token]
    expanded: list[str] = []
    for part in match.group(1).split(","):
        expanded.extend(
            _expand_braces(
                token[: match.start()] + part.strip() + token[match.end() :]
            )
        )
    return expanded


def normalize_ref(raw: str) -> str | None:
    """把候选引用归一化为仓库相对路径；非仓库内引用/占位符返回 None。"""
    token = raw.strip().strip("`'\"")
    if not token:
        return None
    if token.startswith("./"):
        token = token[2:]
    # Markdown 链接可能带 #anchor（如 docs/x.md#section），先剥离片段。
    token = token.split("#", 1)[0]
    token = _LINE_SUFFIX.sub("", token)
    token = token.rstrip(_TRAILING)
    if not token.startswith(PREFIXES):
        return None
    if any(ch in token for ch in "*<>…") or "..." in token or " " in token:
        return None
    return token


def _refs_in_line(line: str) -> list[str]:
    refs = [match.group(1) for match in _INLINE_CODE.finditer(line)]
    for match in _MD_LINK.finditer(line):
        target = match.group(1)
        if target.startswith(("http://", "https://", "mailto:", "#")):
            continue
        refs.append(target)
    return refs


def check(root: Path, phase: str) -> list[dict]:
    """arch_guard 插件契约入口。"""
    findings: list[dict] = []
    for doc_name in DOC_FILES:
        doc_path = root / doc_name
        if not doc_path.is_file():
            continue
        in_fence = False
        for lineno, line in enumerate(
            doc_path.read_text(encoding="utf-8", errors="ignore").splitlines(),
            start=1,
        ):
            if _FENCE.match(line):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            for raw in _refs_in_line(line):
                base = normalize_ref(raw)
                if base is None:
                    continue
                for candidate in _expand_braces(base):
                    if candidate.startswith(IGNORED_PREFIXES):
                        continue
                    target = root / candidate
                    exists = target.is_dir() if candidate.endswith("/") else target.exists()
                    if exists:
                        continue
                    findings.append(
                        {
                            "rule_id": RULE_ID,
                            "severity": "P2",
                            "path": doc_name,
                            "line": lineno,
                            "message": f"活跃文档引用了不存在的仓库路径 `{candidate}`",
                            "hint": "改为真实路径；规划中的路径请用通配符/模板（如 `src/components/{A,B}.tsx`）表示。",
                        }
                    )
    return findings


def _self_test() -> None:
    """零依赖内嵌自测：python tools/rules/doc_refs_guard.py"""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "docs").mkdir()
        (root / "docs" / "adr").mkdir()
        (root / "docs" / "adr" / "ADR-001.md").write_text("# adr", encoding="utf-8")
        (root / "src").mkdir()
        (root / "src" / "a.tsx").write_text("", encoding="utf-8")
        (root / "tools").mkdir()

        doc = root / "AGENTS.md"
        doc.write_text(
            "\n".join(
                [
                    "# doc",
                    "正常：`src/a.tsx` 与 [ADR](docs/adr/ADR-001.md)。",
                    "行号后缀：`src/a.tsx:12`；锚点：[spec](docs/adr/ADR-001.md#sec)。",
                    "花括号：`src/{a.tsx,b.tsx}`（b 缺失应报 1 条）。",
                    "通配跳过：`src/**/*.ts`、`docs/<phase>/x.md`、`src/...`。",
                    "```",
                    "代码块内不检查：`src/does-not-exist.ts`",
                    "```",
                ]
            ),
            encoding="utf-8",
        )
        findings = check(root, "all")
        assert len(findings) == 1, findings
        assert findings[0]["rule_id"] == RULE_ID
        assert findings[0]["severity"] == "P2"
        assert "src/b.tsx" in findings[0]["message"], findings[0]
        assert (root / "README.md").exists() is False  # 缺失文档不报错

        doc.write_text("坏链：`src/missing.ts`\n", encoding="utf-8")
        findings = check(root, "all")
        assert len(findings) == 1 and "src/missing.ts" in findings[0]["message"], findings

        # 目录引用：结尾 / 要求是目录
        (root / "config").mkdir()
        doc.write_text("目录：`config/` 与 `src/a.tsx/`（后者是文件却按目录写，应报错）\n", encoding="utf-8")
        findings = check(root, "all")
        assert len(findings) == 1 and "src/a.tsx/" in findings[0]["message"], findings

        # 干净 clone：gitignore 构建产物路径即使不存在也不报（如 AGENTS「不入库」清单）
        doc.write_text(
            "不入库：`node_modules/`、`src-tauri/target/`、`src-tauri/gen/`、`dist/`、`out/`\n",
            encoding="utf-8",
        )
        findings = check(root, "all")
        assert findings == [], findings

    print("[doc_refs_guard] self-test passed")


if __name__ == "__main__":
    _self_test()
