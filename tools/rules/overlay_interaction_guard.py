"""arch_guard plugin: Phase 3e overlay interaction & flicker regression guards.

Drop into: tools/rules/overlay_interaction_guard.py
Auto-discovered by tools/arch_guard.py (zero external dependencies, read-only).

Rules:
- OVL-001-hotzone-required-for-onclick (P2): Overlay components with `onClick=`
  must route locked-mode interaction through `<Hotzone>` instead of raw DOM
  buttons without hotzone registration + `pointer-events-auto`.
- OVL-002-no-swp-framechanged-in-click-through (P2): `win32.rs::set_click_through`
  must not call `SWP_FRAMECHANGED` (causes WM_NCCALCSIZE / DWM flicker on hover).
- OVL-003-no-hide-on-exit-edit-mode (P2): `manager.rs::apply_edit_mode_and_notify`
  must not auto-hide the overlay when exiting edit mode.
"""

from __future__ import annotations

import re
from pathlib import Path

# Overlay helper / edit-mode-only components exempt from OVL-001.
HOTZONE_EXEMPT_FILES = {
    "Hotzone.tsx",
    "DraggableOverlayPanel.tsx",
    "DraftCardOverlays.tsx",
    "EditModeHud.tsx",
    "CalibrationHud.tsx",
    "HotzoneDebugLayer.tsx",
}


def _extract_rust_fn_body(text: str, fn_name: str) -> tuple[int, str] | None:
    """Return (start_line_1based, body_text) for a top-level Rust function."""
    pattern = re.compile(rf"^\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+{re.escape(fn_name)}\b", re.MULTILINE)
    match = pattern.search(text)
    if not match:
        return None
    start_idx = match.start()
    start_line = text[:start_idx].count("\n") + 1
    brace_start = text.find("{", match.end())
    if brace_start == -1:
        return None
    depth = 0
    for idx in range(brace_start, len(text)):
        ch = text[idx]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return start_line, text[start_idx : idx + 1]
    return start_line, text[start_idx:]


def _check_ovl_001(root: Path) -> list[dict]:
    findings: list[dict] = []
    overlay_dir = root / "src" / "components" / "overlay"
    if not overlay_dir.is_dir():
        return findings

    onclick_re = re.compile(r"\bonClick\s*=")
    for tsx_path in sorted(overlay_dir.rglob("*.tsx")):
        if tsx_path.name in HOTZONE_EXEMPT_FILES:
            continue
        content = tsx_path.read_text(encoding="utf-8", errors="ignore")
        if not onclick_re.search(content):
            continue
        has_hotzone = "<Hotzone" in content
        if not has_hotzone:
            first_match = onclick_re.search(content)
            lineno = content[: first_match.start()].count("\n") + 1 if first_match else 1
            findings.append(
                {
                    "rule_id": "OVL-001-hotzone-required-for-onclick",
                    "severity": "P2",
                    "path": tsx_path.relative_to(root).as_posix(),
                    "line": lineno,
                    "message": (
                        f"{tsx_path.name} 包含 onClick 交互，但未使用统一 <Hotzone> 组件包装，"
                        "锁定态下可能被 Win32 穿透或 CSS pointer-events-none 吞掉点击"
                    ),
                    "hint": "改用 <Hotzone id=\"...\"> 包装交互区域（内置 callback ref、pointer-events-auto 与全局坐标重同步）。",
                }
            )
    return findings


def _check_ovl_002(root: Path) -> list[dict]:
    findings: list[dict] = []
    win32_path = root / "src-tauri" / "src" / "overlay" / "win32.rs"
    if not win32_path.is_file():
        return findings

    content = win32_path.read_text(encoding="utf-8", errors="ignore")
    extracted = _extract_rust_fn_body(content, "set_click_through")
    if not extracted:
        return findings
    start_line, body = extracted
    for offset, line_text in enumerate(body.splitlines()):
        stripped = line_text.strip()
        if stripped.startswith("//"):
            continue
        if "SWP_FRAMECHANGED" in stripped:
            findings.append(
                {
                    "rule_id": "OVL-002-no-swp-framechanged-in-click-through",
                    "severity": "P2",
                    "path": win32_path.relative_to(root).as_posix(),
                    "line": start_line + offset,
                    "message": (
                        "set_click_through 中调用了 SWP_FRAMECHANGED，会导致无边框透明 "
                        "WebView2 在鼠标进出热区时触发 WM_NCCALCSIZE 并引发闪烁（R5）"
                    ),
                    "hint": "修改 WS_EX_TRANSPARENT 无需 SWP_FRAMECHANGED；移除此处的 SetWindowPos(..., SWP_FRAMECHANGED) 并在样式未变时短路返回。",
                }
            )
    return findings


def _check_ovl_003(root: Path) -> list[dict]:
    findings: list[dict] = []
    manager_path = root / "src-tauri" / "src" / "overlay" / "manager.rs"
    if not manager_path.is_file():
        return findings

    content = manager_path.read_text(encoding="utf-8", errors="ignore")
    extracted = _extract_rust_fn_body(content, "apply_edit_mode_and_notify")
    if not extracted:
        return findings
    start_line, body = extracted
    hide_re = re.compile(r"\b(?:hide_overlay_and_reset|overlay\.hide)\s*\(")
    for offset, line_text in enumerate(body.splitlines()):
        stripped = line_text.strip()
        if stripped.startswith("//"):
            continue
        if hide_re.search(stripped):
            findings.append(
                {
                    "rule_id": "OVL-003-no-hide-on-exit-edit-mode",
                    "severity": "P2",
                    "path": manager_path.relative_to(root).as_posix(),
                    "line": start_line + offset,
                    "message": (
                        "apply_edit_mode_and_notify 中存在隐藏悬浮窗调用，退出编辑态不应主动隐藏 overlay（R2）"
                    ),
                    "hint": "删除退出编辑态时的自动隐藏逻辑；隐藏仅由托盘菜单、Dashboard 开关或 follow_focus 负责。",
                }
            )
    return findings


def check(root: Path, phase: str) -> list[dict]:
    if phase not in ("all", "phase3", "phase4", "phase5", "phase6"):
        return []
    findings: list[dict] = []
    findings.extend(_check_ovl_001(root))
    findings.extend(_check_ovl_002(root))
    findings.extend(_check_ovl_003(root))
    return findings