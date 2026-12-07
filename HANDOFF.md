# `mtga-tracker` 工程交接与独立审查指南 (`HANDOFF.md`)

> 本文档面向接手后续阶段（Phase 3–6）开发的 Coding Agent，以及用于 **Antigravity / 网页端 Gemini 等外部模型做零信任独立代码审查**。完整需求与设计蓝图见 [`docs/mtga_tracker_spec.md`](docs/mtga_tracker_spec.md)，项目红线见 [`AGENTS.md`](AGENTS.md)。
>
> **2026-12-07 迁入独立项目**：本仓库从 `MTGA-Coach` 单体仓库抽出 Tauri 客户端单独演进，历史从 Phase 3a 提交开始。Python 参考实现（`client/`）、FastAPI 后端（`server/`）与旧文档仍在原仓库，Phase 5 联调前需迁入或远程调用。

---

## 1. 当前施工进度总览

| 阶段 | 状态 | 独立审计轮次 | 已验证构建与测试结果 |
|---|---|---|---|
| **Phase 1**：工程脚手架、Seed 种子、`.mtga` 只读解析与三层混合建库 | ✅ **已完成** | `dsh` Round 5 **Go** | `phase1_pipeline.rs` **11 passed**, 1 ignored（`--ignored` 实机 MTGA 测试同步实测通过：1092 系列 / 20614 张卡 / 5587 异画映射） |
| **Phase 2**：Mock 驱动 HDT+Firestone 悬浮窗 UI 与 Win32 高 DPI 穿透 | ✅ **已完成**（2026-12-07 用户实机 `pnpm.cmd tauri dev` 终验放行） | 初版 Round 3 **Go**；视觉三项修复 pass Round 2 **Go** | `tsc --noEmit && vite build` 通过；`phase2_overlay.rs` **5 passed**；`python -m unittest discover -s tests -v` **24 passed** |
| **Phase 3a**：`log_parser` 尾追 + `engine` GRE 状态机 + 离线回放测试 | 🚧 **待独立审查**（单子见 `reviews/phase3/review-round-1.md`） | — | `log_replay.rs` **19 passed**；`cargo test` 19 单测 + 19 回放 + 11 Phase 1（1 ignored）+ 5 Phase 2 全绿 |
| **Phase 3b**：`overlay:match_update` IPC 与前端真数据接线 | ⏳ 待 3a 放行后施工 | — | — |
| **Phase 4–6**：17Lands/威胁评估、账号与 Ed25519、轮抓复盘与打包 | ⏳ 待施工 | — | — |

> **2026-12-07 横切变更**：① 界面语言与卡牌语言彻底隔离——`getDisplayFrontName` 参数收紧为 `"zh" | "en"`，`CardBar`/`BombAlertToast`/`DraftCardOverlays`/`OpponentPanel`/`CardHoverPreview`/查卡结果全部改读 `preferredArtLang`，`t(...)` 仍只服务 UI 标签；② 旧版 PySide6 展示层归档至 `legacy/pyside6-client/`，`client/` 仅保留 `data/ml/licensing/log` 引擎层（`server/` 仍依赖，勿再拆）。
>
> **刚完成的 Phase 2 视觉修复（Round 2 Go）**：
> 1. **中文防裁切**：`CardBar` 保留 28px 行高与 `Inter, "Segoe UI"` 在前、`PingFang SC / Noto Sans SC / HarmonyOS Sans SC / Microsoft YaHei UI / Microsoft YaHei` 在后的回退字体栈，并以 `leading-[1.35] py-[1px]` 替代 `leading-none`。
> 2. **跨窗口中英切换**：Rust 新增 `AppPreferences` 落库与 `app:preferences_changed` 广播，`settingsStore.ts` 接入序列化队列与回声防抖；Dashboard 与 Overlay 可即时同步切换中文/英文界面及卡图（并在中文界面看英文图时自动附带简体中文规则补全条）。
> 3. **实卡图水合与静止悬停保活**：`src/mock/mockData.ts` 全部替换为 `zh_oracle_cache.json` 中真实存在的 **30 张 `ECL` 实卡**（含 5 张双面牌及真实规则文本），`matchStore`/`draftStore` 自动批量调用 `lookup_card` 缓存本地图片，Direct `<img>` 渲染 `art_crop`，`hoverStore.ts` 通过 `lastCursorPoint` + 微任务反注销检测避免悬停时刷新卡图丢失预览。

