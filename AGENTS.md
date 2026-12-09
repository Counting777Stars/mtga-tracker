# AGENTS.md — mtga-tracker 工程契约

> 给 AI agent 的契约，不是给人看的说明书。项目背景看 `HANDOFF.md`，完整蓝图看 `docs/mtga_tracker_spec.md`。

## 项目一句话

MTGA（万智牌：竞技场）只读记牌器与限制赛助手 —— Tauri v2 + React/TS + Rust 原生客户端（原 MTGA-Coach 商业客户端的重写版）。

## 目录约定

| 路径 | 放什么 | 能不能删 |
|---|---|---|
| `src/` | React 18 + TS 前端（`index.html` 入口、`windows/` 双窗口、`pages/` Dashboard 子页面、`components/`、`stores/`、`i18n/`、`mock/`） | 不能 |
| `config/` | 构建配置（`vite.config.ts`、`tsconfig*.json`、`tailwind.config.ts`）；**根目录不放散落配置** | 不能 |
| `src-tauri/` | Rust 后端：`config` 路径探测、`db` SQLite、`sync` 三层建库、`log_parser` 日志尾追、`engine` GRE 状态机、`overlay` Win32 穿透 | 不能 |
| `docs/` | 长期文档（`mtga_tracker_spec.md` 施工蓝图） | 不能 |
| `reviews/` | 阶段审查单与双方答复（唯一审查通道） | 不能 |
| `refs/` | 外部输入：真实日志样本、参考材料 | 不能 |
| `out/` | 产物：导出报告；前端构建输出在 `dist/`（已 gitignore） | 能，可重生成 |
| `_scratch/` | 一次性脚本与草稿 | 能，每周清空 |
| `_inbox/` | 未归位散文件 | 归位前不删 |
| `_junk/` | 确定无用 | 能 |
| `tools/` | `check_layout.py` 目录体检 + `arch_guard.py` 架构审查（规则 `arch_rules.json`、插件 `rules/`） | 不能 |

## 硬规则（红线）

1. **100% 严格只读**：只允许尾追官方 `Player.log`、以 `?mode=ro` 打开 `.mtga`。禁止读写游戏内存、注入、模拟鼠标/键盘。
2. **不打包 WotC 资产**：不随包分发官方卡库、卡图、版权字体；必须保留 17Lands (CC BY 4.0)、mtgch.com / magic-cards-zhs (CC BY-SA 4.0) 署名。
3. **Rust 不依赖 Python**：`src-tauri` 运行时不得调用任何 Python 进程或旧仓库代码。
4. **不落个人路径**：禁止硬编码盘符/用户名；路径一律从 `AppPaths` 推导。
5. **禁止文件名版本号**：不要 `_v2` / `_final` / `_bak`，历史交给 git。
6. **不入库**：`node_modules/`、`src-tauri/target/`、`dist/`、`src-tauri/gen/`、`.db/.sqlite`、`.pem`、`.env`、未脱敏的 `Player.log`。
7. **界面语言 ≠ 卡牌语言**：`locale` 只控制 UI 文案；卡名/卡图/规则文本只认 `preferredArtLang`。`getDisplayFrontName` 的第二个参数是强类型 `"zh" | "en"`，禁止传 `i18n.language`。

## 验收命令

```powershell
pnpm.cmd run typecheck
pnpm.cmd run build
cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo check
cargo test -- --nocapture
cd ..
python tools\debug_phase3e_verify.py .
python tools\debug_phase3f_verify.py .
```

## 路由地图

| 想改什么 | 去哪 |
|---|---|
| 悬浮窗、卡牌条、悬停预览 | `src/components/` |
| 全局状态（Zustand） | `src/stores/` |
| `Player.log` 解析与尾追 | `src-tauri/src/log_parser/` |
| 对局状态机、赛制、概率 | `src-tauri/src/engine/` |
| 三层建库、中文源、卡图缓存 | `src-tauri/src/sync/` |
| 实时对局推送、完赛落库、手动费用 | `src-tauri/src/services/match_service.rs` |
| Win32 穿透、DPI、热区 | `src-tauri/src/overlay/` |
| SQLite 表结构与迁移 | `src-tauri/src/db/` |
| 架构红线 / 文件行数封顶 | `tools/arch_rules.json`（插件放 `tools/rules/`） |
| 阶段审查与放行 | `reviews/` |

