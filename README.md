# mtga-tracker

MTGA（万智牌：竞技场）只读记牌器与限制赛助手 —— **Tauri v2 + React/TS + Rust** 桌面客户端开源仓库。

严格只读：仅尾追官方 `Player.log` 并以 `?mode=ro` 只读打开本地 `.mtga` 卡库，不读取游戏内存、不修改游戏文件、不模拟任何键鼠操作。

> 本项目与 Wizards of the Coast LLC 无关，不包含官方卡图、版权字体或官方规则文本；内置 seed 仅含**有限的卡牌中英名称与系列名映射**（不含卡图/规则文本/完整卡库），卡牌名称与规则文本版权归 WotC 所有。第三方许可见 [THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md)。

## 开源范围与服务端边界

本仓库按 **Apache-2.0** 协议仅开源**桌面客户端部分**：

- **开源包含（本仓库）**：
  - 桌面端 UI、双语界面（中/英）与 Win32 高 DPI 穿透悬浮窗（`src/`、`src-tauri/src/overlay/`）；
  - 严格只读的 `Player.log` 尾追与 GRE 状态机解析（`src-tauri/src/log_parser/`、`src-tauri/src/engine/match_state.rs`）；
  - 本地 SQLite 对局记录、套牌分类汇总、轮抓历史关联与逐回合生命值/出牌复盘（`src-tauri/src/db/`）；
  - 本地规则兜底引擎（单卡评分、基础限制赛选牌与组牌回退、`src-tauri/src/engine/`）；
  - 与远端/独立推理服务通信的只读 HTTP 客户端契约（`src-tauri/src/sync/ai_client.rs`，仅发送脱敏后的卡包/牌池 ID，不涉及任何账号凭证）。
- **不包含（闭源 / 独立服务）**：
  - AI 神经网络选牌模型（DraftBot）、云端协同组牌引擎、模型训练与特征工程管线、模型权重文件；
  - Meta 赛事抓取与聚合后端管线，以及账号/订阅等云端服务。
  - 当未配置或无法连接独立 AI 服务时，客户端会自动无缝回退到本地规则引擎，可独立离线使用全部记牌器与历史复盘功能。

## 本地开发与构建

环境要求：Node.js 20+、pnpm 9+、Rust stable（Windows 推荐 MSVC 工具链）。

```powershell
pnpm install
pnpm tauri dev                  # 启动双窗口开发态（Dashboard + Overlay）

pnpm run typecheck              # TypeScript 类型检查
pnpm run build                  # 前端生产构建与资源自检
pnpm run check:all              # 类型检查 + 单元测试 + 目录与架构自检

cd src-tauri
cargo test -- --nocapture       # Rust 单元测试与集成测试
```

## 许可证

本客户端仓库源码采用 [Apache License 2.0](LICENSE) 开源许可。

## 署名与第三方声明

- Mana 图标字体（`mana-font`）—— SIL OFL 1.1（字体）/ MIT（CSS），版权 Andrew Gioia
- 17Lands Public Datasets —— CC BY 4.0
- 大学院废墟 mtgch.com / `magic-cards-zhs` —— CC BY-SA 4.0（seed 中文名/系列名子集）
- Magic: The Gathering Arena 为 Wizards of the Coast LLC 版权

完整第三方许可与再分发义务见 [THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md) 与 [`docs/licenses/`](docs/licenses/)。