---

## 2. 已落地模块与文件索引

### 2.1 Rust 后端 (`mtga-tracker/src-tauri/`)

| 路径 | 职责摘要 |
|---|---|
| `src/lib.rs`, `src/main.rs`, `app.manifest` | Tauri v2 双窗口初始化、Per-Monitor DPI v2、`Alt+L` 全局热键（250ms 防抖）、单实例守卫（重复启动拉起已有 dashboard 而非抢 WebView2 目录）、关主窗口即 `exit(0)` 释放 overlay/WebView2、17 个 IPC 命令注册 |
| `src/state.rs`, `src/commands/{mod,overlay,sync,system,settings}.rs` | 全局 `AppState`（paths/db/sync/overlay/inference）+ 按领域拆分的 IPC 命令层（17 条命令与拆分前逐字节一致） |
| `src/config.rs` | 应用目录解析（`mtga_tracker.sqlite`、`cache/images/{crop,zhs,en,back}`、`logs/`）、Steam VDF 与 MTGA 安装/BepInEx/Player.log 健康检查 |
| `src/models.rs`, `src/error.rs`, `src/traits.rs` | `AppError`、卡牌/对局/轮抓/悬浮窗/偏好 IPC 结构体、`OverlayPlatform`/`CardDataProvider`/`InferenceProvider` Trait |
| `src/db/schema.sql`, `src/db/mod.rs`, `src/db/repo.rs` | `PRAGMA user_version` 迁移、Seed 导入、`cards`/`alt_to_base`/`app_settings` CRUD |
| `src/log_parser/{mod,tokenizer,watcher,events}.rs` | 括号平衡 JSON 提取（引号/转义感知）、`Player.log` 增量尾追（偏移量、重启截断、跨轮 partial 行、4MB 单行上限）、房间/`ConnectResp`/GRE 消息与 `ObjectIdChanged` 注解解码 |
| `src/engine/{mod,format,match_state,probability}.rs` | 赛制分类（返回 i18n key 而非本地化文案）、GRE 状态机（`ConnectResp` 先行、血缘去重、守恒计数、先手/胜负归档）、超几何抽牌概率 |
| `tests/log_replay.rs` + `tests/fixtures/player_log_ai_bot_match.log` | 19 个离线回放用例：真实日志脱敏片段、`ConnectResp` 先行、Bo3 换备重载、`ObjectIdChanged` 弹回、Brawl 指挥官区、截断重放、胜负归档 |
| `src/logging.rs` | 滚动日志文件写入 + Token/Bearer/JSON/KV/Cookie 多模式脱敏拦截 |
| `src/sync/mtga_db.rs`, `mtgch.rs`, `scryfall.rs`, `image_cache.rs`, `mod.rs` | 三层混建：Layer 1 只读 `.mtga`（`?mode=ro`、`AltToBasePrintings`、`Order_MythicToCommon`、`Order_ColorOrder`、BepInEx `Localizations_jaJP`）→ Layer 2 `mtgch.com` → Layer 3 Scryfall；魔数校验与原子写盘 |
| `src/overlay/win32.rs`, `manager.rs` | Win32 `FindWindowW` / `WS_EX_TRANSPARENT` + `WS_EX_NOACTIVATE`、30Hz 光标轮询与热区穿脱、焦点跟随状态机（`follow_focus` Phase 2 默认 `false`）、16:9 安全视口、布局/校准/偏好持久化（已不再承载 IPC 命令） |
| `capabilities/default.json`, `capabilities/overlay.json`, `tauri.conf.json` | 最小权限控制（`overlay` 仅授予 `core:event:default`，`assetProtocol` 限定 `$APPDATA/cache/images/**`） |
| `tests/phase1_pipeline.rs`, `tests/phase2_overlay.rs` | Phase 1 管线与合成 `.mtga`/HTTP 测试（11+1）；Phase 2 穿脱矩阵、DPI、状态机、校准与偏好持久化测试（5） |