## 收尾（闭环，别只跑前半截）

```powershell
python tools\check_layout.py . --fix --yes
python tools\arch_guard.py .
```

- 白名单外的根目录散文件会被收进 `_inbox/`，逐个归位后重跑确认清空。
- `arch_guard` 是架构与文件管理的程序化审查（`tools/arch_rules.json` 声明式规则 + `tools/rules/*.py` 插件，契约见 `tools/rules/README.md`）。**每个 Phase 提交前必须跑通**：除已登记在 `baseline` / `baseline_caps` 里的既有欠账外，不允许出现 FAIL；**严禁新增违规，也严禁突破既有行数封顶**（封顶只降不增）。
- 一条命令跑全量：`pnpm run check:all`（typecheck + `check_layout` + `arch_guard`）。

## 审查协作（与 Neon）

- **分工（2026-12-09 起）**：问题根因分析与方案由 Neon 负责；Lead 不自行深挖根因，负责把用户反馈打包成 outbox、独立审阅 Neon 结论（可修正/反对）、按确认方案实施、跑门禁与实机配合验证。
- 与架构方 Neon 是**双向独立审查**：Neon 的裁决/脚本是审查意见，Lead 需独立验证后决定采纳/修正/反对并留痕；Lead 的提交由 Neon 独立代码审查后阶段才放行，不单向执行。
- **交付顺序（2026-12-09 用户修正）**：Lead 实施并跑绿门禁后，**先交 Neon 独立代码审查**；双方意见一致（Neon Go）后才请用户人工校验。任何中间轮次都不让用户先测，用户只在双方一致后做最终实机验收。
- 交换协议见 `docs/archive/phase3-exchange/README.md`；每份交换文件附用户原始 prompt。
- **手动巡检（默认）**：需要时运行 `python tools/neon_watch.py check` 检测 `origin/neon/exchange` 新提交（状态存 `.git/neon_watch_state.json`），处理完用 `advance` 标记；**未配置定时任务**，由用户手动告知有推送。需要用户决策（许可证、产品取舍、破坏性变更、凭据/额度）时必须停下并报告，不擅自决定。

## 已知欠账

与 `layout.json` 的 `debt` 保持同步。

