# `mtga-tracker` 工程交接快照 (`HANDOFF.md`)

> **文档定位**：本仓库**唯一工程交接快照** —— 架构、模块职责、接口分类与验收命令。
> **实时进度**看 git tags 与 GitHub Issues/PR；**协作协议/红线**见 [`AGENTS.md`](AGENTS.md)；**长期蓝图**见 [`docs/mtga_tracker_spec.md`](docs/mtga_tracker_spec.md)；**架构决策**见 [`docs/adr/`](docs/adr/)。
> **数字纪律**：本文不写会随提交变化的精确数字（IPC 命令数、测试数、行数、构建体积）。需要数字时跑 §5 命令；IPC 清单以 `src-tauri/src/lib.rs` 的 `generate_handler!` 为准。
>
> **2026-12-07 迁入独立项目**：本仓库从 `MTGA-Coach` 单体仓库抽出 Tauri 客户端单独演进。Python 参考实现、FastAPI 后端与旧文档仍在原仓库，Phase 5 联调前需迁入或远程调用。

---

## 1. 项目概览与阶段状态

- **技术栈**：Tauri v2 + React 18/TS（Vite）+ Rust；双窗口（`dashboard` 主面板 / `overlay` 透明穿透悬浮窗）。
- **严格只读**：只尾追官方 `Player.log`、以 `?mode=ro` 打开 `.mtga`；不读写游戏内存、不修改游戏文件、不模拟操作（红线细节见 `AGENTS.md`）。

| 阶段 | 状态 |
|---|---|
| Phase 1 工程脚手架、Seed、三层混合建库 | ✅ 已验收 |
| Phase 2 悬浮窗 UI、Win32 高 DPI 穿透 | ✅ 已验收 |
| Phase 3 `Player.log` 尾追、GRE 状态机、实时悬浮窗、Dashboard/调试台、导出文件 | ✅ 已验收（发布标签见 git tags） |
| Phase 4A 限制赛战术引擎（17Lands 评分 / 威胁与开放费用互动 / 轮抓落库） | 🚧 施工中（4A-1/2/3 已合入；4A-4 已实现，待实机复核） |
| Phase 4B 全赛制 Meta 原型识别与构筑/争锋威胁预测 | 🚧 施工中（4B-1/4B-2 已验收合并；4B-3 UI 施工中） |
| Phase 5 [Pro] 账号中心、轮抓选牌、三栏组牌 | ⏳ 待施工 |
| Phase 6 轮抓复盘、战绩、双语打包 | ⏳ 待施工 |

> 协作从 Phase 3 起使用 **GitHub Issues/PR + Mutual Go**（见 §6）。`reviews/` 与 `docs/archive/phase3-exchange/` 为 **只读历史**，不再新增。

## 2. 关键架构决策（ADR）

- [`ADR-001-overlay-click-through.md`](docs/adr/ADR-001-overlay-click-through.md)：悬浮窗穿透/焦点/编辑态状态机与 Win32 实现边界。
- [`ADR-002-card-image-sync.md`](docs/adr/ADR-002-card-image-sync.md)：三层建库与卡图同步不变量（填充、覆盖、中文源与负缓存）。
- [`ADR-003-opponent-count.md`](docs/adr/ADR-003-opponent-count.md)：对手已出牌/明手牌合并计数口径（同名合并、真实多张、光环/回手）。
- [`ADR-004-phase4-prediction-and-meta-data.md`](docs/adr/ADR-004-phase4-prediction-and-meta-data.md)：Phase 4 威胁预测 IPC 契约、威胁互动区内嵌 `OpponentPanel`、17Lands 评分合规（显式触发/TTL/embargo）与 4B Meta 静态快照来源/托管；4B-1 修订：仅 MTGTop8、5 赛制（删 Standard Brawl）、timeless 占位、manifest-first。

其他跨模块口径：
- **界面语言 ≠ 卡牌语言**：`locale` 只控制 UI 文案；卡名/卡图/规则文本只认 `preferredArtLang`（`getDisplayFrontName` 第二参数强类型 `"zh" | "en"`）。
- **赛制标签不出 Rust**：Rust 返回 `format_key`（如 `constructed.traditional_bo3`），前端按 `locale` 渲染 i18n。
- **对手计数口径**以 ADR-003 为准：`mergeOpponentCards` 用 `Math.max` 合并「已出牌/明手牌/威胁」，同名只算一次、真实多张才累计。

## 3. Rust 后端（`src-tauri/src/`）

