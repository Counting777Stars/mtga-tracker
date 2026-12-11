# mtga-tracker

MTGA（万智牌：竞技场）只读记牌器与限制赛助手 —— **Tauri v2 + React/TS + Rust** 原生客户端。

严格只读：只尾追官方 `Player.log` 与以 `?mode=ro` 打开 `.mtga` 卡库，不碰游戏内存、不修改游戏文件、不模拟任何操作。

> 本项目与 Wizards of the Coast LLC 无关，不包含官方卡图、版权字体或官方规则文本；内置 seed 仅含**有限的卡牌中英名称与系列名映射**（不含卡图/规则文本/完整卡库），卡牌名称与规则文本版权归 WotC 所有。第三方许可见 [THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md)。

## 现状

| 阶段 | 状态 |
|---|---|
| Phase 1 三层混合建库（seed / .mtga / mtgch / Scryfall） | ✅ 已验收 |
| Phase 2 悬浮窗 UI + Win32 高 DPI 穿透 | ✅ 已验收 |
| Phase 3 实时对局（`Player.log` 尾追 + GRE 状态机 + 悬浮窗）与 Dashboard/调试台/导出 | ✅ 已验收（发布标签见 [Tags](https://github.com/Counting777Stars/mtga-tracker/tags)） |
| Phase 4A 限制赛战术引擎（17Lands 评分 / 威胁与开放费用互动 / 轮抓落库） | ✅ 已验收（随 `v0.4.0-phase4` 收口） |
| Phase 4B 全赛制 Meta 原型识别与构筑/争锋威胁预测 | ✅ 已收口（Meta 快照管线/缓存 + 原型推断后端；非限制赛暂保留基本记牌器，完整套牌识别为远景） |
| Phase 5 [Pro] 账号中心 / 轮抓选牌 / 三栏组牌 | ⏳ 待施工 |
| Phase 6 轮抓复盘 / 战绩 / 双语打包 | ⏳ 待施工 |

> 当前发布：`v0.4.0-phase4`（Phase 4 里程碑）。个人项目快速迭代中；实机行为以 `develop` 最新提交为准。需求、缺陷与审查记录统一走 GitHub Issues/PR；长期架构决策见 [docs/adr/](docs/adr/)。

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

- [HANDOFF.md](HANDOFF.md) —— 唯一工程交接快照（架构、模块职责、接口分类、命令）
- [AGENTS.md](AGENTS.md) —— 工程契约、红线、目录约定与**文档权威表（SSOT）**
- [docs/mtga_tracker_spec.md](docs/mtga_tracker_spec.md) —— 长期产品与架构蓝图
- [docs/adr/](docs/adr/) —— 长期架构决策记录（ADR）
- GitHub Issues/PR —— 需求、缺陷、独立审查与发布记录
- [reviews/](reviews/) —— Phase 3 历史审查记录（**只读冻结**，不再新增）

## 许可证

> 本仓库目前为**临时公开**状态，后续可能转回私有。

本仓库当前**暂未附开源许可证**（All rights reserved）：代码公开可读，但未授予复制、修改、再分发或商用的许可。
后续可能补充 MIT 或 Apache-2.0；届时以仓库根目录的 `LICENSE` 为准。

## 署名

- Mana 图标字体（mana-font）—— SIL OFL 1.1（字体）/ MIT（CSS），版权 Andrew Gioia
- 17Lands Public Datasets —— CC BY 4.0
- 大学院废墟 mtgch.com / magic-cards-zhs —— CC BY-SA 4.0（seed 中文名/系列名子集）
- Magic: The Gathering Arena 为 Wizards of the Coast LLC 版权

完整许可与再分发说明见 [THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md) 与 [`docs/licenses/`](docs/licenses/)。
