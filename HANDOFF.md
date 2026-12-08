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
| **Phase 3a**：`log_parser` 尾追 + `engine` GRE 状态机 + 离线回放测试 | 🚧 **待独立审查**（单子见 `reviews/phase3/review-round-1.md`） | — | `log_replay.rs` **20 passed**；`cargo test` 25 单测 + 20 回放 + 11 Phase 1（1 ignored）+ 5 Phase 2 全绿 |
| **Phase 3b**：`MatchService` 实时推送、批量水合与完赛落库 | ✅ **代码审查 Go（`c8a2e66` 对端签字）**，待实机一局终验 | 规格 v4 Round 4 **Go**；实现审查两轮：`reviews/phase3/phase3b-code-review-response.md` → 终审签字 `reviews/phase3/phase3b-code-review-signoff.md` | `cargo test` 26 单测 / 20 回放 / 11 Phase 1（1 ignored）/ 5 Phase 2 / **5 Phase 3b**；`check:all` 0 FAIL、1 既有 WARN、3 条封顶内 DEBT |
| **Phase 3c**：实机反馈修复（3c-1 数据正确性 → 3c-2 面板架构 → 3c-3 交互/托盘 → 3c-4 轮抓预览） | ✅ **3c-1 / 3c-2 / 3c-3 / 3c-4 全部完成**（2026-12-08），待实机复测 | Neon 裁决 D1–D8 全批准；3c-3 六问 Q1–Q6 全批准（`reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md`） | `cargo test` 73 项（72 passed / 1 ignored）；`check:all` 0 FAIL、1 既有 WARN、3 条封顶内 DEBT；build 328.47 kB；详见 `reviews/phase3/phase3c-implementation-report.md` |
| **Phase 3d**：实机复测修复与客户端体验（3d-1 闪烁/显示与可拖 / 3d-2 交互热区与对手信息 / 3d-3 外观与客户端重构） | 🚧 **3d-1 / 3d-2 已完成**，3d-3（OverlayAppearance + Dashboard 四导航 + 开发者模式）进行中 | Neon Phase 3d 裁决（`reviews/phase3/exchange/inbox/2026-12-08-neon-3d-design-reply.md`） | `cargo test` 73 项（72 passed / 1 ignored）；`check:all` 0 FAIL；build 324.20 kB |
| **Phase 3e**：实机回归修复 + 自动化门禁（R1 抽牌提示 / R2 解锁消失 / R3 hover 越界 / R4 坟场热区与兄弟位移 / R5 穿透抖动） | ✅ **已完成**（2026-12-08），待实机复测 | Neon 裁决 D-R1~D-R7 + 两份零依赖脚本全部转绿；`check:all` 已含 vitest 单测 | `debug_phase3e_verify` **6/6**；`arch_guard` 违规 0；`test:unit` 3 passed；`cargo test` 73 项（72 passed/1 ignored）；`check:all` 0 FAIL；build 326.98 kB；详见 `reviews/phase3/phase3e-implementation-report.md` |
| **Phase 3f**：实机精修（F1 HDT 抽牌动效 / F2 卡图水合与重试 / F3 外部 hover 门控 / F4 热区上限与对方牌库 / F5 取消等待栏） | ✅ **已完成**（2026-12-08），待实机复测 | Neon Phase 3f 精修指令 + `debug_phase3f_verify.py`（独立复核修正其 F3 负索引 bug） | 3f 脚本 **6/6**、3e 脚本 **6/6**；`cargo test` 75 项（74 passed/1 ignored）；`check:all` 0 FAIL；build 326.03 kB |