| 路径 | 职责 |
|---|---|
| `lib.rs`、`main.rs`、`app.manifest` | Tauri v2 双窗口初始化、Per-Monitor DPI v2、`Alt+L` 全局热键、单实例（二次启动聚焦 dashboard）、关窗退出；**IPC 注册清单以 `generate_handler!` 为准**（领域：悬浮窗显隐/编辑/布局/外观、轮抓校准、偏好、同步/健康、卡片批量查询、牌桌排序偏好、导出目录/落盘/打开文件夹）。插件：single-instance / shell / fs / global-shortcut / dialog。 |
| `state.rs`、`error.rs`、`models.rs`、`traits.rs`、`logging.rs` | 全局 `AppState`、`AppError`、全部 IPC 结构体、平台/数据 Provider Trait、滚动日志与 Token/Bearer/JSON/KV/Cookie 脱敏。 |
| `config.rs` | 应用目录解析（SQLite、图片缓存、日志）、Steam VDF 与 MTGA 安装/BepInEx/`Player.log` 健康检查。 |
| `db/{schema.sql,mod.rs,repo.rs,match_repo.rs,draft_repo.rs,limited_ratings_repo.rs,threat_repo.rs,meta_repo.rs}` | `PRAGMA user_version` 迁移（v3 增加 `meta_snapshots`）、轻量 Seed（名称/系列映射）导入、`cards`/`alt_to_base`/`app_settings` CRUD、`MatchRecord` 幂等落库与批量查卡（alt→base 归一化）、轮抓 session/pick 幂等落库（schema v2 唯一索引）、17Lands `limited_ratings` 缓存读写、威胁引擎的只读卡牌/异画查询、Meta 快照缓存读写。 |
| `log_parser/{mod,tokenizer,watcher,events,draft}.rs` | 括号平衡 JSON 提取（引号/转义感知）、`Player.log` 增量尾追（偏移/截断/跨轮 partial/4MB 单行上限）、房间与 GRE 事件解码；4A-4 Quick Draft 多行响应配对（`EventJoin`/`BotDraftDraftStatus`/`BotDraftDraftPick`）。 |
| `engine/{mod,completed,format,match_state,probability,mana_cost,threat_eval,threat_types,meta_types}.rs` | 赛制分类（i18n key）、GRE 状态机（`ConnectResp` 先行、血缘去重、守恒计数、胜负归档）、完成队列、超几何抽牌概率；4A：费用串解析、0–99 威胁评分/开放费用互动、轻量预测 IPC 类型与 `metaFormatKey` 映射；4B-1：Meta 快照 IPC/校验类型与 5 赛制冻结常量。 |
| `services/{match_service,match_snapshot,limited_ratings_service,threat_service,draft_tracker,meta_service}.rs` | 250ms 独立线程尾追、节流广播 `overlay:match_update`、`manual_open_mana` 唯一所有者、完赛快照组装与落库；Issue #87 启动历史追读门控（`history_gate.rs`：历史分块内不落库/不归档/不喂 draft，避免旧对局重复归档）；17Lands 评分 TTL/单飞/失败节流/embargo 编排（网络永不跑在 match 线程）；威胁/互动预测缓存（只读 SQLite + 每局炸弹去重，随快照下发）；4A-4 轮抓事件幂等落库（复用同一条日志尾追线程）；4B-1 Meta 快照 manifest-first 静默检查/单飞/失败退避。 |
| `services/{replay_session,replay_frames,replay_archive_fs,replay_types}.rs`、`commands/replay.rs` | Issue #82 PR 82-2：历史对局离线回放（归档列表 / 外部 `Player.log` 导入 / 按事件帧重建 `MatchLiveSnapshot` 并复用 `ThreatService`）、独立 `overlay:replay_frame` / `overlay:replay_control` 事件、真实对局开始时抢占；只读，绝不写正式 DB。 |
| `commands/{mod,overlay,settings,sync,system,match_cmd,export,meta}.rs` | 按领域拆分的 IPC 命令层；`export.rs` 负责导出目录、落盘（文件名清洗/越界防护）与「打开文件夹」；`meta.rs` 负责 4B-1 快照状态/立即更新/自定义 URL。 |
| `overlay/{mod,win32,manager,poll_loop,appearance,calibration}.rs` | Win32 穿透/焦点、双窗口布局与持久化、轮询循环、`OverlayAppearance` 外观参数、轮抓网格校准。 |
| `sync/{mod,mtga_db,mtgch,scryfall,image_cache,seventeen_lands,meta_snapshot}.rs` | 三层混建：只读 `.mtga` → `mtgch.com` → Scryfall；魔数校验与原子写盘；17Lands 评分拉取/归一化（显式触发，合规约束见 ADR-004）；4B-1 Meta 静态快照 HTTP 客户端（manifest/format 校验、大小上限、URL 脱敏）。 |
| `capabilities/{default,overlay}.json`、`tauri.conf.json` | 双窗口最小权限（overlay 零多余权限；dashboard 含 `dialog:allow-open` 等）、`assetProtocol` 图片范围。 |
| `tests/{log_replay,phase1_pipeline,phase2_overlay,phase3b,phase4a_pipeline,phase4a_draft}.rs` + 模块内 `#[cfg(test)]` | 离线日志回放、合成 `.mtga`/HTTP、穿透/DPI 矩阵、落库幂等与计数边界、17Lands 响应归一化/缓存幂等与"全 null 指标"防护、真实 TRK Quick Draft 42 抓 fixture 回放与重复回放幂等等回归测试。 |

