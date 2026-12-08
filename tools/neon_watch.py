#!/usr/bin/env python3
"""Neon exchange-branch watcher (zero external dependencies).

Detects new commits on `origin/neon/exchange` since the last handled revision.

Usage:
    python tools/neon_watch.py check     # fetch + report STATUS
    python tools/neon_watch.py advance   # mark current HEAD as handled
    python tools/neon_watch.py status    # show state without fetching

State is stored inside the git dir (`.git/neon_watch_state.json`), so it is
never committed and never shows up in `git status`.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

BRANCH = "origin/neon/exchange"
EXCHANGE_PREFIX = "reviews/phase3/exchange/"


def run(args: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(args, capture_output=True, text=True, check=False)


def git_dir() -> Path:
    result = run(["git", "rev-parse", "--git-dir"])
    if result.returncode != 0:
        raise SystemExit("not a git repository: " + result.stderr.strip())
    return Path(result.stdout.strip()).resolve()


def state_file() -> Path:
    return git_dir() / "neon_watch_state.json"


def load_state() -> dict:
    path = state_file()
    if not path.is_file():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}


def save_state(head: str) -> None:
    state_file().write_text(
        json.dumps({"last_handled": head}, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )


def branch_head() -> str:
    result = run(["git", "rev-parse", BRANCH])
    if result.returncode != 0:
        raise SystemExit("cannot resolve " + BRANCH + ": " + result.stderr.strip())
    return result.stdout.strip()


def fetch() -> None:
    result = run(["git", "fetch", "origin", "neon/exchange"])
    if result.returncode != 0:
        print("FETCH_FAILED")
        print(result.stderr.strip())
        raise SystemExit(2)


def changed_files(previous: str, head: str) -> list[str]:
    result = run(
        ["git", "diff", "--name-status", previous + ".." + head, "--", EXCHANGE_PREFIX]
    )
    if result.returncode != 0:
        result = run(["git", "show", "--name-status", "--format=", head])
    return [line for line in result.stdout.splitlines() if line.strip()]


def cmd_check() -> int:
    fetch()
    head = branch_head()
    previous = load_state().get("last_handled", "")
    if previous == head:
        print(f"STATUS=nochange HEAD={head}")
        return 0
    if not previous:
        print(f"STATUS=new FROM=(none) TO={head}")
    else:
        print(f"STATUS=new FROM={previous} TO={head}")
        ancestry = run(["git", "merge-base", "--is-ancestor", previous, head])
        if ancestry.returncode != 0:
            print("NOTE=branch-rewritten")
    print("COMMITS:")
    log = run(["git", "log", "--oneline", f"{previous}..{head}" if previous else "-10", BRANCH])
    for line in log.stdout.splitlines():
        print("  " + line)
    print("FILES:")
    for line in changed_files(previous, head):
        print("  " + line)
    return 0


def cmd_advance() -> int:
    head = branch_head()
    save_state(head)
    print(f"ADVANCED={head}")
    return 0


def cmd_status() -> int:
    head = branch_head()
    previous = load_state().get("last_handled", "")
    print(f"HEAD={head}")
    print(f"LAST_HANDLED={previous or '(none)'}")
    print("PENDING=" + ("yes" if previous != head else "no"))
    return 0


def main() -> int:
    command = sys.argv[1] if len(sys.argv) > 1 else "check"
    if command == "check":
        return cmd_check()
    if command == "advance":
        return cmd_advance()
    if command == "status":
        return cmd_status()
    print("usage: python tools/neon_watch.py check|advance|status")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