**SQLite `app_settings` 已用 Key**：
- `draft_grid_calibration`（`DraftGridCalibration` JSON）
- `overlay_layout_config`（`OverlayLayoutConfig` JSON）
- `app_preferences`（`AppPreferences { locale, preferredArtLang }` JSON）

### 2.2 前端与共享状态 (`mtga-tracker/src/`)

- **核心层**：`types/tracker.ts`、`lib/tauri.ts`（含 `convertFileSrc` 封装及非 Tauri 浏览器降级）、`i18n/{index.ts,zh.json,en.json}`、`styles/globals.css`、`mock/mockData.ts`（含 `sortPackCardsMtgaOrder`、`mergeHydratedCard`）
- **Zustand Stores**：
  - `stores/settingsStore.ts`（跨窗口语言/卡图偏好同步队列）
  - `stores/layoutStore.ts`（16:9 `computeSafe16By9Viewport`、编辑态、`follow_focus`、`cardScale` 防抖保存）
  - `stores/matchStore.ts` & `stores/draftStore.ts`（Mock 数据驱动与 `hydrateMockCards` 实卡图片渐进加载）
  - `stores/hoverStore.ts`（优先级 `trick(3) > threat(2) > draft/match(1)` + 静止悬停保活）
  - `stores/hotzoneStore.ts`（微交互热区同步上报至 Rust，上限 16 个 / `420×96`）
- **组件与窗口**：
  - `components/card/{colorStyle.ts,ManaCost.tsx,CardBar.tsx,CardHoverPreview.tsx}`
  - `components/overlay/{DraggableOverlayPanel,PlayerDeckPanel,OpponentPanel,BombAlertToast,LimitedTricksWidget,DraftCardOverlays,DraftBriefPanel}.tsx`
  - `components/dashboard/{DashboardHeader,DashboardFooter,ErrorBanner,CardImageSlot,StatusRow,StatTile}.tsx`（从 Dashboard 外壳拆出的展示件）
  - `pages/{MockConsolePanel,CardLookupPanel,SyncPanel,HealthCheckPanel}.tsx`（原 942 行 `DashboardApp.tsx` 拆出的四个 section，最大 283 行）
  - `windows/{DashboardApp.tsx,OverlayApp.tsx}`（DashboardApp 现为 148 行外壳：状态编排 + Header / ErrorBanner / 四个 panel / Footer；`main.tsx` 的 import 不变）

---

## 3. 已知非阻塞 P3 观察项（可在 Phase 3+ 顺手打磨）

以下 5 项来自 `dsh` Round 2 审校，**不阻塞 Phase 2 放行**，建议后续阶段顺带优化：
1. **`CardHoverPreview` 高度估算与 21:9 横向钳制**（`src/components/card/CardHoverPreview.tsx`）：当前 `estimatedHeight` 固定 `372 / 418`，若同时显示中文补充规则条 + 限制赛评分条，在接近窗口底部时底部可能略微贴边裁切；此外横向现钳制在 `safeViewport` 内，在 21:9 带鱼屏且面板放在左右边缘黑边区时预览会略微向中间缩进。
2. **`hoverStore` 列表重排锚点更新**（`src/stores/hoverStore.ts`）：相同 `id` 与同一 `card` 对象在列表滚动/高度变化时 `hitTestHoverAtPoint` 会 early-return，待滚动场景增加时可比较 `anchorRect` 偏移。
3. **启动并发水合边界**（`src/stores/settingsStore.ts`、`src/stores/layoutStore.ts`）：极窄窗口期（另一窗口在启动初始化 await 返回前发出偏好事件，或自编辑回声与下一次快速拖拽重叠）已基本通过 `localPrefsRev`/`pendingSaveCount` 缓解，后续如需严格无竞态可引入单调版本号。
4. **`follow_focus` 默认值策略**：Phase 2 离线 Mock 验收期为了在未启动 MTGA 时方便直接在 Dashboard 点击“打开悬浮窗”预览，默认将 `OverlayLayoutConfig::follow_focus` 设为 `false`（用户可勾选启用）。Phase 3 接通真实 MTGA 进程与日志流后，可按 [`docs/mtga_tracker_spec.md`](docs/mtga_tracker_spec.md) §4.2 评估是否对新安装用户默认开启或结合首次运行态平滑处理。
5. **Win32 DPI 实机单测补充**：`phase2_overlay.rs` 对高 DPI 归一化坐标变换与状态机有单测，但 `GetCursorPos` / `GetDpiForWindow` 为 Windows Win32 FFI，主要依靠实机多屏验证。