**SQLite `app_settings` 键**（值结构见 `models.rs` 与对应模块）：
`draft_grid_calibration`、`overlay_layout_config`、`app_preferences`、`match_deck_view`、`overlay_appearance`、`export_dir`、`meta_snapshot_url`、`meta_snapshot_checked_at`、`meta_snapshot_last_error[_at]`。

## 4. 前端（`src/`）

- **窗口与导航**：`windows/{DashboardApp,OverlayApp}.tsx`、`pages/{HomePage,LimitedPage,MatchesPage,SettingsPage,DevToolsPage}.tsx`、`lib/dashboardNav.ts`（基础四导航 + 开发者模式下的「调试台」）。
- **Dashboard 组件**：`components/dashboard/{DashboardHeader,DashboardSidebar,DashboardFooter,ErrorBanner,StatusRow,StatTile,CardImageSlot,AppearanceSettingsPanel,ExportSettingsSection,DevToolsControlBar,DevToolsTelemetryTab,MatchDebuggerPanel,LimitedDebuggerPanel,ReplayPanel,MetaSnapshotPanel}.tsx`；系统面板 `pages/{HealthCheckPanel,SyncPanel,CardLookupPanel}.tsx`。
- **悬浮窗组件**：`components/overlay/{DraggableOverlayPanel,PlayerDeckPanel,OpponentPanel,OverlaySection,ThreatTricksSection,BombAlertToast,DraftCardOverlays,DraftBriefPanel,HotzoneDebugLayer,ReplayStatusCapsule,ReplayHandSections,ReplayZoneSections}.tsx`（`ThreatTricksSection` 内嵌 `OpponentPanel`，无独立挂件/锚点；`OverlaySection` 为 Issue #89 统一可折叠子区，回放子区折叠状态持久化到 `panelCollapse`）、`components/card/{CardBar,CardHoverPreview,ManaCost}.tsx`。
- **共享层**：`lib/{tauri,matchAdapter,deckSort,opponentCards,overlayAppearance,dashboardNav,devtoolsTelemetry,devtoolsDiagnostics,overlayView,replayHandDelta,panelCollapse,useReplayPanel,useReplayOverlayBridge}.ts`；`stores/{settings,match,draft,layout,hover,hotzone,appearance,replay}Store.ts`；`i18n/{index.ts,zh.json,en.json}`；`mock/{mockData,matchScenarios}.ts`；`types/tracker.ts`。
- **调试台链路**：`src/mock/matchScenarios.ts` 产出标准 `MatchLiveSnapshot` → `matchStore.applyMockSnapshot` → 真实适配链；`devtoolsTelemetry.ts` 内存事件流；`devtoolsDiagnostics.ts` 白名单脱敏诊断包；`LimitedDebuggerPanel` 自 4A-1 起提供 17Lands 评分缓存状态/手动同步（只读观察）；`MetaSnapshotPanel`（4B-1「Meta」Tab）展示 5 赛制快照状态/立即更新/自定义 manifest URL；`ReplayPanel` 驱动离线回放（归档/导入/时间轴/手牌 Diff），回放帧经 `overlayView` 优先于 live 渲染且由 `replay_force_stop` 抢占退出；导出走 `commands/export.rs`。
- **测试**：`src/lib/*.test.ts`（Vitest；跑 `pnpm run test:unit`）。