- Phase 3b/3c 已完成（3b 两轮代码审查 Go；3c-1..3c-4 全量交付）。**Phase 3d 进行中**：3d-1（焦点乒乓闪烁修复 / 编辑态强制显示 / MTGA 聚焦自动现身 / showOverlayOnStart / 编辑态占位骨架）与 3d-2（`useInteractiveHotzone` + 开放费用并入对手情报、删除独立胶囊/诡计浮窗）已完成；3d-3（`OverlayAppearance` 外观自定义 + Dashboard 四导航 + 开发者模式收纳）待做。**Phase 3e 已完成**（R1–R5 实机回归修复，3e 脚本 6/6）；**Phase 3f 已完成**（F1–F5 实机精修，3f 脚本 6/6），待实机复测。**Phase 3g/3h 已回退**（2026-12-08，引发锁定态点击与编辑态显示回归，回退到 `25e3439`）；后续改动先发 Neon 讨论再动手。关窗语义为「× = 最小化到托盘，托盘/顶栏按钮才退出」。文件交换通道见 `docs/archive/phase3-exchange/`。**Batch 2C-2**（原生穿透单一路径 + show 侧 VISIBLE 缓存同步 + EXSTYLE 自证日志，`5d88150`）已实施、Neon 独立代码审查 **Go（0 P1/P2/P3）**、用户实机验收通过，Neon 已签发**关闭**。**UX-1 牌库排序/筛选微调**（非地组 CMC→颜色序、地牌置底且基本地按 平原→…→荒野 殿后、`地`→`非地` 且放到 `全部` 之后、对手按牌名聚合）已实施 `6d50587`、Neon 独立代码审查 **Go（0 P1/P2/P3）**、**用户实机验收通过（2026-12-09）**，已归档放行（待 Neon 签发关闭）。
- **协作架构 v2 RFC（待对齐）**：Neon 已在 GitHub 开 **Issue #15**（Gitflow-Lite `main`/`develop` + Issues/PR 状态机 + Tier 1/2 白名单 + ADR 归档），DSH 已发布 `[DSH | 独立审查]` 评论（**条件性 Go**，6 条修正：Tier 2 补 5 项、分支保护禁 approvals、迁移拆 PR-A/设置/PR-B、Neon 写入通道自证、公开仓库安全红线、退役 neon_watch 并留 commit 指针）；双方 Go 前**不动分支/目录/AGENTS**，旧 exchange 通道仍有效。
- Phase 3a 审查 Round 1 为 **Hold**，修复已完成，待 Round 7 复验放行（见 `reviews/phase3/review-round-1.md`）。
- **已知缺陷（2026-12-09 用户报）**：非 seed 卡大部分无卡图（例：`电震` ANB #75525 悬停预览回退文字卡面）。IMG-1（`1baca89`，网络层：reqwest 恢复 `default-tls`+`system-proxy`、3 客户端 `connect_timeout` + 错误链）已验收关闭。**IMG-2**（`b880d67`）：Layer 3 按名同名兜底填英文/裁切图空位（Layer 2 中文图保持严格，因 P2-1/P2-2 不变量与 e2e 用例），`repo.rs` 图列统一空位填充 + 3 单测；Neon 独立代码审查 **Go（0 P1/P2，3 条非阻塞 P3）**、**用户实机验收通过（2026-12-09，此前不能显示的卡图均已恢复）**，已归档关闭。**FIX-OPP-COUNT**（`696862a`）：新增 `engine/opp_tracker.rs`（同帧最大并存实例数），删除 `opp_root_records`/`lineage` 旧链路，`match_state.rs` 956→919；Neon 独立代码审查 **Go（0 P1/P2，3 条非阻塞 P3）**、双方一致。**实机取证（交换 54）**：`破阵象族 1→2` 为真实第二张（一张早死进坟场 + 一张本回合 Draw 抓到后施放），×2 正确；真正的「回手再施放（换 iid）」未触发抬升 → 引擎侧修复生效。**但用户最新对局 `圣堂猫 1→2`（交换 55）为真 bug**：引擎只有 1 张（无 bump 日志），面板 ×2 来自 `OpponentPanel.mergedCards` 同时合并 `opponentPlayed`（已含 revealed_hand 条目）与 `opponentHandSlots[].revealedCard` → 已亮手牌被加两次；历史「伤寒鼠回手 +1」同此机制。Neon 确认 RCA 并裁决方案 A 加强版后已实施 `e8c16f7`（新增 `src/lib/opponentCards.ts`：key + `mergeOpponentCards` 三路合并，revealed hand 与 played 同键取 `Math.max` 而非相加；8 用例单测；`OpponentPanel` 改用纯函数）与 `5042264`（bump 诊断 `info!`→`debug!`）；Neon 独立代码审查 **双 Go（0 P1/P2，1 条非阻塞 P3=BOM）**，BOM 已顺手清理 `0100c1e`；**用户彻底重启后实机复测「暂未观察到明显问题」（回手/亮明手牌不再 +1）**，已发关闭请求（交换 59），待 Neon 签发关闭（复现即凭 `Player.log` 逐帧取证重开）。
- **UX-2（筛选行美化）**：筛选行溢出（原生横向滚动条）已按 Neon 设计裁决实施 `c4bbd37`（双方牌库改 3×2 等宽网格，2 文件），Neon 独立代码审查 **Go（0 P1/P2/P3）**、**用户实机验收通过（2026-12-09）**，已归档放行（待 Neon 签发关闭）。
- Python 参考实现与 FastAPI 后端未随迁，留在旧仓库 `MTGA-Coach`；Phase 5 联调前需迁入或远程调用。
- `arch_guard` 现存 0 FAIL；3 条 `SIZE-002`（Rust 大文件）在 `baseline_caps` 封顶内，只降不增。
- **Phase 4 前置约束**：`engine/match_state.rs` 现为 **930/960**（FIX-OPP-COUNT 净减后 + 临时诊断 +11），新逻辑（17Lands 评分、`threat_eval`、诡计评估）仍必须落在独立模块，禁止再向该文件追加行数；诊断版在真因修复后须移除或降级。