---

## 4. Phase 3 施工记录与下一步

### 4.1 已完成（Phase 3a，待独立审查）

用户已于 2026-12-07 实机 `pnpm.cmd tauri dev` 终验放行 Phase 2。Phase 3a 按 [`docs/mtga_tracker_spec.md`](docs/mtga_tracker_spec.md) §6.1 落地：

1. `src-tauri/src/log_parser/` —— `tokenizer.rs`（括号/引号/转义感知提取）、`watcher.rs`（偏移量尾追、重启截断、跨轮 partial 行、4MB 单行上限）、`events.rs`（房间事件、`ConnectResp` 卡组、GSM `zones`/`gameObjects`/`annotations`/`diffDeletedInstanceIds` 解码）。
2. `src-tauri/src/engine/` —— `format.rs`（赛制分类返回 i18n key，不落本地化文案）、`match_state.rs`（`ConnectResp` 先行保护、`ObjectIdChanged` 血缘去重、守恒计数、先手/胜负、`my_outside_library`）、`probability.rs`（超几何概率）。
3. `src-tauri/tests/log_replay.rs` 8 例 + `tests/fixtures/player_log_ai_bot_match.log`（真实日志第 300–460 行脱敏片段，已去除玩家名与 userId）。

验证：`cargo test` → 19 单测 / 19 回放 / 11 Phase 1（1 ignored）/ 5 Phase 2，全绿。

### 4.2 待做（Phase 3b，需 3a 审查放行）

1. 后台线程按 200–300ms 节流广播 `overlay:match_update`（只带 grpId 与计数，不带本地化文案）。
2. `matchStore.ts` 增加真数据模式与 Mock 开关；卡面经既有 `lookup_card` 水合；补 `format.*` i18n 词条。
3. 完赛摘要写入 `matches` 表（表结构 Phase 1 已就绪，接 `db/repo.rs`）。
4. 实机一局零漂移目测。
5. **批量水合**：新增 `lookup_cards_batch` 命令替代前端 `hydrateMockCards` 的「循环单卡 `lookup_card`」（冷缓存 19 张卡会打到 19 次 IPC + 每卡最多 4 次下载），由 Rust 侧统一批处理、去重并复用缓存。

### 4.3 本轮已知取舍（审查时请一并质疑）

- **赛制标签不出 Rust**：Python 参考实现直接返回中文标签；Rust 只返回 `format_key`（如 `constructed.traditional_bo3`），由前端按 `locale` 渲染——延续上一轮界面/卡牌语言隔离，3b 需补 i18n 词条。
- **牌库余量只按 grpId 扣减**：Python 还有「同名不同印制」兜底扣减（需查 DB），本轮未做，留到 3b 接 `repo` 时处理。
- **未落库**：`MatchState` 目前仅内存态。

---

## 5. 开发与验收命令速查（Windows PowerShell 5.1）

> **Shell 注意**：Windows PowerShell 5.1 不支持 `&&` / `||`，请用分号 `;` + 检查 `$LASTEXITCODE`；npm/pnpm 必须写 `.cmd` 后缀。

```powershell
# 1. 启动 Tauri 双窗口桌面开发态（在本项目根目录）
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm.cmd tauri dev

# 2. 前端类型检查与生产构建
pnpm.cmd run typecheck; if ($LASTEXITCODE -eq 0) { pnpm.cmd run build }

# 3. Rust 编译检查与全量测试
cd src-tauri
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo check; if ($LASTEXITCODE -eq 0) { cargo test -- --nocapture }

# 4. 收尾体检（Phase 提交前必须跑通）
python tools\check_layout.py . --fix --yes
python tools\arch_guard.py .
git status
```

> Python 侧红线（`python -m unittest discover -s tests`）属于旧仓库 `MTGA-Coach`，本项目不再包含。