| **Phase 3g**：热修（H1 悬浮卡图闪现 / H2 对方牌库漏法术瞬间 / H3 移除坟场放逐显示 / H4 按类型分类+固定排序） | ✅ **已完成**（2026-12-08），待实机复测 | Neon Phase 3g 热修指令（独立复核：H1 根因成立、H2 过滤条件实锤、H3 自检脚本随产品同步） | 3e/3f 自检 **6/6**；`cargo test` 76 项（新增对手坟场回归单测）；`check:all` 0 FAIL；build 325.70 kB；详见 `reviews/phase3/phase3g-implementation-report.md` |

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
| `src/lib.rs`, `src/main.rs`, `app.manifest` | Tauri v2 双窗口初始化、Per-Monitor DPI v2、`Alt+L` 全局热键（250ms 防抖）、单实例（二次启动聚焦 dashboard）、关窗即 `shutdown + exit(0)`、19 个 IPC 命令注册 |
| `src/state.rs`, `src/commands/{mod,overlay,sync,system,settings,match_cmd}.rs` | 全局 `AppState`（paths/db/sync/overlay/inference/match_service/shutdown）+ 按领域拆分的 IPC 命令层（19 条命令） |
| `src/services/match_service.rs` | Phase 3b 核心：250ms 独立 OS 线程尾追 `Player.log`、`restarted` 全量重置、`manual_open_mana` 唯一所有者、节流广播 `overlay:match_update`、`MatchRecord` 组装与 `upsert_match` 幂等落库、异画/同名余量兜底（§2.4） |
| `src/commands/match_cmd.rs` | `lookup_cards_batch`：去重/250 上限/未知 id 返回 `card: None`，首帧只查本地缓存，缺图后台三并发补并广播 `cards:images_hydrated`（统一 `CardLookupItem` 载荷） |
| `src/config.rs` | 应用目录解析（`mtga_tracker.sqlite`、`cache/images/{crop,zhs,en,back}`、`logs/`）、Steam VDF 与 MTGA 安装/BepInEx/Player.log 健康检查 |
| `src/models.rs`, `src/error.rs`, `src/traits.rs` | `AppError`、卡牌/对局/轮抓/悬浮窗/偏好 IPC 结构体、`OverlayPlatform`/`CardDataProvider`/`InferenceProvider` Trait |
| `src/db/schema.sql`, `src/db/mod.rs`, `src/db/repo.rs`, `src/db/match_repo.rs` | `PRAGMA user_version` 迁移、Seed 导入、`cards`/`alt_to_base`/`app_settings` CRUD；`match_repo` 负责 `MatchRecord`/`upsert_match`（冲突不覆写 `played_at`）/`get_cards_batch`（含 alt→base 归一化）/`count_matches`/`get_match` |
| `src/log_parser/{mod,tokenizer,watcher,events}.rs` | 括号平衡 JSON 提取（引号/转义感知）、`Player.log` 增量尾追（偏移量、重启截断、跨轮 partial 行、4MB 单行上限）、房间/`ConnectResp`/GRE 消息与 `ObjectIdChanged` 注解解码 |
| `src/engine/{mod,completed,format,match_state,probability}.rs` | 赛制分类（返回 i18n key 而非本地化文案，未知为无前缀 `unknown`）、GRE 状态机（`ConnectResp` 先行、血缘去重、守恒计数、先手/胜负归档）、`CompletedMatch`（含 room `matchId`）、`drain_completed_matches()` 队列、超几何抽牌概率 |
| `tests/log_replay.rs` + `tests/fixtures/player_log_ai_bot_match.log` | 20 个离线回放用例（含 `matchId` 捕获与队列消费一次性断言）：真实日志脱敏片段、`ConnectResp` 先行、Bo3 换备重载、`ObjectIdChanged` 弹回、Brawl 指挥官区、截断重放、胜负归档 |
| `src/logging.rs` | 滚动日志文件写入 + Token/Bearer/JSON/KV/Cookie 多模式脱敏拦截 |
| `src/sync/mtga_db.rs`, `mtgch.rs`, `scryfall.rs`, `image_cache.rs`, `mod.rs` | 三层混建：Layer 1 只读 `.mtga`（`?mode=ro`、`AltToBasePrintings`、`Order_MythicToCommon`、`Order_ColorOrder`、BepInEx `Localizations_jaJP`）→ Layer 2 `mtgch.com` → Layer 3 Scryfall；魔数校验与原子写盘 |
| `src/overlay/win32.rs`, `manager.rs`, `poll_loop.rs` | Win32 `FindWindowW` / `WS_EX_TRANSPARENT` + `WS_EX_NOACTIVATE`、焦点跟随状态机（`follow_focus` Phase 2 默认 `false`）、16:9 安全视口、布局/校准/偏好持久化；33ms 轮询循环已抽至 `poll_loop.rs` 并接入 `shutdown: Arc<AtomicBool>`（`manager.rs` 由 897 行降到 677 行） |
| `capabilities/default.json`, `capabilities/overlay.json`, `tauri.conf.json` | 最小权限控制（`overlay` 仅授予 `core:event:default`，`assetProtocol` 限定 `$APPDATA/cache/images/**`） |
| `tests/phase1_pipeline.rs`, `tests/phase2_overlay.rs`, `tests/phase3b.rs` | Phase 1 管线与合成 `.mtga`/HTTP 测试（11+1）；Phase 2 穿脱矩阵、DPI、状态机、校准与偏好持久化测试（5）；Phase 3b 幂等落库、批量查卡（含 alt→base）、异画/同名余量兜底、27 个 `format.*` i18n 覆盖与 `unknown` 无前缀回归（5） |

**SQLite `app_settings` 已用 Key**：
- `draft_grid_calibration`（`DraftGridCalibration` JSON）
- `overlay_layout_config`（`OverlayLayoutConfig` JSON）
- `app_preferences`（`AppPreferences { locale, preferredArtLang }` JSON）

### 2.2 前端与共享状态 (`mtga-tracker/src/`)

