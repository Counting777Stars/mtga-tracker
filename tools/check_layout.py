#!/usr/bin/env python3
"""项目目录体检 —— 只读，绝不修改任何文件。

用法:
    python tools/check_layout.py [项目根] [--strict]

退出码:
    0  通过（可能有警告）
    1  有错误；--strict 下警告也算错误

规则来自项目根的 layout.json；文件不存在时用内置默认值。
"""

import argparse
import json
import os
import re
import shutil
import stat
import sys
from datetime import datetime
from pathlib import Path

IGNORE_DIRS = {
    ".git", "node_modules", "__pycache__", ".gradle", ".kotlin", ".idea",
    "build", "dist", ".venv", "venv", ".pytest_cache", ".mypy_cache",
}

DEFAULTS = {
    "root_allow": [
        "README.md", "AGENTS.md", ".gitignore", "layout.json",
        "docs", "src", "refs", "out", "_scratch", "tools", "_inbox", "_junk",
    ],
    "exempt": [],       # 路径前缀；跳过全部内容检查（第三方代码、冻结的历史结构）
    "out_dirs": ["out", "_scratch"],
    "debt": [],         # 已知欠账，只提示不计失败
    "baseline": [],     # 已知且认账的具体路径；命中就降级为欠账，不判失败
}

# 明确是版本残留
HARD_VERSION = re.compile(
    r"(_v\d+$|[-_]v\d+$|_final\d*$|_最终\d*$|_new$|_old$|_old\d*$"
    r"|_bak\d*$|_备份\d*$|[-_]copy\d*$|副本\d*$|\(\d+\)$)",
    re.IGNORECASE,
)
# 可疑：字母紧接数字结尾，如 pages2.py / build16.py
SOFT_VERSION = re.compile(r"[A-Za-z]\d+$")
# 只对这些人类亲手命名的类型查 SOFT_VERSION；图片/构建产物是机器命名的，查了全是噪音
NAME_CHECK_EXT = {
    ".py", ".ps1", ".psm1", ".sh", ".md", ".kt", ".java", ".js", ".ts",
    ".tsx", ".vue", ".json", ".csv", ".html", ".pptx", ".docx", ".xlsx",
}
# 含长数字串的（时间戳、哈希）不参与命名检查
HASHY = re.compile(r"\d{10,}")
JUNK_NAME = re.compile(r"^(~\$|\.~|~)", re.IGNORECASE)
JUNK_EXT = {".tmp", ".err", ".log", ".swp", ".bak", ".orig"}


def load_config(root: Path) -> dict:
    cfg = dict(DEFAULTS)
    path = root / "layout.json"
    if path.exists():
        try:
            # utf-8-sig：记事本存过的 json 带 BOM，纯 utf-8 会解析失败
            user = json.loads(path.read_text(encoding="utf-8-sig"))
        except json.JSONDecodeError as exc:
            print(f"layout.json 解析失败，改用默认规则: {exc}")
            return cfg
        for key in cfg:
            if key in user:
                cfg[key] = user[key]
    return cfg


def relative_parts(path: Path, root: Path):
    return path.relative_to(root).as_posix()


def is_exempt(rel: str, exempt) -> bool:
    return any(rel == e or rel.startswith(e + "/") for e in exempt)