> **架构审查**：`python tools\arch_guard.py .` 读取 `tools/arch_rules.json` 的声明式规则（文件存在性 / 单文件行数 / 禁止模式 / 模块依赖边界 / JSON 配置断言），并自动加载 `tools/rules/*.py` 插件（契约见 `tools/rules/README.md`）。
> **提交门禁**：每个 Phase 提交前必须跑通；除已登记在 `baseline` / `baseline_caps` 的既有欠账外不允许 FAIL，**严禁新增违规或突破既有行数封顶**。加 `--strict` 时 P3 警告也算失败。
> **当前状态（Step 2 整改后）**：`0 FAIL / 1 WARN / 3 DEBT`。唯一 WARN 是 `PORT-001`（`tauri.conf.json` 的 `pnpm.cmd`，Windows 下暂留）；3 条 DEBT 是 `SIZE-002` 的三个 Rust 大文件，均在 `baseline_caps` 封顶内，只降不增。`FILE-001`、`SEC-003`、`ARCH-002`、`SIZE-001` 已全部转绿。

> **启动报错排查（`WebView2 error 0x800700AA` / `0x8000FFFF`）**：
> 1. 先排除残留实例：`Get-Process mtga-tracker` 应为空；`tauri-plugin-single-instance` 已把二次启动变成「聚焦已有 dashboard」，关主窗口也会 `exit(0)`。
> 2. 仍失败就查 **事件查看器 → `Microsoft-Windows-CodeIntegrity/Operational`** 的 **3033** 事件。本机实测到过一次：`msedgewebview2.exe` 尝试加载第三方输入法的注入模块（`C:\Program Files\DoubaoIME\bootstrap\ImeWatchdog.exe`）被 WDAC 策略拦截（日志原文 "did not meet the Microsoft signing level requirements"），Chromium 随即在 `msedge_elf.dll` 以 `0x80000003`（STATUS_BREAKPOINT）崩溃——在 Tauri 侧表现为「failed to create webview」。**这与项目代码无关**，处置办法是退出/卸载该注入软件，或调整对应的应用控制策略。
> 3. 用普通终端启动（受限/沙箱终端会额外放大问题）；直接双击或经 `explorer` 启动可绕开终端自身的令牌限制。

---

## 6. 独立代码审查提示词模板（可直接发给 Antigravity / 网页端 Gemini）

本轮审查单已生成：[`reviews/phase3/review-round-1.md`](reviews/phase3/review-round-1.md)。把该文件路径交给审查 Agent 即可，它会在文件末尾的「审查反馈」区填写结论，我方在「被审方回应」区逐条答复。

若使用网页端 Gemini 或另一位独立 Agent 进行只读 Code Review，也可附上当前 Git commit diff 或目标文件并直接粘贴以下提示词：

```markdown
你是一位零信任、只读的资深工程审计员。请严格对照仓库中的 `AGENTS.md`、`docs/mtga_tracker_spec.md` 与 `HANDOFF.md`，对当前 Phase（例如 Phase 3）的改动做独立审查（不要修改任何文件）。

请重点核查以下红线与常见陷阱：
1. 合规与依赖边界：与 MTGA 交互是否 100% 严格只读（Player.log、?mode=ro 打开 .mtga）；是否无任何个人路径（如特定用户名、盘符）、无 `_v2`/`_final` 文件、无私钥/数据库/运行时缓存提交。
2. 状态机与并发正确性：GRE `ConnectResp` 先行与延迟乱序、ObjectId 血缘去重、日志重启截断重置、IPC 节流与前端 async 竞态/回声闭环。
3. Windows DPI 与穿透安全性：overlay 无 focus 窃取、`WS_EX_TRANSPARENT` 四态穿脱矩阵、热区边界校验、前端 Unicode 路径与 CJK 排版裁切。
4. 测试真实性：测试是否覆盖真实边界而非只测 happy path，是否存在跳过断言或未清理的编译告警。

输出格式：
- 给出明确结论：**Go**（无 P1/P2）或 **Hold**（存在 P1/P2）。
- 按 P1（阻塞/安全/崩溃/数据损坏）、P2（功能/状态机/DPI 缺陷）、P3（非阻塞改进建议）分级列出发现，每条必须给出精确的 `文件路径:行号` 证据与最小修复方案。
```
