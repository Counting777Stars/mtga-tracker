#!/usr/bin/env python3
"""Phase 3e automated self-debug & regression verification script for DSH.

Drop into: tools/debug_phase3e_verify.py
Usage:     python tools/debug_phase3e_verify.py .

Zero external dependencies (Python 3.10+ stdlib only).
Checks R1-R5 code invariants (comment-safe) and runs tools/arch_guard.py.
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


def _strip_css_comments(text: str) -> str:
    return re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)


def _strip_rust_line_comments(text: str) -> str:
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("//"))


def _extract_rust_fn(text: str, fn_name: str) -> str:
    m = re.search(rf"^\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+{re.escape(fn_name)}\b", text, re.MULTILINE)
    if not m:
        return ""
    brace = text.find("{", m.end())
    if brace == -1:
        return ""
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[m.start() : i + 1]
    return text[m.start() :]


def check_r1_draw_feedback(root: Path) -> CheckResult:
    card_bar = _read(root / "src" / "components" / "card" / "CardBar.tsx")
    globals_css = _strip_css_comments(_read(root / "src" / "styles" / "globals.css"))
    has_state_timer = "setTimeout" in card_bar and ("useState" in card_bar or "useEffect" in card_bar)
    blanket_reduced_motion = bool(
        re.search(
            r"@media\s*\(\s*prefers-reduced-motion\s*:\s*reduce\s*\)[^{]*\{[^{]*\*[^{]*\{[^}]*animation-duration\s*:\s*0\.01ms",
            globals_css,
            re.DOTALL,
        )
    )
    if has_state_timer and not blanket_reduced_motion:
        return CheckResult("R1", "抽牌变化状态高亮 + reduced-motion 安全", True, "CardBar 已具备状态定时高亮，且 globals.css 未全局清零动画")
    reasons = []
    if not has_state_timer:
        reasons.append("CardBar.tsx 缺少状态驱动定时高亮（setTimeout + state）")
    if blanket_reduced_motion:
        reasons.append("globals.css 的 prefers-reduced-motion 仍在全局把 * 的 animation-duration 压到 0.01ms")
    return CheckResult("R1", "抽牌变化状态高亮 + reduced-motion 安全", False, "；".join(reasons))


def check_r2_no_hide_on_exit_edit(root: Path) -> CheckResult:
    manager = _read(root / "src-tauri" / "src" / "overlay" / "manager.rs")
    body = _strip_rust_line_comments(_extract_rust_fn(manager, "apply_edit_mode_and_notify"))
    if not body:
        return CheckResult("R2", "退出编辑态不自动隐藏 overlay", False, "未找到 apply_edit_mode_and_notify")
    has_hide = bool(re.search(r"\b(?:hide_overlay_and_reset|overlay\.hide)\s*\(", body))
    if not has_hide:
        return CheckResult("R2", "退出编辑态不自动隐藏 overlay", True, "apply_edit_mode_and_notify 不再包含主动隐藏调用")
    return CheckResult("R2", "退出编辑态不自动隐藏 overlay", False, "apply_edit_mode_and_notify 中仍存在 hide_overlay_and_reset / overlay.hide()")


def check_r3_hover_preview_measure(root: Path) -> CheckResult:
    preview = _read(root / "src" / "components" / "card" / "CardHoverPreview.tsx")
    has_hardcoded = bool(re.search(r"const\s+estimatedHeight\s*=\s*card\.isDfc\s*\?\s*372\s*:\s*418", preview))
    has_measure = ("useLayoutEffect" in preview or "ResizeObserver" in preview) and (
        "getBoundingClientRect" in preview or "offsetHeight" in preview
    )
    if not has_hardcoded and has_measure:
        return CheckResult("R3", "悬停卡图预览实测高度钳制", True, "已移除固定 estimatedHeight 并接入 DOM 实测高度")
    reasons = []
    if has_hardcoded:
        reasons.append("仍在使用固定 estimatedHeight = card.isDfc ? 372 : 418")
    if not has_measure:
        reasons.append("未检测到 useLayoutEffect/ResizeObserver + 高度实测逻辑")
    return CheckResult("R3", "悬停卡图预览实测高度钳制", False, "；".join(reasons))


def check_r4_hotzone_component(root: Path) -> CheckResult:
    hotzone = _read(root / "src" / "components" / "overlay" / "Hotzone.tsx")
    zone_section = _read(root / "src" / "components" / "overlay" / "ZoneSection.tsx")
    player_deck = _read(root / "src" / "components" / "overlay" / "PlayerDeckPanel.tsx")

    reasons = []
    if not hotzone:
        reasons.append("缺少统一组件 src/components/overlay/Hotzone.tsx")
    else:
        if "pointer-events-auto" not in hotzone:
            reasons.append("Hotzone.tsx 未内置 pointer-events-auto")
        if "useCallback" not in hotzone and "ref={" not in hotzone:
            reasons.append("Hotzone.tsx 未检测到 callback ref 挂载管理")
    if "<Hotzone" not in zone_section:
        reasons.append("ZoneSection.tsx 未使用 <Hotzone>")
    if "<Hotzone" not in player_deck:
        reasons.append("PlayerDeckPanel.tsx 未使用 <Hotzone>")

    if not reasons:
        return CheckResult("R4", "统一 <Hotzone> 封装（晚挂载 + 坐标重同步）", True, "Hotzone.tsx、ZoneSection、PlayerDeckPanel 均已统一接入")
    return CheckResult("R4", "统一 <Hotzone> 封装（晚挂载 + 坐标重同步）", False, "；".join(reasons))


def check_r5_no_flicker_click_through(root: Path) -> CheckResult:
    win32 = _read(root / "src-tauri" / "src" / "overlay" / "win32.rs")
    poll_loop = _read(root / "src-tauri" / "src" / "overlay" / "poll_loop.rs")
    set_ct_body = _strip_rust_line_comments(_extract_rust_fn(win32, "set_click_through"))

    reasons = []
    if not set_ct_body:
        reasons.append("未找到 win32.rs::set_click_through")
    else:
        if "SWP_FRAMECHANGED" in set_ct_body:
            reasons.append("win32.rs::set_click_through 仍调用 SWP_FRAMECHANGED（闪烁主因）")
    has_hysteresis = any(
        kw in poll_loop.lower() or kw in _read(root / "src-tauri" / "src" / "overlay" / "manager.rs").lower()
        for kw in ("hysteresis", "debounce", "margin", "pad", "grace")
    )
    if not has_hysteresis:
        reasons.append("poll_loop.rs / manager.rs 未检测到热区退出滞回或去抖逻辑")

    if not reasons:
        return CheckResult("R5", "热区穿透无 SWP_FRAMECHANGED + 滞回防抖", True, "已移除 SWP_FRAMECHANGED 且已接入热区滞回/去抖")
    return CheckResult("R5", "热区穿透无 SWP_FRAMECHANGED + 滞回防抖", False, "；".join(reasons))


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
        check_r1_draw_feedback(root),
        check_r2_no_hide_on_exit_edit(root),
        check_r3_hover_preview_measure(root),
        check_r4_hotzone_component(root),
        check_r5_no_flicker_click_through(root),
        check_arch_guard(root),
    ]

    passed = sum(1 for c in checks if c.passed)
    print(f"=== Phase 3e Automated Self-Debug Verify ({passed}/{len(checks)} PASSED) ===")
    for item in checks:
        status = "PASS" if item.passed else "FAIL"
        print(f"[{status}] {item.check_id:5s} | {item.title}")
        print(f"        -> {item.detail}")

    return 0 if passed == len(checks) else 1


if __name__ == "__main__":
    raise SystemExit(main())