def is_link_dir(path: Path) -> bool:
    """junction / 符号链接目录：看着像副本，其实是通往别处的指针，必须剪掉。"""
    if path.is_symlink():
        return True
    try:
        return bool(os.lstat(path).st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
    except (AttributeError, OSError):
        return False


def walk(root: Path, exempt=()):
    """手写遍历：能剪枝，rglob 做不到。"""
    stack = [root]
    while stack:
        current = stack.pop()
        try:
            entries = list(os.scandir(current))
        except OSError:
            continue
        for entry in entries:
            path = Path(entry.path)
            rel = relative_parts(path, root)
            if entry.is_dir(follow_symlinks=False):
                if entry.name in IGNORE_DIRS or is_link_dir(path):
                    continue
                if is_exempt(rel, exempt):
                    continue
                stack.append(path)
                yield path
            else:
                yield path


def check_entries(root: Path, cfg: dict, errors: list, warnings: list, notes: list):
    """每个条目只给一条最具体的判定，不重复报告。"""
    allow = set(cfg["root_allow"])
    baseline = set(cfg.get("baseline", []))

    def report(rel: str, msg: str):
        """baseline 里的路径降级为「已知欠账」，仍然每次打印，但不判失败。"""
        if rel in baseline:
            notes.append(f"{rel}  —— {msg}")
        else:
            errors.append(msg)

    for path in walk(root, cfg["exempt"]):
        rel = relative_parts(path, root)
        if is_exempt(rel, cfg["exempt"]):
            continue
        if rel == JUNK_BIN or rel.startswith(JUNK_BIN + "/"):
            continue                      # 垃圾箱里的东西不再重报
        at_root = path.parent == root
        suffix = path.suffix.lower()

        if path.is_dir():
            # 目录名不查版本号：mipmap-anydpi-v26、values-v21 这类工具链限定符会误报。
            # 多余目录交给 root_allow 白名单处理，比正则可靠。
            if at_root and path.name not in allow:
                report(rel, f"根目录多余目录: {path.name}  （应在 src/ docs/ refs/ out/ _scratch/ 之一）")
            continue

        if JUNK_NAME.search(path.name) or suffix in JUNK_EXT:
            report(rel, f"垃圾文件: {rel}  （临时/锁/日志，删掉或进 out/）")
        elif HARD_VERSION.search(path.stem):
            report(rel, f"文件名当版本号: {rel}  （改就改，历史归 git）")
        elif at_root and path.name not in allow:
            report(rel, f"根目录多余文件: {path.name}  （应在 src/ docs/ refs/ out/ _scratch/ 之一）")
        elif (suffix in NAME_CHECK_EXT
              and not HASHY.search(path.stem)
              and SOFT_VERSION.search(path.stem)):
            if rel in baseline:
                notes.append(f"{rel}  —— 疑似编号命名（已知欠账）")
            else:
                warnings.append(f"疑似编号命名: {rel}  （能说清含义就改名，如 16→widescreen）")


def check_docs(root: Path, cfg: dict, errors: list, warnings: list):
    docs = root / "docs"
    if not docs.is_dir():
        warnings.append("缺少 docs/ —— 长期保留的 md 没有归宿")
        return
    for md in docs.rglob("*.md"):
        if is_exempt(relative_parts(md, root), cfg["exempt"]):
            continue
        head = md.read_text(encoding="utf-8-sig", errors="replace").lstrip()
        if not head.startswith("# "):
            errors.append(f"docs 下的 md 缺一级标题: {relative_parts(md, root)}")


def check_gitignore(root: Path, cfg: dict, errors: list, warnings: list):
    ignore = root / ".gitignore"
    text = ignore.read_text(encoding="utf-8", errors="replace") if ignore.exists() else ""
    lines = {ln.strip().strip("/") for ln in text.splitlines()}
    for d in cfg["out_dirs"]:
        if not (root / d).is_dir():
            continue
        if d not in lines:
            errors.append(f"{d}/ 没进 .gitignore —— 产物会被提交进仓库")
    if not (root / ".git").exists():
        warnings.append("未初始化 git —— 文件名版本号问题的正解是 git 历史")


def check_debt(cfg: dict, notes: list):
    for item in cfg["debt"]:
        notes.append(str(item))


# ==================== 自动收纳：唯一的写操作 ====================

CONTAINER = "_inbox"   # 不认识的根目录散文件先扔这
JUNK_BIN = "_junk"     # 确定无用的（Office 锁文件）


def plan_containment(root: Path, cfg: dict):
    """只挑机械上能确定的两类，任何语义归类都不做。

    1. 根目录白名单外的**文件**  -> _inbox/   不认识，但可能是你要的东西
    2. 任意位置的 ~$ 锁文件       -> _junk/    Office 崩溃残留

    白名单外的**目录**一律不动 —— 判断「这堆东西还有没有用」不能自动化。
    """
    allow = set(cfg["root_allow"]) | {CONTAINER, JUNK_BIN}
    plan, seen = [], set()
    for entry in sorted(root.iterdir(), key=lambda p: p.name.lower()):
        if entry.name in IGNORE_DIRS or entry.name in allow:
            continue
        if entry.is_dir() or entry.name.startswith("~$"):
            continue                      # 目录要人判断；~$ 交给下面的垃圾规则
        plan.append((entry, CONTAINER, "根目录散文件，不认识"))
        seen.add(entry)
    for path in walk(root, cfg["exempt"]):
        if path.is_file() and path.name.startswith("~$") and path not in seen:
            plan.append((path, JUNK_BIN, "Office 锁文件"))
            seen.add(path)
    return plan


def apply_plan(root: Path, plan, dry_run: bool) -> int:
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    for src, box, reason in plan:
        dst = root / box / src.name
        if dst.exists():
            dst = root / box / f"{src.stem}_{stamp}{src.suffix}"
        tag = "[预演]" if dry_run else "  [移动]"
        print(f"{tag} {src.relative_to(root).as_posix()}  ->  {box}/{dst.name}    （{reason}）")
        if not dry_run:
            dst.parent.mkdir(exist_ok=True)
            try:
                shutil.move(str(src), str(dst))
            except OSError as exc:                       # 单个失败不拖垮整批
                print(f"       !! 失败: {exc}")
    return len(plan)


def main() -> int:
    parser = argparse.ArgumentParser(description="项目目录体检（只读）")
    parser.add_argument("root", nargs="?", default=".", help="项目根目录")
    parser.add_argument("--strict", action="store_true", help="警告也算失败")
    parser.add_argument("--all", action="store_true", help="不截断输出")
    parser.add_argument("--fix", action="store_true",
                        help="收纳根目录散文件到 _inbox/（默认只预演）")
    parser.add_argument("--yes", action="store_true",
                        help="配合 --fix：真的执行，不是预演")
    args = parser.parse_args()

    root = Path(args.root).resolve()
    if not root.is_dir():
        print(f"不是目录: {root}")
        return 1

    cfg = load_config(root)
    errors, warnings, notes = [], [], []

    check_entries(root, cfg, errors, warnings, notes)
    check_docs(root, cfg, errors, warnings)
    check_gitignore(root, cfg, errors, warnings)
    check_debt(cfg, notes)

    print(f"项目: {root.name}")
    print(f"错误 {len(errors)} / 警告 {len(warnings)} / 已知欠账 {len(notes)}")
    cap = None if args.all else 40
    for item in errors[:cap]:
        print(f"  ✗ {item}")
    if cap and len(errors) > cap:
        print(f"  ...（还有 {len(errors) - cap} 条错误，加 --all 看全部）")
    for item in warnings[:cap]:
        print(f"  ! {item}")
    if cap and len(warnings) > cap:
        print(f"  ...（还有 {len(warnings) - cap} 条警告，加 --all 看全部）")
    if notes:
        print("  · 已知欠账（本次不计失败，但别忘）:")
        for item in notes:
            print(f"      - {item}")

    if args.fix:
        plan = plan_containment(root, cfg)
        print()
        if not plan:
            print("自动收纳：没有需要收纳的东西。")
        elif args.yes:
            print("自动收纳 · 执行：")
            apply_plan(root, plan, dry_run=False)
            print("  收纳完请重跑一次本脚本，确认根目录已干净。")
        else:
            print("自动收纳 · 预演（加 --yes 才真动）：")
            apply_plan(root, plan, dry_run=True)
            print("  以上只是预演，文件没有被移动。")

    if errors or (args.strict and warnings):
        return 1
    print("通过。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