- **核心层**：`types/tracker.ts`（含 `MatchLiveSnapshot`/`MatchLiveCardCount`/`CardLookupItem`）、`lib/tauri.ts`（`lookup_cards_batch`、`overlay:match_update`、`cards:images_hydrated` 及非 Tauri 浏览器降级）、`lib/matchAdapter.ts`（Phase 3b 单向适配层：`MatchLiveSnapshot → MatchOverlayState`，占位 `CardMeta`、明/暗手牌槽、手动/自动费用），`i18n/{index.ts,zh.json,en.json}`（含 27 个嵌套 `format.*` 与 `overlay.waitingForMatch`）、`styles/globals.css`、`mock/mockData.ts`（含 `sortPackCardsMtgaOrder`、`mergeHydratedCard`）
- **Zustand Stores**：
  - `stores/settingsStore.ts`（跨窗口语言/卡图偏好同步队列）
  - `stores/layoutStore.ts`（16:9 `computeSafe16By9Viewport`、编辑态、`follow_focus`、`cardScale` 防抖保存）
  - `stores/matchStore.ts`（`dataMode: live|mock` + 派生只读 `matchState`、`cardCache` 批量水合去重、`limitedRating` 合并保护、Mock 动作自动切 mock 模式）& `stores/draftStore.ts`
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

验证：`cargo test` → 25 单测 / 20 回放 / 11 Phase 1（1 ignored）/ 5 Phase 2，全绿。

### 4.2 已完成（Phase 3b，2026-12-08）

规格 [`docs/phase3b_spec.md`](docs/phase3b_spec.md) v4 经双 Agent 四轮审查后 Round 4 **Go**（[`reviews/phase3/review-phase3b-round-4.md`](reviews/phase3/review-phase3b-round-4.md)），按 6 步落地：

1. **`engine`**：`CompletedMatch` 增加 `match_id`（在 `current_match_id` 被清空前捕获）、`Serialize`、`pending_completed` 队列 + `drain_completed_matches()`/`match_id()`；`CompletedMatch` 拆至 `engine/completed.rs` 保住行数封顶（`match_state.rs` 950 ≤ 960）；`format.rs` 未知赛制 key 统一为无前缀 `unknown`。
2. **`overlay`**：33ms 轮询循环抽至 `overlay/poll_loop.rs` 并接入 `shutdown: Arc<AtomicBool>`（Acquire/Release）；恢复 `tauri-plugin-single-instance` 与「关 dashboard 即 `shutdown + app.exit(0)`」。
3. **`services/match_service.rs`**：250ms 独立 OS 线程尾追、`restarted` 全量重置（引擎/手动费用/计时/`inMatch:false` 帧）、`dropped_lines` 告警、`manual_open_mana` 唯一所有者（命令改写并即时广播）、节流 `app.emit("overlay:match_update")`、完赛 `MatchRecord` 组装（`deck_json`/`opp_cards_json`/WUBRG 色组）与幂等落库、异画/同名余量兜底（§2.4）。
4. **`db` + 命令**：`db/match_repo.rs` 承载 `MatchRecord`/`upsert_match`（冲突不覆写 `played_at`）/`get_cards_batch`（alt→base 归一化）/`count_matches`/`get_match`；`commands/match_cmd.rs` 的 `lookup_cards_batch` 去重、250 上限、未知 id 返回 `card: None`，后台三并发补图并广播 `cards:images_hydrated`（统一 `CardLookupItem`）。
5. **前端**：`matchAdapter.ts` 单向适配（占位 `CardMeta`、明/暗手牌槽、手动/自动费用、`formatKey` 前缀防御）；`matchStore` 双模式 + 派生只读 `matchState` + `cardCache`；两窗口注册/卸载 `onMatchUpdate`/`onCardsImagesHydrated`；`zh/en` 补齐 27 个嵌套 `format.*` 与 `overlay.waitingForMatch` 空态胶囊。
6. **验收**：`check:all` 0 FAIL（1 既有 PORT-001 WARN、3 条封顶内 DEBT，`manager.rs` 897→677、`repo.rs` 774→584）；`pnpm run build` 通过（JS 317.40 kB / CSS 72.04 kB hash 未变）；`cargo test` 66 项（65 passed, 1 ignored）。

**待实机终验（3c 版）**：1 局完整 MTGA 对局余量与抽牌率零漂移、`matches` 表落库 1 条（`remaining != initial`、`opp_cards_json` 非空）；**关闭 dashboard ＝ 最小化到托盘**（进程驻留），托盘「退出应用」或 Dashboard 顶栏「退出应用」才彻底退出且无残留；二次启动自动唤醒已有主面板。

### 4.3 本轮已知取舍（审查时请一并质疑）

- **赛制标签不出 Rust**：Python 参考实现直接返回中文标签；Rust 只返回 `format_key`（如 `constructed.traditional_bo3`），由前端按 `locale` 渲染（3b 已补齐 27 个 i18n 词条）。
- **和棋不落库**：引擎仅产出 `"win"`/`"loss"`，`result` 为空的完成帧不会生成摘要（和棋归属独立 issue #7）。
- **`game_number` 不落表**：仅在实时快照 `MatchLiveSnapshot.gameNumber` 展示，Phase 6 小局复盘再评估迁移。
- **`format_label` 列存 i18n key**：沿用 v1 表结构，Dashboard 读取时经 `t("format.<key>")` 渲染。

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