## 5. 开发与验收命令（Windows PowerShell）

> Windows PowerShell 5.1 不支持 `&&`/`||`，用分号 `;` + 检查 `$LASTEXITCODE`；npm/pnpm 写 `.cmd` 后缀。

```powershell
# 启动 Tauri 双窗口开发态
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm.cmd tauri dev

# 前端类型检查 / 单测 / 构建 / 全量门禁
pnpm.cmd run typecheck
pnpm.cmd run test:unit
pnpm.cmd run build
pnpm.cmd run check:all          # typecheck + vitest + check_layout + arch_guard

# Rust 编译与全量测试
cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo check; if ($LASTEXITCODE -eq 0) { cargo test -- --nocapture }
cd ..

# 实机回归脚本（脚本内会调用 arch_guard）
python tools\debug_phase3e_verify.py .
python tools\debug_phase3f_verify.py .

# 收尾体检
python tools\check_layout.py . --fix --yes
python tools\arch_guard.py .
```

> 门禁要求：`check:all` 必须 0 FAIL（既有 `baseline`/`baseline_caps` 欠账除外，只降不增）；具体数字以实际输出为准。
> 若构建报临时目录权限错误，按 README 的 `TMP`/`TEMP` 指向项目内可写目录处理。
> 测试临时目录已统一隔离到 `src-tauri/target/tmp/`（Rust 单测/集成测试），不依赖系统 `%TEMP%`；`cargo`/`rustc` 构建本身仍需可写 `TMP`。

## 6. 协作与独立审查流程（v2）

- **唯一通道**：GitHub Issues/PR（1 需求/缺陷 = 1 Issue；Issue 正文顶部保留用户原始 prompt）；评论首行标注 `[DSH | 角色]` / `[Neon | 角色]`。
- **交付顺序**：Tier 2（架构/契约/安全/依赖等）Issue RFC → Mutual Go → 实施 → 独立代码审查 Go → 用户实机验收 → Close；Tier 1 可先写但实施后仍须独立审查。
- **分支模型**：Gitflow-Lite（`main` 稳定/tag、`develop` 集成、`feat|fix|hotfix` 短期分支、PR 合并、`--no-ff` 留节点）。
- **文档 SSOT**：README / HANDOFF / AGENTS / spec 的职责与禁止内容见 `AGENTS.md`「文档权威表」；发版 PR 必须按「Release PR 必检」核对活跃文档。
- **历史记录**：`reviews/`（Phase 3 审查，只读）、`docs/archive/phase3-exchange/`（旧交换通道，只读冻结，`MANIFEST.md` 哈希不重算）。
- **独立审查提示词**（可直接给外部只读审查 Agent）：

```markdown
你是零信任、只读的资深工程审计员。请对照 AGENTS.md、docs/mtga_tracker_spec.md 与 HANDOFF.md，
对当前改动做独立审查（不要修改任何文件）。

重点核查：
1. 只读红线：Player.log 尾追、.mtga 以 ?mode=ro 打开；无个人路径、无条件硬编码。
2. 状态机与并发：GRE ConnectResp 先行/乱序、ObjectId 血缘去重、日志截断重置、IPC 节流与前端竞态。
3. Win32/DPI：穿透四态矩阵、焦点不窃取、热区边界、CJK 排版。
4. 边界与测试真实性：非 happy path 覆盖、无跳过断言、无未清理告警。

输出：Go / Hold；按 P1/P2/P3 分级，每条给 `文件:行号` 证据与最小修复方案。
```

## 7. 已知约束与下一步

