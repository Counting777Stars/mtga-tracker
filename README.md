# mtga-tracker

MTGA（万智牌：竞技场）只读记牌器与限制赛助手 —— **Tauri v2 + React/TS + Rust** 原生客户端。

严格只读：只尾追官方 `Player.log` 与以 `?mode=ro` 打开 `.mtga` 卡库，不碰游戏内存、不模拟操作。

## 现状

| 阶段 | 状态 |
|---|---|
| Phase 1 三层混合建库（seed / .mtga / mtgch / Scryfall） | ✅ 放行 |
| Phase 2 悬浮窗 UI + Win32 高 DPI 穿透 | ✅ 放行（2026-12-07 实机终验） |
| Phase 3a `Player.log` 尾追 + GRE 状态机 + 回放测试 | 🚧 待复审（Round 1 Hold，修复已完成） |
| Phase 3b IPC 接线 · Phase 4–6 | ⏳ 待施工 |

## 开发

```powershell
pnpm.cmd install
pnpm.cmd tauri dev              # 双窗口开发态

pnpm.cmd run typecheck          # 类型检查（tsc -p config/tsconfig.json）
pnpm.cmd run build              # 前端构建

cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test -- --nocapture       # Rust 全量测试
```

> **排障：启动即崩，报 `WebView2 error 0x800700AA / 0x8000FFFF`**
> 多半不是本项目的 bug，而是本机安全策略拦住了第三方软件对 `msedgewebview2.exe` 的注入：
> 打开「事件查看器 → 应用程序和服务日志 → Microsoft → Windows → CodeIntegrity → Operational」，
> 查 **3033** 事件即可看到是哪个模块被拦。本机实测过一次是输入法注入模块被 WDAC 拦截，
> 导致 Chromium 在 `msedge_elf.dll` 里以 `0x80000003` 断点崩溃。退出/卸载对应软件即可恢复。

> **排障**：若构建报 `Cannot create temporary file in ...\Temp: Permission denied` 并伴随 `0xc0000409`，
> 说明当前终端对系统临时目录无写权限（常见于受限令牌/沙箱）。把 `TMP`/`TEMP` 指到项目内可写目录后重试：
>
> ```powershell
> New-Item -ItemType Directory -Force _scratch\tmp | Out-Null
> $env:TMP = (Resolve-Path _scratch\tmp).Path; $env:TEMP = $env:TMP
> ```

## 文档

- [HANDOFF.md](HANDOFF.md) —— 进度、模块索引、Phase 3 施工记录与下一步
- [docs/mtga_tracker_spec.md](docs/mtga_tracker_spec.md) —— v6.0 完整施工蓝图
- [reviews/phase3/review-round-1.md](reviews/phase3/review-round-1.md) —— 独立审查单
- [AGENTS.md](AGENTS.md) —— 工程契约与红线

## 署名

17Lands Public Datasets (CC BY 4.0)；大学院废墟 mtgch.com / magic-cards-zhs (CC BY-SA 4.0)。Magic: The Gathering Arena 为 Wizards of the Coast LLC 版权。
