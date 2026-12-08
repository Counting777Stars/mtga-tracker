#!/usr/bin/env python3
"""Phase 3f automated self-debug & regression verification script for DSH.

Drop into: tools/debug_phase3f_verify.py
Usage:     python tools/debug_phase3f_verify.py .

Zero external dependencies (Python 3.10+ stdlib only).
Checks F1-F5 code invariants + arch_guard so DSH can self-verify red -> green.
"""

from __future__ import annotations

import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path


@dataclass
class CheckResult:
    check_id: str
    title: str
    passed: bool
    detail: str


def _read(path: Path) -> str:
    if not path.is_file():
        return ""
    return path.read_text(encoding="utf-8", errors="ignore")


def _strip_rust_line_comments(text: str) -> str:
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("//"))


def check_f1_hdt_draw_effect(root: Path) -> CheckResult:
    card_bar = _read(root / "src" / "components" / "card" / "CardBar.tsx")
    has_minus_badge = "changeDelta" in card_bar and (
        "`+${changeDelta}`" in card_bar or "`${changeDelta}`" in card_bar
    )
    if not has_minus_badge:
        return CheckResult("F1", "移除 -1 文字徽标并改为 HDT/火石柔和闪光", True, "CardBar.tsx 已移除生硬的 -1/+1 文字徽标")
    return CheckResult("F1", "移除 -1 文字徽标并改为 HDT/火石柔和闪光", False, "CardBar.tsx 仍残留 changeDelta (-1/+1) 文字徽标")


def check_f2_image_hydration(root: Path) -> CheckResult:
    match_cmd = _strip_rust_line_comments(_read(root / "src-tauri" / "src" / "commands" / "match_cmd.rs"))
    has_or_bug = bool(
        re.search(r"front_img_path\.is_some\(\)\s*\|\|\s*images\.art_crop_path\.is_some\(\)", match_cmd)
    )
    has_and_fix = bool(
        re.search(r"front_img_path\.is_some\(\)\s*&&\s*images\.art_crop_path\.is_some\(\)", match_cmd)
    )
    overlay_app = _read(root / "src" / "windows" / "OverlayApp.tsx")
    collects_gy = "playerGraveyard" in overlay_app
    reasons = []
    if has_or_bug or not has_and_fix:
        reasons.append("match_cmd.rs 仍使用 front_img_path || art_crop_path（应改为 && 同时要求两张图齐全）")
    if not collects_gy:
        reasons.append("OverlayApp.tsx 的 ensureCards 未收集 playerGraveyard 卡牌 ID")
    if not reasons:
        return CheckResult("F2", "卡图水合 && 校验 + 坟场 ID 收集", True, "match_cmd.rs 已改为 && 且前端补全收集坟场卡牌")
    return CheckResult("F2", "卡图水合 && 校验 + 坟场 ID 收集", False, "；".join(reasons))


def check_f3_external_hover_gate(root: Path) -> CheckResult:
    poll_loop = _strip_rust_line_comments(_read(root / "src-tauri" / "src" / "overlay" / "poll_loop.rs"))
    cursor_index = poll_loop.find("CursorPosEvent")
    # fix(lead review): negative slice would read the file tail when the first
    # occurrence appears within the first 220 chars; clamp to 0.
    cursor_block = poll_loop[max(0, cursor_index - 220) :] if cursor_index != -1 else ""
    has_gate = bool(
        re.search(r"(?:allow_hover|can_hover|hover_visible|cursor_visible|VisibleFocused)", cursor_block)
        and not re.search(r"CursorPosEvent\s*\{\s*x:\s*rel_x,\s*y:\s*rel_y,\s*visible,\s*\}", cursor_block)
    )
    if has_gate:
        return CheckResult("F3", "MTGA 外部禁止推送 hover 光标（消除外部闪卡图）", True, "poll_loop.rs 已对 CursorPosEvent.visible 增加前台焦点门控")
    return CheckResult("F3", "MTGA 外部禁止推送 hover 光标（消除外部闪卡图）", False, "poll_loop.rs 仍在直接透传裸 visible 给 CursorPosEvent，未门控 MTGA 前台焦点")


def check_f4_hotzone_height_and_opponent_deck(root: Path) -> CheckResult:
    manager = _strip_rust_line_comments(_read(root / "src-tauri" / "src" / "overlay" / "manager.rs"))
    opponent_panel = _read(root / "src" / "components" / "overlay" / "OpponentPanel.tsx")

    reasons = []
    flat_96 = bool(re.search(r"r\.height\s*>\s*MAX_HOTZONE_HEIGHT", manager)) and not bool(
        re.search(r"scroll|narrow|32\.0|24\.0|1400\.0|1200\.0", manager.lower())
    )
    if flat_96:
        reasons.append("manager.rs::sanitize_hotzones 仍用固定 MAX_HOTZONE_HEIGHT=96 拒收垂直滚动条热区（连坐吞掉己方坟场热区）")
    if "ZoneSection" in opponent_panel:
        reasons.append("OpponentPanel.tsx 仍保留敌方坟场/放逐 ZoneSection（应移除并统一合并为对方牌库）")

    if not reasons:
        return CheckResult("F4", "热区滚动条放行（修己方坟场）+ 精简对方牌库", True, "滚动条热区上限已修正且 OpponentPanel 已移除敌方坟场/放逐")
    return CheckResult("F4", "热区滚动条放行（修己方坟场）+ 精简对方牌库", False, "；".join(reasons))


def check_f5_remove_waiting_bar(root: Path) -> CheckResult:
    overlay_app = _read(root / "src" / "windows" / "OverlayApp.tsx")
    renders_waiting = "<WaitingStatusBar" in overlay_app
    if not renders_waiting:
        return CheckResult("F5", "取消显示「等待对局开始」悬浮栏", True, "OverlayApp.tsx 已移除 WaitingStatusBar 渲染")
    return CheckResult("F5", "取消显示「等待对局开始」悬浮栏", False, "OverlayApp.tsx 仍在渲染 <WaitingStatusBar")


def check_arch_guard(root: Path) -> CheckResult:
    proc = subprocess.run(
        [sys.executable, str(root / "tools" / "arch_guard.py"), str(root)],
        capture_output=True,
        text=True,
        check=False,
    )
    first_line = (proc.stdout.strip().splitlines() or ["无输出"])[0]
    if proc.returncode == 0:
        return CheckResult("GUARD", "arch_guard 架构与插件门禁", True, first_line)
    return CheckResult("GUARD", "arch_guard 架构与插件门禁", False, f"exit={proc.returncode} | {first_line}")


def main() -> int:
    root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path.cwd().resolve()
    checks = [
        check_f1_hdt_draw_effect(root),
        check_f2_image_hydration(root),
        check_f3_external_hover_gate(root),
        check_f4_hotzone_height_and_opponent_deck(root),
        check_f5_remove_waiting_bar(root),
        check_arch_guard(root),
    ]
    passed = sum(1 for c in checks if c.passed)
    print(f"=== Phase 3f Automated Self-Debug Verify ({passed}/{len(checks)} PASSED) ===")
    for item in checks:
        status = "PASS" if item.passed else "FAIL"
        print(f"[{status}] {item.check_id:5s} | {item.title}")
        print(f"        -> {item.detail}")
    return 0 if passed == len(checks) else 1


if __name__ == "__main__":
    raise SystemExit(main())