- **Phase 4A/4B 边界**：4A 只做限制赛（17Lands 评分、威胁/开放费用互动、轮抓落库）；4B 才做全赛制 Meta 与构筑/争锋预测。`engine/match_state.rs` 行数只降不增（上限见 `tools/arch_rules.json` 的 `baseline_caps`），新逻辑必须落在独立模块（见 ADR-004）。
- **17Lands 合规/可达性（4A-1 实测）**：17Lands 官方 Usage Guidelines 不鼓励自动抓取 API、要求新系列 12 天 embargo 与可见署名；本机网络实测无法直连 17Lands（TLS 失败），且接口可能返回 HTTP 200 但指标全 `null`。因此 4A 评分同步是**显式触发 + 7 天 TTL + 单飞 + 失败不覆盖缓存 + 全 null 拒绝落库 + embargo 硬约束（`force` 不绕过）**；是否改为离线评分快照/取得授权由 Neon + 用户后续裁定（ADR-004）。自动后台拉取不在 4A 范围。
- **4A 实施进度**：4A-1、4A-2、4A-3 已合入 `develop` 并通过独立代码审查；4A-3 的实机反馈（#57 热区/威胁展示/卡图重试、#58 焦点跟随）修复已合入，当前等待用户实机复核。4A-4 已用用户真实 TRK Quick Draft（42 抓）脱敏 fixture 实现：`EventJoin` 建立 session、每 pick 包序/选择/候选包幂等落库、完成时写 42 张 picked pool；schema v2 唯一索引保证日志重叠/重复回放不重复。当前仅覆盖 Quick Draft（`BotDraft`）真实样本；Premier Draft / Sealed（`Draft.Notify` / `EventPlayerDraftMakePick`）尚无真实样本，保持 sample-gated，抓到后再按独立 Issue 扩展。
- **4B-1 实施进度（Issue #96 Mutual Go）**：已合并（PR #100）并经用户实机验收。离线管线仅抓 MTGTop8（`Crawl-delay: 5`、≤280 请求/周），产出 `meta-data` 分支静态 JSON；客户端启动仅静默检查 manifest，4B-2 起对局内按当前赛制懒拉单文件（DevTools「立即更新」仍可显式拉全部 5 个赛制）；SQLite v3 `meta_snapshots` 单表、7 天 stale、24h 检查/失败退避、自定义 manifest URL。5 赛制：`standard/pioneer/historic`（direct）、`historic_brawl`（proxy，sample-gated）、`timeless`（none，Issue #97 调研）；Standard Brawl 已移除。
- **4B-2 实施进度（Issue #96 Mutual Go）**：已合并（PR #101）。`engine/archetype_matcher.rs` 按 Meta `metaShare` + 单卡 `inclusionRate` 计算归一化 Top-3 与 0.20 自动选择阈值；`engine/constructed_threats.rs` 输出现有 battlefield/stack 威胁、开放费用互动、未见核心威胁（mainboard ≥0.40 / BO3 备牌 ≥0.25）与 Brawl 指挥官色组 staples；`opp_tracker` 记录粘性对手指挥官，`MatchState` 仅只读暴露；`ThreatService` 从本地 Meta 缓存构建构筑上下文、支持手动原型锁定（每局重置），`MatchService` 在构筑对局开始时懒拉当前赛制并刷新快照。
- **4B-3 实施进度（Issue #96 Mutual Go）**：悬浮窗 `ThreatTricksSection` 对构筑/争锋放开渲染；顶部 Top-3 原型候选条（名称 + 置信度，点击锁定/再点恢复自动）；备牌交互中文「备」/英文 `Side` 徽标；来源署名区分 17Lands / Meta 快照（direct/proxy）；Dashboard 设置页复用 `MetaSnapshotPanel` 提供快照状态、立即更新与自定义 URL；DevTools 增加构筑、BO3 备牌、争锋 Staples 三个 Mock 场景。4B-3 完成后由用户实机验收并关闭 #96。
- **轮抓/现开落库（4A-4）真实样本约束**：Quick Draft 已用真实日志 fixture 覆盖；`Player.log` 只保留完全脱敏/裁剪后的 fixture（UUID 替换、删除 cosmetics/styles），原始 `Player.log` 不入库。若 app 在轮抓中途启动（错过 `EventJoin` 响应），该场 session 不会被补建；Premier Draft / Sealed 解析待真实样本另开 Issue。
- **Dashboard 子栏目信息架构**：四个子栏目的具体视觉与信息架构待 Phase 4B（Meta）与 Phase 5（战绩/组牌/账号）落地后集中敲定；4A 期间只在调试台提供只读观察槽。
- **卡图缺图自恢复（Issue #57）**：卡牌元数据已缓存但本地图缺失时，前端按有限次退避自动重试（新对局/手动触发重置）；Dashboard「同步」面板提供「重试缺失卡图」入口（同时清理 Rust 短 TTL 负缓存）。断网恢复后无需重启即可补图；源站确实无图的卡不做无限重试。
- **历史 P3 观察项**：Phase 2 审校遗留的悬停预览高度/DPI、启动并发水合边界、`follow_focus` 默认值等低优先项记录在 `reviews/`（只读历史）；后续改动触及时再逐项复核，不在此重复维护。
- **版本号**：`package.json`/`Cargo.toml` 暂不跟随 tag 更新（发布以 git tag 为准）；如需统一版本号另开 Issue。
