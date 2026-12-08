# mtga-tracker

MTGA（万智牌：竞技场）只读记牌器与限制赛助手 —— **Tauri v2 + React/TS + Rust** 原生客户端。

严格只读：只尾追官方 `Player.log` 与以 `?mode=ro` 打开 `.mtga` 卡库，不碰游戏内存、不修改游戏文件、不模拟任何操作。

> 本项目与 Wizards of the Coast LLC 无关，不包含官方卡图、卡库或版权字体；卡牌名称与规则文本版权归 WotC 所有。

## 现状

| 阶段 | 状态 |
|---|---|
| Phase 1 三层混合建库（seed / .mtga / mtgch / Scryfall） | ✅ 放行 |
| Phase 2 悬浮窗 UI + Win32 高 DPI 穿透 | ✅ 放行（2026-12-07 实机终验） |
| Phase 3 实时对局（`Player.log` 尾追 + GRE 状态机 + 悬浮窗信息） | 🚧 主链路可用；外观/客户端重构（3d-3）待做；近期一组交互改动（3g/3h）因实机回归已回退 |
| Phase 4–6 17Lands 评分 / 威胁评估 / 账号与打包 | ⏳ 待施工 |

> 这是个人项目，仍在快速迭代；实机行为以最新提交为准。问题与设计讨论记录在 `reviews/`。

## 开发

```powershell
pnpm.cmd install
pnpm.cmd tauri dev              # 双窗口开发态

pnpm.cmd run typecheck          # 类型检查（tsc -p config/tsconfig.json）
pnpm.cmd run build              # 前端构建
pnpm.cmd run check:all          # 前端类型/单测 + 目录体检 + 架构审查

cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test -- --nocapture       # Rust 全量测试
```

> **排障**：若构建报 `Cannot create temporary file in ...\Temp: Permission denied` 并伴随 `0xc0000409`，
> 说明当前终端对系统临时目录无写权限（常见于受限令牌/沙箱）。把 `TMP`/`TEMP` 指到项目内可写目录后重试：
>
> ```powershell
> New-Item -ItemType Directory -Force _scratch\tmp | Out-Null
> $env:TMP = (Resolve-Path _scratch\tmp).Path; $env:TEMP = $env:TMP
> ```

## 文档

- [HANDOFF.md](HANDOFF.md) —— 进度、模块索引、施工记录与下一步
- [docs/mtga_tracker_spec.md](docs/mtga_tracker_spec.md) —— 完整施工蓝图
- [AGENTS.md](AGENTS.md) —— 工程契约与红线
- [reviews/](reviews/) —— 阶段审查单与交换记录

## 许可证

> 本仓库目前为**临时公开**状态，后续可能转回私有。

本仓库当前**暂未附开源许可证**（All rights reserved）：代码公开可读，但未授予复制、修改、再分发或商用的许可。
后续可能补充 MIT 或 Apache-2.0；届时以仓库根目录的 `LICENSE` 为准。

## 署名

- 17Lands Public Datasets —— CC BY 4.0
- 大学院废墟 mtgch.com / magic-cards-zhs —— CC BY-SA 4.0
- Magic: The Gathering Arena 为 Wizards of the Coast LLC 版权
