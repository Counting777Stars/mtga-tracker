#!/usr/bin/env python3
"""构建产物字体合规断言（Issue #39 / Neon 定稿）。

- `dist/assets` 必须存在（先 `pnpm run build`）；
- 禁止 `mplantin*`（WotC 卡面字体，AGENTS 红线 2）；
- Mana 图标字体只允许 `woff2 + woff`（禁止 eot/svg/ttf 冗余格式）；
- 字体总量预算 1 MiB（可随实际资源调整，但不得回退到整包 3.5MB）。

退出码：0 通过，1 违规，2 运行环境问题（dist 不存在）。
"""

from __future__ import annotations

import sys
from pathlib import Path

FONT_EXTS = {".woff2", ".woff", ".ttf", ".eot", ".svg", ".otf"}
MANA_ALLOWED_EXTS = {".woff2", ".woff"}
FONT_BUDGET_BYTES = 1024 * 1024  # 1 MiB


def main(argv: list[str]) -> int:
    root = Path(argv[1] if len(argv) > 1 else ".").resolve()
    assets = root / "dist" / "assets"
    if not assets.is_dir():
        print(
            f"[check_dist_assets] 找不到 {assets}；请先运行 `pnpm run build` 再检查。",
            file=sys.stderr,
        )
        return 2

    failures: list[str] = []
    fonts = [
        path for path in assets.iterdir() if path.is_file() and path.suffix.lower() in FONT_EXTS
    ]
    total = 0
    for path in sorted(fonts):
        name = path.name.lower()
        total += path.stat().st_size
        if name.startswith("mplantin"):
            failures.append(f"发现 WotC 版权字体 {path.name}（红线 2：不得随包分发）")
        elif name.startswith("mana-") or name.startswith("mana."):
            if path.suffix.lower() not in MANA_ALLOWED_EXTS:
                failures.append(
                    f"Mana 字体格式未裁剪：{path.name}（只允许 woff2/woff）"
                )

    if total > FONT_BUDGET_BYTES:
        failures.append(
            f"字体总量 {total} B 超过预算 {FONT_BUDGET_BYTES} B（请检查字体裁剪是否生效）"
        )

    if failures:
        print("[check_dist_assets] FAIL", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        return 1

    print(
        f"[check_dist_assets] OK · {len(fonts)} 个字体文件 · {total} B "
        f"(预算 {FONT_BUDGET_BYTES} B)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
