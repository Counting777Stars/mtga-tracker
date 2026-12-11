# MTGA 记牌器与限制赛助手 — 工程架构与前端设计规范（v6.0 完整商业化执行版 · Coding Agent 执行手册）

> **文档定位**：本文档为面向 AI Coding Agent 的完整工程、商业化权限与前端设计规范（融合已验证的 MTGA 本地库、`mtgch.com` 中文源、17Lands 实时接口、GRE 血缘去重、多因素威胁评估、归一化轮抓坐标校准、Windows 高 DPI 防坑约束，以及三层渐进式 Free/Pro 权限与国际化账号认证体系）。
> **前端重构声明**：旧版 PySide6 的所有前端样式与实现（如玄曜星盘、强制启动 Auth Gate、粗糙旧版卡框、旧版弹窗）**全部废弃，严禁照搬**；所有悬浮窗与桌面主窗口均须严格按本规范的 **HDT + Firestone 暗黑磨砂设计系统** 重新构建。

## 1. 项目概述与核心原则

### 1.1 产品定位

一款面向《万智牌：竞技场》（MTG Arena）玩家的现代化桌面记牌器与限制赛智能助手，采用 **“游客免登录零阻力获客 → 免费账号体验转化 → Pro 订阅/激活码变现”** 的三层渐进式商业化架构：

* **游客层（免登录、100% 本地优先、零广告）**：全赛制对局内悬浮窗（HDT + Firestone 融合风格）、本地战绩与套牌管理、限制赛基础战术辅助（对手面板内嵌的开放费用威胁互动区、敌方高威胁单卡高亮、轮抓历史回放复盘）。

* **免费账号层（按需软登录）**：享有游客全部功能 + 内测期自动解锁全套 Pro（`MTGA_BETA_UNLOCK_ALL_PRO=true`）或正式期每月限量 Pro 体验额度 + 云端配置同步。

* **Pro 付费层（FeatureFlag + Ed25519 租约门控）**：无限次解锁 **AI 限制赛实时选牌推荐（推荐卡周高亮框选 + 卡顶评分角标 + 侧边简报）**、**轮抓/现开 40 张自动组牌工作台** 及 **LLM 套牌深度点评**，底层通过双引擎抽象同时支持本地启发式引擎与既有 FastAPI 云端推理服务。

### 1.2 核心设计原则

* **视觉融合（HDT 骨架 + Firestone 皮肤）**：对局内悬浮窗采用 HDT 式的极简克制与 28px 紧凑卡牌条排版；质感与交互采用 Firestone 式的现代暗黑磨砂、微弱边框阴影与细腻 CSS 动效。

* **零干扰游戏体验**：悬浮窗默认处于 `LOCKED` 穿透状态，绝不抢占游戏焦点；仅对极少数指定「微交互热区」（如互动挂件五色按钮）支持悬停瞬时点选；按 `Alt+L` 切换完整编辑/拖拽/校准模式。

* **双窗口职责分离**：游戏内悬浮窗（Overlay）仅承载对局/轮抓中 1 秒内需扫视的实时信息；战绩统计、套牌管理、40 张自动组牌工作台、轮抓回放复盘与账号安全中心全部放在独立桌面主窗口（Dashboard）。

* **双语无缝切换**：UI 文案、系列名、卡牌名称、Oracle 规则文本与卡图均支持 **中文（`zh-CN`）与英文（`en-US`）** 实时切换。

* **首发平台**：优先针对 **Windows 10/11**（Per-Monitor DPI v2 + Win32 API 穿透/客户区对齐/热区驱动），Rust 底层保留平台 trait 抽象以便后续扩展 macOS/Linux。

## 2. 技术栈与工程目录结构

### 2.1 技术选型与安全配置约束

| 层级 | 选型 | 关键说明与依赖 | 
| ----- | ----- | ----- | 
| **桌面壳与后端** | **Tauri v2 (Rust)** | `tauri-plugin-global-shortcut`、`tauri-plugin-fs`、`tauri-plugin-shell`；**必须在 `tauri.conf.json` 开启 `assetProtocol`（`scope: ["$APPDATA/cache/images/**"]`）** | 
| **Windows 原生控制** | **Win32 API (`windows` crate)** | Per-Monitor DPI v2、`WS_EX_TRANSPARENT`、`WS_EX_NOACTIVATE`、`GetDpiForWindow`、`GetCursorPos`、`GetClientRect/ClientToScreen` 与焦点监听 | 
| **本地数据库** | **SQLite (`rusqlite` / `sqlx`)** | 单文件本地存储（WAL 模式），同时支持只读模式（`?mode=ro`）读取 MTGA 官方 `.mtga` 数据库 | 
| **日志监听与网络** | **`notify` + `reqwest` + `flate2`** | `Player.log` 增量尾追；请求 `mtgch.com/api/v2`、17Lands、Scryfall 及既有 FastAPI 认证/推理服务 | 
| **认证与密钥安全** | **`ed25519-dalek` + `keyring` (DPAPI)** | 本地验证 Ed25519 签名的 24h `EntitlementLease`；`access_token` 经 Windows Credential Manager / DPAPI 加密存储，**严禁明文落盘** | 
| **前端框架** | **React 18+ & TypeScript (strict)** | Vite 构建；本地缓存卡图统一通过 `@tauri-apps/api/core` 的 `convertFileSrc()` 转换，**严禁直接把 Windows 盘符路径写入 `<img src>`** | 
| **样式与图标** | **Tailwind CSS + Lucide Icons + Mana Font** | `mana-font` 用于渲染标准 MTG 五色法术力与特殊符号 | 
| **状态管理与图表** | **Zustand + i18next + Recharts** | Zustand 管理对局/轮抓/账号权限实时状态；Recharts 用于法术力曲线、色组分布与胜率图表 | 

### 2.2 推荐目录结构

```
mtga-tracker/
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json               # 配置 overlay/dashboard 双窗口与 assetProtocol 图片目录授权
│   ├── resources/
│   │   └── seed/                     # 轻量名称映射 seed（zh_cards_cache/zh_sets_cache，不含规则文本）
│   ├── tests/
│   │   └── log_replay.rs             # 离线 Player.log 回放回归测试脚手架（防 MTGA 版本更新破坏解析）
│   └── src/
│       ├── main.rs / lib.rs
│       ├── config.rs                 # 应用配置与 MTGA（独立版/Steam/Epic）/ BepInEx 路径自动探测
│       ├── db/
│       │   ├── mod.rs                # SQLite 连接池、迁移与 Seed 种子初始化
│       │   ├── schema.sql            # 完整建表 DDL
│       │   └── repo.rs               # 卡牌、系列、战绩、轮抓/现开、17Lands 数据访问层
│       ├── sync/
│       │   ├── mtga_db.rs            # 只读解析 Raw_CardDatabase_*.mtga（含 AltToBasePrintings、原生排序字段与 BepInEx 汉化）
│       │   ├── mtgch.rs              # mtgch.com/api/v2 客户端（中文系列/卡名/Oracle/WebP卡图/DFC背面/ETag）
│       │   ├── scryfall.rs           # Scryfall API 兜底源（含 100ms 令牌桶限流）
│       │   ├── image_cache.rs        # 分层磁盘图片缓存（crop / zhs / en / back，原子写入）
│       │   └── seventeen_lands.rs    # 17Lands filters + card_ratings/data 实时拉取与多赛制合并缓存
│       ├── log_parser/
│       │   ├── watcher.rs            # Player.log 文件尾追、重启截断检测与 Detailed Logs 健康检查
│       │   ├── tokenizer.rs          # 多行 JSON 块边界提取
│       │   └── events.rs             # ConnectResp / GreToClient / MatchRoom / Draft / Sealed 事件解析
│       ├── engine/
│       │   ├── match_state.rs        # 全赛制状态机（GRE 血缘去重、守恒计数、先后手、胜负归档）
│       │   ├── threat_eval.rs        # 限制赛多因素威胁评分（S/A/B/C）与开放费用瞬间/闪现过滤排序
│       │   ├── draft_advisor.rs      # [Pro] 轮抓实时选牌评分（本地协同引擎 + 可选云端 /api/v1/draft/score）
│       │   └── deck_builder.rs       # [Pro] 轮抓/现开 40 张自动组牌与配地引擎（本地启发式 + 可选云端）
│       ├── licensing/
│       │   ├── mod.rs                # FeatureFlag 定义、Tier（guest/free/pro/beta）、Ed25519 验签与硬件指纹
│       │   ├── oauth_loopback.rs     # RFC 8252 本地 127.0.0.1 临时回调服务 + /poll 双保险轮询
│       │   └── api_client.rs         # 对接既有 FastAPI 认证/账号/设备/激活码/云端推理接口
│       └── overlay/
│           ├── win32.rs              # Windows DPI 归一化、16:9 安全视口、穿透、微交互热区与 30Hz 光标轮询
│           └── commands.rs           # 暴露给前端的 Tauri Commands
└── src/
    ├── main.tsx
    ├── types/                        # 与 Rust 对齐的 TypeScript 类型契约
    ├── stores/                       # Zustand stores（matchStore, draftStore, authStore, layoutStore, settingsStore）
    ├── i18n/                         # en.json, zh.json
    ├── mock/                         # 离线 Mock 对局、轮抓选牌与 40 张组牌数据
    ├── components/
    │   ├── common/
    │   │   ├── ProFeatureGate.tsx    # 统一 Pro 功能门控包装器（未登录引导登录、Free 引导激活 Pro）
    │   │   ├── AuthModal.tsx         # 按需软登录弹窗（邮箱+密码/OTP/找回密码 + Google 一键登录）
    │   │   └── HealthCheckBanner.tsx # 首次启动/环境异常自检条（Detailed Logs、MTGA 路径检测与一键指引）
    │   ├── card/
    │   │   ├── CardBar.tsx           # 核心 28px 融合风格卡牌条
    │   │   ├── CardHoverPreview.tsx  # 完整卡图悬停预览（支持双面牌并排 + 中文规则补充）
    │   │   └── ManaCost.tsx          # 基于 mana-font 的费用渲染器
    │   └── overlay/
    │       ├── PlayerDeckPanel.tsx   # 己方牌库 + 超几何抽牌率 + 地牌比
    │       ├── OpponentPanel.tsx     # 对手已出牌 + 手牌/放逐区状态 + S/A 高威胁高亮 + 内嵌威胁互动区
    │       ├── ThreatTricksSection.tsx # 内嵌 OpponentPanel：开放费用威胁互动区（折叠/自动展开 + 热区手动覆盖）
    │       ├── BombAlertToast.tsx    # 限制赛：S/A 级高威胁单卡顶部 3 秒微提示
    │       ├── DraftCardOverlays.tsx # [Pro] 轮抓卡周高亮框选（Top 1/2/3）+ 卡顶评分角标层（16:9 安全区对齐）
    │       └── DraftBriefPanel.tsx   # [Pro] 轮抓侧边简报（Top3 理由、色组分布、微缩曲线）
    └── windows/
        ├── OverlayApp.tsx            # 悬浮窗根组件（按游戏客户区坐标渲染对局挂件或轮抓框选/角标+简报）
        └── DashboardApp.tsx          # 桌面主窗口（自检条、战绩、套牌、三栏组牌工作台、三区轮抓回放、账号与安全中心、设置）

```

## 3. 视觉设计系统与全场景前端布局蓝图（HDT + Firestone 融合暗黑风）

### 3.1 Design Tokens（Tailwind 扩展配置）

| Token 名称 | 色值 / 规格 | 用途说明 | 
| ----- | ----- | ----- | 
| `--bg-overlay-panel` | `rgba(20, 22, 27, 0.86)` | 悬浮窗面板与角标底色（搭配 `backdrop-filter: blur(8px)`） | 
| `--bg-card-bar` | `#181A20` | 卡牌条底层深炭灰底色 | 
| `--bg-dashboard` | `#0F1115` | 独立桌面主窗口页面底色 | 
| `--bg-surface` | `#171A21` | 主窗口卡片、工作台列与表格容器底色 | 
| `--border-hairline` | `rgba(255, 255, 255, 0.08)` | 面板与卡牌条极细分割线 | 
| `--border-edit-mode` | `rgba(56, 189, 248, 0.75)` | `Alt+L` 解锁编辑态/校准态时的虚线高亮边框 | 
| `--text-primary` | `#F3F4F6` | 卡牌名称、关键标题 | 
| `--text-secondary` | `#9CA3AF` | 抽牌概率、副标题、辅助指标 | 
| `--threat-S` | `#EF4444` | 限制赛 S 级极高威胁（炸弹）边框与角标 | 
| `--threat-A` | `#F59E0B` | 限制赛 A 级高威胁边框与角标 | 
| `--accent-trick` | `#38BDF8` | 限制赛对手开放费用互动提示高亮 | 
| `--accent-picked` | `#22C55E` | 轮抓复盘中「你的实际选择」高亮绿框 | 
| `--accent-pro` | `#EAB308` / `#A855F7` | 轮抓 `#1 首推` 金色高亮框选、Pro 徽章与组牌主 CTA | 
| `--mana-W / U / B / R / G` | `#F8F4E3` / `#3B82F6` / `#7C3AED` / `#EF4444` / `#22C55E` | 五色单色牌左侧 `3px` 色条 | 
| `--mana-M / C / L` | `#EAB308` / `#94A3B8` / `#A16207` | 多色 / 无色 / 地牌左侧 `3px` 色条 | 

**字体规范**：界面正文使用 `Inter, "Segoe UI", "PingFang SC", "Noto Sans SC", "HarmonyOS Sans SC", "Microsoft YaHei UI", "Microsoft YaHei", sans-serif`（Latin/数字优先 `Inter` 与 `Segoe UI`，后续接入清晰 CJK 回退族）；所有数值指标（张数、概率、胜率、选牌分、费用）强制启用 `font-variant-numeric: tabular-nums`。Windows WebView2 下严禁对带 `truncate`/`overflow-hidden` 的中文文本使用 `leading-none`，须使用 `leading-[1.35]`（卡牌名）或 `leading-[1.25]`（状态胶囊）以防止汉字上下裁切。

### 3.2 核心组件：`CardBar`（28px 融合风格卡牌条）

每条卡牌行固定高度 `28px`（支持 `0.85x ~ 1.25x` 缩放），宽约 `240px–270px`，采用 **三层叠加渲染**：

1. **底层（卡图背景）**：通过 `convertFileSrc()` 加载本地缓存 `art_crop` 靠右定位（使用直接右侧对齐的 `<img src={assetUrl} />` 占据右侧 `62%` 宽度，避免 CSS `background-image: url(...)` 对含 Unicode 本地路径的转义与延迟解码问题），严禁拉伸变形。

2. **中层（渐隐遮罩）**：`linear-gradient(90deg, #181a20 0%, #181a20 38%, rgba(24, 26, 32, 0.72) 66%, rgba(24, 26, 32, 0.16) 100%)`。

3. **前景层（Flex 排布）**：最左 `3px` 颜色身份竖条 -> 卡牌名称（`12px font-medium truncate`） -> 法术力费用（`mana-font`，`11px`） -> 最右状态胶囊（剩余张数/抽牌率、威胁等级或互动标签）。

* **4 种视觉状态**：正常剩余（100% 透明度）、已抽光 0 张（`opacity: 0.38` + `grayscale-[40%]`）、抓/出牌瞬间（`250ms` 左侧扫光反馈）、S/A 级威胁或 `#1 推荐`（微发光边框 + 等级角标）。

### 3.3 核心组件：`CardHoverPreview`（智能卡图悬停预览）

* **自动防截断**：按卡牌条屏幕 X 坐标自动决定向左或向右展开，Y 坐标钳制在安全视口内。

* **单面与双面牌**：单面牌展示高清卡图（宽 `240px`，圆角 `10px`），中文模式缺中文图时回退英文图并在底部附带紧凑简体中文 Oracle 规则条；**双面牌（DFC / MDFC）默认并排同时渲染正面与背面**（每张宽 `210px`，间距 `8px`）。

* **限制赛附加信息栏**：对局中显示 `GIH WR / IWD / 威胁标签`；轮抓中显示 `综合推荐分 / 色组协同分 / ALSA / 评级`。

### 3.4 轮抓选牌悬浮窗布局（`DraftCardOverlays` + `DraftBriefPanel`）

保留实用的 **AI 推荐卡周框选** 功能，但彻底废弃旧版粗糙样式，重新设计为 **“现代发光卡周框选（仅 Top 推荐）+ 卡顶紧凑评分角标 + 独立侧边简报”**：

1. **卡包对齐层（`DraftCardOverlays`）**：

   * **16:9 安全视口归一化**：在任意显示器比例（16:9、16:10、21:9 带鱼屏）下，先从 MTGA 逻辑客户区 `(W, H)` 中计算居中的 **16:9 安全视口 `(safeX, safeY, safeW, safeH)`**，再应用实测归一化坐标：

     * **`bottom_deck`（底部牌库视图，8 列）**：`x0 = 0.171, y0 = 0.163, card_w = 0.071, card_h = 0.1753, dx = 0.0835, dy = 0.1875`

     * **`right_deck`（右侧牌库视图，5 列）**：`x0 = 0.1426, y0 = 0.1665, card_w = 0.0967, card_h = 0.2363, dx = 0.1028, dy = 0.2485`

   * **1-to-1 顺序严密对齐**：渲染前按 MTGA 默认卡包顺序排序（`order_mythic` 升序：实机 `.mtga` `Order_MythicToCommon` 为 `0=Mythic, 1=Rare, 2=Uncommon, 3=Common, 4=Basic Land`；其次 `order_color` 升序 + `arena_id` 升序）。

   * **全新 AI 推荐卡周框选样式（严禁遮挡或染色卡图）**：

     * 框体贴合单卡外沿，内部完全透明（`background: transparent; pointer-events: none; border-radius: 8px`）。

     * **`#1 首推卡（金色柔光主框）`**：`2px solid #EAB308` + `box-shadow: 0 0 14px rgba(234, 179, 8, 0.45), inset 0 0 8px rgba(234, 179, 8, 0.16)` + 2.4s 极轻呼吸动效。

     * **`#2 ~ #3 次推卡（天蓝细框）`**：`1.5px solid rgba(56, 189, 248, 0.72)` + `box-shadow: 0 0 8px rgba(56, 189, 248, 0.25)`。

     * **`#4 及以后候选牌`**：**不渲染外框**，仅保留顶部低饱和度评分胶囊；设置页提供 `仅框选 #1` / `框选 Top 3（默认）` / `关闭外框` 开关。

   * **卡顶紧凑评分角标**：每张卡顶部外沿居中悬浮磨砂胶囊（高 `22px`），展示 `#排名 · 评分 · GIH WR`。

   * **可视化校准（`Alt+L` 编辑态）**：顶部弹出极简校准浮条，支持切换 `底部牌库 / 右侧牌库`、微调参数与「恢复默认」并持久化。

2. **侧边简报面板（`DraftBriefPanel`）**：默认停靠屏幕左/右侧空白区（宽 `250px`，可拖拽），展示 `{系列中文名} · P1P4` + 引擎徽章、Top 3 推荐 `CardBar` 与协同理由、已抓 5 色分布条及 `1–6+` 费微缩柱状图（高 `48px`）。

### 3.5 限制赛对局信息架构（威胁互动区内嵌于对手面板）

* **对手面板（`OpponentPanel`）**：默认停靠左侧，自上而下为「面板标题 → 原型候选栏（4B 启用）→ 开放法术力行 + 手动覆盖 → 可折叠的威胁互动区（`ThreatTricksSection`，4A 限制赛 / 4B 扩展构筑与争锋）→ 已见对手牌列表」；限制赛中 S/A 级高威胁单卡高亮边框并显示等级角标，首次出场在面板顶部滑出 3 秒 `BombAlertToast`。

* **内嵌威胁互动区（`ThreatTricksSection`）**：**不新增独立悬浮挂件、不新增布局锚点**，复用 `DraggableOverlayPanel` 的拖动与 `Hotzone` 微交互；对手开放费用为 `0` 且未开启手动覆盖时折叠为单行胶囊，留费 `>= 1` 时展开 Top 4–5 张威胁；顶部 `W / U / B / R / G` 圆点、费用步进器与 `Auto` 按钮注册为**免解锁微交互热区**，锁定态下鼠标移入即可直接点选。

### 3.6 Dashboard「限制赛 40 张自动组牌工作台」三栏布局（`DeckBuilderPage` · Pro）

* 同时支持 **轮抓完整牌池** 与 **现开赛 6 包完整牌池**。

* **顶部方案切换栏（高 `56px`）**：左侧为「主推荐方案 + 最多 2 套备选色组方案」卡片 Tab；右侧为目标地牌数切换（`16 / 17 / 18 地`）与「**一键复制 MTGA 牌表**」主按钮。

* **左侧主区（占宽 `65%`，上下分层）**：主牌 23 张咒语按 `1 / 2 / 3 / 4 / 5 / 6+` 费 6 列堆叠，单击任意单卡立即移入下方备牌切牌区；单击备牌区单卡移回主牌并实时重算曲线与配地。

* **右侧粘性分析栏（占宽 `35%`）**：Recharts 生物/非生物堆叠法术力曲线、基于 Pip 权重的精准配地卡片（支持各色基本地 `- / +` 微调与需求/产出对比条）与「套牌点评与换备思路」卡片（`pro_deck_guide`）。

### 3.7 Dashboard「轮抓历史回放复盘页」左中右三区布局（`DraftReplayPage`）

* **左侧抓位时间轴（宽 `168px`）**：按 `Pack 1–3` 分组的 `P1P1 ~ P3P15` 竖向导航，支持键盘 `↑ / ↓` 快速切抓。

* **中间卡包复盘网格（自适应主区）**：固定 **5 列高清卡图网格**，底条显示 `GIH WR · ALSA · 评级`；**绿色边框 + `你的选择`** 标记实抓牌，**金色边框 + `首推`** 标记最高分牌（一致时合并显示翡翠金双标）。

* **右侧已抓牌库快照（宽 `264px`）**：常驻截至当前抓位的已选 `CardBar` 列表、色组与实时曲线，顶部提供「**用本轮牌池进入 40 张自动组牌**」快捷按钮。

## 4. 多窗口架构与 Windows 高 DPI 穿透方案

### 4.1 双窗口定义（`tauri.conf.json`）

| 窗口标识 | 窗口属性 | 生命周期与唤起方式 | 
| ----- | ----- | ----- | 
| `overlay` | `transparent: true`、`decorations: false`、`alwaysOnTop: true`、`skipTaskbar: true`、`shadow: false` | 尺寸动态贴合 `MTGA.exe` 客户区矩形；按日志状态在对局 HUD 与轮抓选牌 HUD 间自动切换 | 
| `dashboard` | 标准桌面窗口（`1280×800`，暗黑标题栏） | 点击系统托盘图标或悬浮窗编辑态「主面板」按钮打开 | 

### 4.2 Windows Per-Monitor DPI v2 + 微交互热区穿透机制

1. **高分屏与多显示器 DPI 归一化**：启用 Per-Monitor DPI Awareness v2；Rust 层所有 Win32 物理坐标（`GetClientRect`、`ClientToScreen`、`GetCursorPos`）统一除以 `GetDpiForWindow(hwnd) / 96.0`，向前端派发严格对齐 WebView2 的 **CSS 逻辑像素**。

2. **锁定态（默认 `LOCKED`）+ 微交互热区**：默认 `set_ignore_cursor_events(true)` + `WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE`。30Hz 光标轮询同时检测前端通过 `set_interactive_hotzones` 注册的极小交互区：**移入热区瞬间临时关闭穿透允许点击，移出即刻恢复穿透**；其余区域仅派发 `overlay:cursor_pos` 驱动穿透式 `CardHoverPreview`。

3. **编辑/校准态（全局快捷键 `Alt+L`）**：全窗口开放交互，显示天蓝色虚线边框、拖拽把手与轮抓网格校准条；再次按 `Alt+L` 自动持久化并恢复穿透。

4. **焦点跟随**：监测 `GetForegroundWindow`，切换至非 MTGA 窗口时自动隐藏 `overlay`（设置中可关闭）。

## 5. 三层商业化权限体系、认证架构与账号中心设计

### 5.1 三层渐进式商业化权限矩阵（`FeatureFlag`）

核心原则：**彻底取消启动强制 Auth Gate**；游客零门槛使用全套记牌与基础限制赛战术辅助，通过软登录与 Pro 门控实现自然转化。

| FeatureFlag | 功能模块 | 游客（免登录） | Free 注册账号（按需软登录） | Pro 付费 / 内测全开 | 
| ----- | ----- | ----- | ----- | ----- | 
| `match_deck_tracker` | 全赛制记牌悬浮窗、超几何抽牌率、本地战绩与套牌 | ✅ 完整可用 | ✅ 完整可用 | ✅ 完整可用 | 
| `limited_match_assist` | 内嵌于对手面板的开放费用威胁互动区、敌方高威胁高亮、轮抓回放复盘 | ✅ 完整可用 | ✅ 完整可用 | ✅ 完整可用 |
| `pro_draft_pick` | **轮抓卡周高亮框选 + 卡顶评分角标 + 侧边协同简报** | 🔒 基础卡表（引导登录体验） | 🎁 限量体验 / 内测期全开 | ✅ 无限次（本地 + 云端 AI） | 
| `pro_deck_builder` | **轮抓/现开 40 张三栏自动组牌与精准配地** | 🔒 锁定预览（引导登录） | 🎁 限量体验 / 内测期全开 | ✅ 无限次（本地 + 云端 AI） | 
| `pro_deck_guide` | **套牌深度点评与换备思路（云端 LLM + 本地兜底）** | 🔒 锁定 | 🔒 锁定（内测期全开） | ✅ 完整可用 | 

### 5.2 前后端认证与零信任授权设计（完全对齐既有 FastAPI 后端）

1. **三合一认证与兑换方式**：

   * **邮箱 + 密码 + 6 位数字 OTP 验证码**：支持注册（含昵称/语言偏好）、登录、邮箱验证与验证码找回密码（重置后自动吊销旧会话）。

   * **Google OAuth 2.0（RFC 8252 PKCE + Loopback + `/poll` 双保险）**：

     * Rust 层绑定本机随机回环端口 `127.0.0.1:<port>`，调用 `POST /api/v1/auth/google/start`（传 `intent: "login" | "link"`、`device_id`、`client_callback_url`），用 `tauri-plugin-shell` 唤起系统默认浏览器完成授权；

     * **双通道完成检测**：同时监听本地 Loopback 回调与轮询 `GET /api/v1/auth/google/poll?state=...`（防 Windows 防火墙拦截），任一通道就绪即刻完成登录或绑定；

     * 服务端支持**同邮箱自动合并**与**最后凭证防锁死保护（Last-Credential Guard）**。

   * **激活码/兑换码一键开通 Pro**：调用 `POST /api/v1/licensing/redeem` 激活并立即刷新签名租约。

2. **Ed25519 离线租约与设备上限**：

   * 登录、刷新或兑换后，服务端使用 Ed25519 私钥签发 24 小时短效 `EntitlementLease`（含 `user_id`、`plan_tier`、`beta_all_pro_unlocked`、`features`、`trial_remaining`、`device_id`、`issued_at`、`expires_at`）。

   * Rust 层通过 `ed25519-dalek` 内置公钥本地验签并核对本机硬件指纹（默认每号最多绑定 **2 台设备**）；`access_token` 存入 Windows DPAPI / `keyring`。

### 5.3 前端登录弹窗（`AuthModal`）与账号安全中心（`AccountCenterPage`）

* **按需软登录弹窗（`AuthModal.tsx`）**：仅在点击 Dashboard 右上角「登录」或点击锁定态 Pro 按钮时弹出；统一暗黑磨砂卡片样式，包含「登录 / 注册 / 找回密码」切换、密码强度提示、6 位 OTP 验证码 60s 倒计时，以及底部「Continue with Google」按钮（唤起浏览器后展示等待授权动画与取消按钮）。

* **账号与安全中心页（`AccountCenterPage.tsx`）**：

  * **个人资料与套餐卡**：头像、昵称修改、邮箱认证状态（未认证时提供发送 6 位验证码入口）、当前套餐徽章（`Free / Beta / Pro`）与到期时间。

  * **Pro 激活码兑换卡**：输入激活码一键兑换，即时解锁所有 Pro 模块。

  * **第三方登录关联**：展示 Google 绑定状态，支持「关联 Google」与「解绑 Google」——解绑前校验是否已设置邮箱密码，若未设置则引导先设密码（防锁死）。

  * **安全与设备管理**：修改/首次设置密码；展示已绑定设备列表（最多 2 台，标注「当前设备」），支持自助踢出旧设备释放名额与「下线其他所有会话」。

### 5.4 对齐既有 FastAPI 后端 API 路由清单

| 分类 | 方法与路径 | 说明 | 
| ----- | ----- | ----- | 
| 登录能力探测 | `GET /api/v1/auth/providers` | 查询支持的登录方式、内测全开状态与服务端 Ed25519 公钥 | 
| 邮箱认证 | `POST /api/v1/auth/register` · `login` · `logout` | 邮箱密码注册、登录与登出吊销会话 | 
| 邮箱 OTP 与找回 | `POST /api/v1/auth/email/send-code` · `email/verify` · `password/reset` | 6 位验证码发送/校验与重置密码 | 
| Google SSO | `POST /api/v1/auth/google/start` · `GET /poll` | PKCE 授权发起与双通道状态轮询（回调由服务端处理并 302 回跳 Loopback） | 
| 账号与绑定 | `GET /api/v1/account/me` · `PATCH /profile` · `POST /password` · `DELETE /identities/{provider}` | 资料读写、密码管理与 Google 解绑（含防锁死检查） | 
| 设备与会话 | `GET /api/v1/account/devices` · `DELETE /devices/{id}` · `POST /sessions/revoke-others` | 2 台设备自助管理与会话吊销 | 
| 权益与兑换 | `POST /api/v1/licensing/redeem` · `GET /api/v1/licensing/lease` | 兑换 Pro 激活码与续签 24h Ed25519 租约 | 
| 云端 Pro 推理 | `POST /api/v1/draft/score` · `/api/v1/pro/deck/build` · `/api/v1/pro/deck/guide-llm` | 轮抓模型评分、40 张自动组牌与 LLM 套牌点评 | 

### 5.5 首次启动环境健康自检条（`HealthCheckBanner`）与核心引擎

* **环境健康自检**：Dashboard 顶部自动探测 MTGA 安装路径（独立版/Steam/Epic）与 `Player.log` 是否开启 `Detailed Logs`，全部通过后自动折叠，缺项展示一键图文指引。

* **核心算法引擎**：

  * `threat_eval.rs`（独立模块，0–99 分 S/A/B/C 分级：17Lands + 稀有度 + 攻防钳制 `>= 0` + 异能防飞行衍生误判 + 持续引擎 + 明牌瞬间 + 同名降噪，见 ADR-004）；

  * `evaluate_open_mana_tricks`（未横置地开放费用自动过滤 + 热区手动覆盖；结果在 `OpponentPanel` 内嵌 `ThreatTricksSection` 呈现）；

  * `draft_advisor.rs` & `deck_builder.rs`（本地启发式零延迟引擎 + 云端 Pro API 超时降级双引擎）。

## 6. 数据层、日志解析与三层混合资源管线

### 6.1 MTGA `Player.log` 增量尾追、GRE 防漂移与离线回放测试

* **默认路径**：`%USERPROFILE%\AppData\LocalLow\Wizards Of The Coast\MTGA\Player.log`。

* **GRE 血缘去重与守恒计数**：记录偏移量并处理重启截断；解析 `ConnectResp` + `matchGameRoomStateChangedEvent` 建立对局边界；持续追踪 **`AnnotationType_ObjectIdChanged`** 血缘链防止切区计数漂移；Turn 1 `activePlayer` 判先手/后手，比对 `winningTeamId` 与 `teamId` 自动归档胜负。

* **轮抓与现开双捕获**：监听 `Draft.Notify` / `EventPlayerDraftMakePick` / `BotDraftDraftStatus` 驱动轮抓框选与落库；同时捕获现开赛 6 包完整牌池写入 `draft_sessions`（`draft_type = 'Sealed'`），直通 40 张组牌工作台。

* **离线回放测试脚手架（`src-tauri/tests/log_replay.rs`）**：提供独立 CLI / `cargo test` 用例，喂入真实 `Player.log` 片段 1 秒完成回归验证。

### 6.2 三层优先卡牌与中英双语资源管线（含内置 Seed 缓存）

* **内置 Seed 种子（`src-tauri/resources/seed/`）**：仅打包**轻量中文卡牌名与系列名映射**（`zh_cards_cache.json` / `zh_sets_cache.json`，约 78KB），首次启动秒级导入 SQLite；不包含卡图、官方规则文本或完整卡库（规则文本由三层建库运行时补全，见 `docs/THIRD-PARTY-NOTICES.md`）。

* **Layer 1：MTGA 本地只读 SQLite（`Raw_CardDatabase_*.mtga`）+ 可选 BepInEx 汉化库**：`?mode=ro` 读取 `Cards`、`Localizations_enUS`、`Enums (SubType)`，**必建 `AltToBasePrintings` 异画映射**，提取 **`Order_MythicToCommon` 与 `Order_ColorOrder`**；探测到 BepInEx 时读取 `Localizations_jaJP` 作为离线中文基线。

* **Layer 2：`mtgch.com/api/v2`（大学院废墟）— 中文数据与卡图主源**：`/sets`（ETag 304，清洗 `（暂译）`）、`/result?q=s:{exp}&view=0&page={p}&page_size=100&unique=oracle_id`、单卡 `q=!"{front_en}"`，提取 `zhs_oracle`、`zhs_image`、`art_crop` 及双面牌 `other_faces[0]` 背面图与文本；限流 `/result >= 1.05s`、`/sets >= 0.35s` 与 429 退避。

* **Layer 3：Scryfall API 兜底**：`GET /cards/arena/{grp_id}` -> `/cards/named?exact={front_en}`（自定义 `User-Agent` + `Accept`，间隔 `>= 100ms`）。

* **本地分层图片缓存**：`cache/images/{crop, zhs, en, back}/gid_{arena_id}.{webp|jpg}`（`.tmp` 原子替换），前端经 `convertFileSrc()` 加载。

### 6.3 17Lands 评分拉取、缓存与合规约束（Phase 4A）

* **数据来源与字段（以 2026-12-10 实测为准）**：`GET https://www.17lands.com/data/filters` 获取 `start_dates[EXP]`（缺失回退 `2020-01-01`）与 `formats_by_expansion[EXP]`；只对「该 set 实际支持的格式 ∩ 我方优先级（`PremierDraft → TradDraft → QuickDraft → PickTwoDraft → Sealed → TradSealed`）」串行拉取 `GET https://www.17lands.com/card_ratings/data?expansion={EXP}&format={FORMAT}&start_date={START}&end_date={TODAY}`，**跳过 `Y*` 炼金集**。响应字段映射：`ever_drawn_win_rate`→`gih_wr`、`drawn_improvement_win_rate`→`iwd`、`avg_seen`→`alsa`、`avg_pick`→`avg_pick`、`mtga_id`→`cards.arena_id`（名称匹配仅对 DFC/缺失 id 兜底）；`grade` 为本项目自定义派生，非 17Lands 官方评级。

* **缓存与触发**：写入 SQLite `limited_ratings`，7 天 TTL + 单飞 + 失败节流；**仅用户显式触发同步**（DevTools/设置页），失败或异常响应不覆盖旧缓存；HTTP 200 但指标全 `null` 视为错误（不落库）。同步成功后广播一次快照，使当前对局立即使用新评分。

* **合规红线**：遵循 [17Lands Usage Guidelines](https://www.17lands.com/usage_guidelines)——显式署名、不自动高频抓取、新系列 **12 天 embargo** 内不展示；响应中的卡图 `url`/`types`/`rarity` 不入库、不下载。运行期署名见 `docs/THIRD-PARTY-NOTICES.md`。若大陆网络不可达，保留手工同步/离线快照路径，不做后台重试风暴。

## 7. SQLite 核心表结构（DDL）

```
CREATE TABLE IF NOT EXISTS sets_catalog (
    set_code        TEXT PRIMARY KEY,
    name_zh         TEXT NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS alt_to_base (
    alt_grp_id      INTEGER PRIMARY KEY,
    base_grp_id     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cards (
    arena_id        INTEGER PRIMARY KEY,
    scryfall_id     TEXT,
    oracle_id       TEXT,
    set_code        TEXT NOT NULL,
    name_en         TEXT NOT NULL,
    name_zh         TEXT,
    mana_cost       TEXT DEFAULT '',
    cmc             REAL DEFAULT 0,
    colors          TEXT DEFAULT '[]',
    types           TEXT DEFAULT '[]',
    type_line_zh    TEXT,
    rarity          TEXT NOT NULL,
    power           REAL,
    toughness       REAL,
    order_mythic    INTEGER DEFAULT 0,
    order_color     INTEGER DEFAULT 0,
    en_text         TEXT DEFAULT '',
    zh_text         TEXT DEFAULT '',
    is_dfc          INTEGER DEFAULT 0,
    back_zh_name    TEXT,
    back_zh_text    TEXT,
    art_crop_url    TEXT,
    zhs_img_url     TEXT,
    en_img_url      TEXT,
    back_zhs_url    TEXT,
    back_en_url     TEXT,
    zhs_available   INTEGER DEFAULT 1,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cards_set ON cards(set_code);
CREATE INDEX IF NOT EXISTS idx_cards_name_en ON cards(lower(name_en));

CREATE TABLE IF NOT EXISTS limited_ratings (
    set_code        TEXT NOT NULL,
    format          TEXT NOT NULL,
    card_name_en    TEXT NOT NULL,
    arena_id        INTEGER,
    gih_wr          REAL,
    iwd             REAL,
    alsa            REAL,
    avg_pick        REAL,
    grade           TEXT,
    fetched_at      INTEGER NOT NULL,
    PRIMARY KEY (set_code, format, card_name_en)
);

CREATE TABLE IF NOT EXISTS matches (
    match_id        TEXT PRIMARY KEY,
    event_name      TEXT NOT NULL,
    format_category TEXT NOT NULL,
    format_label    TEXT NOT NULL,
    set_code        TEXT,
    deck_id         TEXT,
    deck_name       TEXT,
    deck_colors     TEXT,
    opp_name        TEXT,
    opp_colors      TEXT,
    result          TEXT NOT NULL,
    on_play         INTEGER,
    turns           INTEGER DEFAULT 0,
    duration_sec    INTEGER DEFAULT 0,
    deck_json       TEXT NOT NULL,
    opp_cards_json  TEXT NOT NULL,
    played_at       INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS draft_sessions (
    draft_id        TEXT PRIMARY KEY,
    event_name      TEXT NOT NULL,
    set_code        TEXT NOT NULL,
    draft_type      TEXT NOT NULL,
    picked_pool_json TEXT,
    final_deck_json TEXT,
    wins            INTEGER DEFAULT 0,
    losses          INTEGER DEFAULT 0,
    started_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS draft_picks (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    draft_id        TEXT NOT NULL REFERENCES draft_sessions(draft_id) ON DELETE CASCADE,
    pack_number     INTEGER NOT NULL,
    pick_number     INTEGER NOT NULL,
    pack_cards_json TEXT NOT NULL,
    picked_arena_id INTEGER NOT NULL,
    picked_at       INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_draft_picks_session ON draft_picks(draft_id, pack_number, pick_number);
CREATE UNIQUE INDEX IF NOT EXISTS idx_draft_picks_unique
    ON draft_picks(draft_id, pack_number, pick_number, picked_arena_id);

CREATE TABLE IF NOT EXISTS app_settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL
);

```

## 8. Rust / TypeScript 核心类型契约与 Tauri IPC 接口

### 8.1 前端核心类型契约（`src/types/tracker.ts`）

```
export type Locale = 'zh-CN' | 'en-US';
export type ManaColor = 'W' | 'U' | 'B' | 'R' | 'G' | 'C';
export type ThreatTier = 'S' | 'A' | 'B' | 'C';
export type UserTier = 'guest' | 'free' | 'pro' | 'beta';
export type DraftLayoutMode = 'bottom_deck' | 'right_deck';
export type DraftFrameHighlightMode = 'top1' | 'top3' | 'off';

export type FeatureFlag =
  | 'match_deck_tracker'
  | 'limited_match_assist'
  | 'pro_draft_pick'
  | 'pro_deck_builder'
  | 'pro_deck_guide';

export interface LogicalRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface HealthCheckStatus {
  mtgaInstalledDetected: boolean;
  mtgaCardDbPath: string | null;
  bepinexDetected: boolean;
  playerLogFound: boolean;
  detailedLogsEnabled: boolean;
}

export interface UserProfile {
  userId: string;
  email: string;
  displayName: string;
  emailVerified: boolean;
  avatarUrl: string | null;
  hasPassword: boolean;
  linkedProviders: ('google')[];
  planTier: 'free' | 'pro';
  proExpiresAt: number | null;
}

export interface BoundDevice {
  deviceId: string;
  deviceName: string;
  isCurrent: boolean;
  lastActiveAt: number;
}

export interface EntitlementState {
  tier: UserTier;
  isAuthenticated: boolean;
  betaDefaultUnlock: boolean;
  trialRemaining: number;
  enabledFeatures: FeatureFlag[];
  leaseExpiresAt: number | null;
  profile: UserProfile | null;
}

export interface DraftGridCalibration {
  activeMode: DraftLayoutMode;
  frameHighlightMode: DraftFrameHighlightMode;
  layouts: Record<DraftLayoutMode, {
    cols: number;
    x0: number;
    y0: number;
    cardW: number;
    cardH: number;
    dx: number;
    dy: number;
  }>;
}

export interface CardMeta {
  arenaId: number;
  setCode: string;
  nameEn: string;
  nameZh: string | null;
  manaCost: string;
  cmc: number;
  colors: ManaColor[];
  types: string[];
  typeLineZh: string | null;
  rarity: 'common' | 'uncommon' | 'rare' | 'mythic';
  orderMythic: number;
  orderColor: number;
  enText: string;
  zhText: string;
  isDfc: boolean;
  backZhName: string | null;
  backZhText: string | null;
  localArtCropPath: string | null;
  localFrontImgPath: string | null;
  localBackImgPath: string | null;
  frontImgLang: 'zh' | 'en';
  limitedRating?: {
    gihWr: number | null;
    iwd: number | null;
    alsa: number | null;
    grade: string | null;
  };
}

export interface DeckCardEntry {
  card: CardMeta;
  initialCount: number;
  remainingCount: number;
  drawProbability: number;
  justChanged?: 'drawn' | 'added' | 'played';
}

export interface ThreatItem {
  instanceId: number;
  card: CardMeta;
  zone: 'stack' | 'revealed_hand' | 'battlefield';
  tier: ThreatTier;
  threatScore: number;
  ptText: string;
  isTapped: boolean;
  isToken: boolean;
  count: number;
  reasons: string[];
}

export interface CombatTrickCandidate {
  card: CardMeta;
  tags: string[];
}

export interface DraftPickCandidate {
  card: CardMeta;
  gridIndex: number;
  rank: number;
  score: number;
  synergyDelta: number;
  source: 'local' | 'cloud';
  reasons: string[];
}

export interface DraftOverlayState {
  inDraft: boolean;
  draftId: string | null;
  setCode: string | null;
  packNumber: number;
  pickNumber: number;
  packCandidates: DraftPickCandidate[];
  pickedCards: DeckCardEntry[];
  colorCounts: Record<ManaColor, number>;
}

export interface BuiltDeckSuggestion {
  archetypeLabel: string;
  colors: ManaColor[];
  overallScore: number;
  mainSpells: DeckCardEntry[];
  lands: { color: ManaColor; count: number; nameEn: string; nameZh: string }[];
  sideboard: DeckCardEntry[];
  source: 'local' | 'cloud';
  guideSummary?: string[];
}

export interface MatchOverlayState {
  inMatch: boolean;
  matchId: string | null;
  formatCategory: 'limited' | 'constructed' | 'brawl' | 'unknown';
  formatLabel: string;
  setCode: string | null;
  turnNumber: number;
  onPlay: boolean | null;
  playerLibraryCount: number;
  playerLandsRemaining: number;
  playerDeck: DeckCardEntry[];
  opponentPlayed: DeckCardEntry[];
  opponentHandSlots: {
    instanceId: number;
    drawnTurn: number;
    isOpeningHand: boolean;
    zone: 'hand' | 'exile_playable';
    revealedCard?: CardMeta;
  }[];
  opponentThreats: ThreatItem[];
  opponentOpenMana: {
    isAutoMode: boolean;
    totalOpenMana: number;
    availableColors: Record<ManaColor, number>;
  };
  limitedTricks: CombatTrickCandidate[];
  recentBombAlert: ThreatItem | null;
}

```

### 8.2 Tauri Commands & Events 约定

| 方向 | 名称 | 参数 / 载荷 | 用途 | 
| ----- | ----- | ----- | ----- | 
| **Event (Rust -> UI)** | `overlay:match_update` / `overlay:draft_update` | `MatchLiveSnapshot`（含可选 `threatPrediction`；前端经 `matchAdapter` 派生 `MatchOverlayState`）/ `DraftOverlayState` | 对局与轮抓实时状态节流推送 *(Phase 3+；4A-2 起扩展 threatPrediction)* |
| **Event (Rust -> UI)** | `overlay:game_rect` | `{ x, y, width, height, safeViewport: LogicalRect, scaleFactor, focused }` | 同步 DPI 归一化后的 MTGA 客户区与 16:9 安全视口 *(Phase 2 已实现)* | 
| **Event (Rust -> UI)** | `overlay:cursor_pos` / `overlay:edit_mode_changed` | `{ x, y, visible }` / `{ isEditMode }` | 光标悬停驱动与 `Alt+L` 编辑/校准态同步 *(Phase 2 已实现)* | 
| **Event (Rust -> UI)** | `overlay:visibility_changed` / `overlay:layout_saved` / `overlay:draft_calibration_saved` | `{ visible }` / `OverlayLayoutConfig` / `DraftGridCalibration` | 悬浮窗显隐与跨窗口布局/轮抓网格校准同步 *(Phase 2 已实现)* | 
| **Event (Rust -> UI)** | `overlay:mock_control` / `app:preferences_changed` | `MockControlEvent` / `AppPreferences { locale, preferredArtLang }` | Dashboard 离线 Mock 控制台同步与跨窗口中英偏好同步 *(Phase 2 已实现)* | 
| **Command (UI -> Rust)** | `run_health_check` / `get_db_stats` / `sync_local_and_mtgch` / `lookup_card` | `{ setCode? }` / `{ arenaId, preferredLang?, fetchImages? }` | 环境自检、SQLite 统计、三层中文卡库同步与单卡解析 *(Phase 1 已实现)* | 
| **Command (UI -> Rust)** | `toggle_overlay_window` / `show_dashboard_window` / `set_overlay_edit_mode` / `set_overlay_follow_focus` | `{ visible? }` / `{ isEditMode }` / `{ followFocus }` | 双窗口显隐、`Alt+L` 编辑态切换与焦点跟随开关 *(Phase 2 已实现)* | 
| **Command (UI -> Rust)** | `set_interactive_hotzones` / `set_manual_open_mana` / `dispatch_overlay_mock_control` | `{ zones }` / `{ manaState }` / `{ event }` | 微交互热区注册、互动挂件手动费用覆盖与 Mock 场景驱动 *(Phase 2 已实现)* | 
| **Command (UI -> Rust)** | `get_draft_calibration` / `save_draft_calibration` / `get_overlay_layout` / `save_overlay_layout` | `DraftGridCalibration` / `OverlayLayoutConfig` | 读写轮抓网格校准参数、框选档位与悬浮面板锚点 *(Phase 2 已实现)* | 
| **Command (UI -> Rust)** | `get_app_preferences` / `set_app_preferences` | `AppPreferences { locale, preferredArtLang }` | 读写并跨窗口广播界面语言与卡图语言偏好 *(Phase 2 已实现)* | 
| **Command (UI -> Rust)** | `sync_limited_set` / `get_limited_ratings_status` / `get_dashboard_matches` / `get_draft_replay` | `{ setCode, force? }` / `{ setCode }` / 同步与查询参数 | 17Lands 评分同步与缓存状态（4A）、Dashboard 战绩/逐抓回放查询（6） |
| **Command (UI -> Rust)** | `auth_login_email` / `auth_register_email` / `auth_logout` | 邮箱认证表单 | 邮箱登录、注册与登出（Token 经 DPAPI 安全读写）*(Phase 5)* | 
| **Command (UI -> Rust)** | `auth_send_otp` / `auth_verify_email` / `auth_reset_password` | 邮箱与 6 位验证码 | 邮箱验证码验证与找回密码 *(Phase 5)* | 
| **Command (UI -> Rust)** | `auth_google_oauth` | `{ intent: 'login' \| 'link' }` | 启动本地 Loopback + 系统浏览器 PKCE + `/poll` 双通道授权 *(Phase 5)* | 
| **Command (UI -> Rust)** | `account_update_profile` / `account_change_password` / `account_unlink_provider` | 资料/密码/解绑参数 | 账号中心修改资料、密码与解绑 Google（含防锁死校验）*(Phase 5)* | 
| **Command (UI -> Rust)** | `account_list_devices` / `account_remove_device` / `account_revoke_others` | `{ deviceId? }` | 2 台设备自助管理与下线其他会话 *(Phase 5)* | 
| **Command (UI -> Rust)** | `licensing_redeem_code` / `get_entitlement_state` | `{ code }` / `void` | 兑换 Pro 激活码与读取本地 Ed25519 验签后的权益状态 *(Phase 5)* | 
| **Command (UI -> Rust)** | `build_limited_deck` | `{ setCode, pickedArenaIds, targetLands? }` | **\[Pro\]** 生成轮抓/现开 40 张自动组牌与点评 *(Phase 5)* | 

## 9. 分阶段执行与验收清单（给 Coding Agent 的施工顺序）

请严格按以下 **6 个阶段** 迭代开发，每一阶段必须可独立编译运行并通过对应验收点：

### Phase 1：工程脚手架、Seed 种子与三层混合建库 [✅ 已完成并双审放行]

* 初始化 Tauri v2 + React + TypeScript + Tailwind CSS + Zustand + `mana-font` + `i18next` 工程，配置双窗口、Per-Monitor DPI v2 与 `assetProtocol` 图片授权。

* 实现 SQLite 初始化（`schema.sql`）、内置 `seed/` 导入、MTGA `Raw_CardDatabase_*.mtga` 只读解析（含 `AltToBasePrintings`、`Order_MythicToCommon/Order_ColorOrder` 与 BepInEx 探测）、`mtgch.com/api/v2` 客户端、Scryfall 兜底、分层图片缓存与 `run_health_check`。

* **验收状态**：以 git tags 与 `HANDOFF.md` 为准；历史测试明细见 Phase 1 审查记录（`reviews/` 只读）。

### Phase 2：融合风格悬浮窗全套 UI 与 Win32 高 DPI 穿透（Mock 驱动）[✅ 已完成并验收]

* 基于 `src/mock/`（30 张真实 `ECL` 实卡，含 5 张 DFC）构造完整对局与轮抓 Mock 数据，**不启动 MTGA 即可独立调试全部悬浮窗 UI**，支持跨窗口中英界面/卡图切换（`app:preferences_changed`）与 `overlay` 实卡图渐进水合。

* 严格按第 3 节实现：`CardBar`、`CardHoverPreview`（双面牌并排 + 中文规则补充）、`PlayerDeckPanel`、`OpponentPanel`（Phase 4A-3 起内嵌 `ThreatTricksSection`，替代原独立 `LimitedTricksWidget` 方案）、`BombAlertToast`、全新设计的 `DraftCardOverlays`（16:9 安全区对齐 + Top 1 金色呼吸框选 + Top 2/3 天蓝微框 + 卡顶评分角标 + 校准条）与 `DraftBriefPanel`。

* 实现 Windows Per-Monitor DPI 归一化、30Hz 光标轮询悬停、微交互热区自动启停穿透、焦点跟随与 `Alt+L` 编辑/校准模式。

* **验收状态**：以 git tags 与 `HANDOFF.md` 为准（跑 `pnpm run check:all`、`cargo test` 取实际结果）；历史审查记录见 `reviews/`（只读）。

### Phase 3：MTGA `Player.log` 实时尾追、GRE 状态机与离线回放测试 [✅ 已完成并验收（见 git tags）]

* 实现 Rust 日志尾追、重启截断检测、`ConnectResp` 时序保护与 `AnnotationType_ObjectIdChanged` 血缘去重；接通己方剩余牌库、超几何抽牌率、对手已出牌、手牌/放逐区、先手/后手判定与胜负归档。

* 编写 `src-tauri/tests/log_replay.rs` 离线日志回放回归测试。

* **验收标准**：离线回放测试全绿，实测对局抓牌、出牌、切区与对局结束重置零计数漂移。

* **验收状态**：Phase 3 全链路已验收（3a–3f；3g/3h 已回退），实时进度见 git tags 与 GitHub Issues/PR。

### Phase 4A：限制赛战术引擎（17Lands 评分 + 威胁/开放费用互动 + 轮抓/现开落库）[✅ 已验收（v0.4.0-phase4）]

* **4A-1 数据管线**：17Lands `filters` + `card_ratings/data` 拉取、字段归一化、多赛制合并缓存（`limited_ratings`，7 天 TTL/单飞/失败节流/12 天 embargo；显式触发，合规约束见 §6.3）。

* **4A-2 威胁引擎与 IPC 契约**：`engine/threat_eval.rs`（0–99 分 S/A/B/C、防飞行衍生误判、同名降噪）与 `engine/mana_cost.rs`；`MatchLiveSnapshot.threatPrediction` 轻量信封（含 4B 预留字段与 `metaFormatKey` 映射，重量级数据走独立命令）；`BombAlertToast` live 触发。

* **4A-3 内嵌互动区**：`ThreatTricksSection` 嵌入 `OpponentPanel`（自动展开/折叠、live 手动留费覆盖、i18n/a11y），不新增独立挂件与布局锚点。卡牌悬停信息卡按 17Lands / 威胁评估 / 互动提示分层；`CardMeta.limited_rating` 由卡牌查询从 `limited_ratings` 回填（arena_id 优先、名称回退、Premier/Sealed 优先级与威胁引擎共用），同步成功后跨窗口刷新已缓存卡牌。

* **4A-4 轮抓/现开落库**：`log_parser/draft.rs`（多行响应配对）+ `services/draft_tracker.rs`（幂等编排）+ `db/draft_repo.rs` + schema v2 唯一约束；Quick Draft 已用真实 42 抓脱敏 fixture 回放验证，Premier Draft / Sealed 的 `Draft.Notify` / `EventPlayerDraftMakePick` 仍 **sample-gated**（抓到真实样本后另开 Issue 扩展，不宣称完成）。

* **验收标准**：限制赛对手留费变化时内嵌互动区自动展开/收缩并刷新威胁；高威胁单卡触发高亮与微提示；17Lands 缓存可手动刷新且失败不污染旧数据；完整轮抓与现开牌池准确落库（需真实样本验证）。

### Phase 4B：全赛制 Meta 原型识别与构筑/争锋威胁预测（4A 验收后接续）[✅ 已收口（v0.4.0-phase4）]

* 最终赛制与质量：`Standard` / `Pioneer (Explorer)` / `Historic`（direct）、`Historic Brawl`（proxy，sample-gated）、`Timeless`（`quality: "none"` 占位，合规数据源见 Issue #97）；`Standard Brawl` 与 `Alchemy` 不出预测。

* 数据源与托管：**仅 MTGTop8** 离线聚合（自动管线遵守 robots `Crawl-delay: 5`，不抓 magic.gg/melee.gg）→ 独立 `meta-data` 分支每周 GitHub Actions 生成每赛制静态 JSON（schema v1）→ 客户端 manifest-first：jsDelivr 主源 + 本地 7 天缓存（stale 可用）+ 自定义 manifest URL 兜底；不打包进安装包、客户端不直连抓取（契约见 ADR-004 的 4B-1 修订）。

* 交付拆分：4B-1 快照管线/缓存/DevTools 验收面板；4B-2 原型推断 `archetype_matcher.rs`、构筑/争锋威胁预测、BO3 备牌；4B-3 **暂缓**——非限制赛只保留基本记牌器功能，套牌识别/典型构筑/威胁互动 UI 作为远景目标后置。

* 能力：原型 Top 1–3 + 置信度、BO3 G2/G3 备牌标注、下回合关键威胁/扫场预警、争锋按对手指挥官色组 + Staples 互动池预测（契约见 ADR-004）。

### Phase 5：\[Pro\] 账号认证中心、Ed25519 门控、轮抓选牌与三栏 40 张组牌 [⏳ 待施工]

* 实现 Rust `licensing/`（对接既有 FastAPI 路由：邮箱+OTP、RFC 8252 Google PKCE Loopback + `/poll`、Ed25519 租约验签、DPAPI Token 安全存储、2 台设备管理与兑换码激活）及前端 `AuthModal`、`AccountCenterPage`、`<ProFeatureGate />`。

* 实现 `draft_advisor.rs`（本地协同评分 + 可选云端 `/api/v1/draft/score`）并接入 `DraftCardOverlays` 与 `DraftBriefPanel`。

* 实现 `deck_builder.rs`（轮抓/现开 40 张构筑 + Pip 配地 + 可选云端 `/api/v1/pro/deck/build` 与 `guide-llm`）及 Dashboard **三栏专业组牌工作台**（6 列按费堆叠、点击切牌实时重算、一键复制 MTGA 牌表）。

* **验收标准**：游客免登录可完整使用免费记牌；点击 Pro 功能优雅弹出软登录/激活引导；账号中心完整跑通邮箱 OTP、Google 关联/防锁死解绑、设备踢出与兑换码激活；Pro/Beta 态轮抓与 40 张组牌全链路通畅。

### Phase 6：Dashboard 三区轮抓复盘页、健康自检条、战绩/套牌页与双语打包 [⏳ 待施工]

* 补齐顶部 `HealthCheckBanner`、**左中右三区轮抓回放复盘页**（键盘上下切抓、5 列网格绿/金双标、右侧实时牌库快照与一键跳组牌）、战绩统计页、套牌管理页（Recharts 曲线）与设置同步页。

* 完成中英文全局切换联调、系统托盘菜单与 Windows NSIS/MSI 安装包构建配置。

* **验收标准**：首次启动自动完成环境自检与 Seed 建库，主窗口可流畅复盘历史轮抓并一键调起 40 张组牌，中英文切换实时生效，安装包在干净 Windows 环境下开箱即用。


---

## 10. 前端美术微规范、后端可维护性与安全合规红线（生产级质量门禁）

本节作为最终质量门禁，确保产出成品在**视觉品质上达到 HDT / Firestone 标杆水准**，并在**工程架构与安全性上具备长期可维护性**。

### 10.1 前端美术一致性与标杆级细节约束

1. **统一几何与层级规范（禁止组件间风格割裂）**：
   - **间距网格**：全站严格遵循 `4px` 倍数间距（`4 / 8 / 12 / 16 / 24px`），悬浮窗内边距固定 `8px`，Dashboard 卡片内边距固定 `16px`。
   - **圆角梯队**：面板/弹窗容器 `12px (rounded-xl)`、内部子卡片与卡图预览 `8px (rounded-lg)`、28px 卡牌条 `4px (rounded)`、标签/角标 `9999px (rounded-full)`。
   - **Z-Index 层级表**：`z-10` 对局/轮抓常驻面板 → `z-20` 独立互动挂件 → `z-30` `BombAlertToast` 微提示 → `z-40` `Alt+L` 编辑态校准浮条 → `z-50` `CardHoverPreview`（确保卡图预览永远置顶不被任何挂件遮挡）。
2. **克制的动效体系**：
   - 全局统一使用 `cubic-bezier(0.16, 1, 0.3, 1)`，过渡时长控制在 `150ms–250ms`（禁止夸张弹跳或超过 350ms 的拖沓动画）；尊重 `prefers-reduced-motion` 系统偏好。
3. **无图与长文本优雅降级（杜绝破图、白块与撑爆布局）**：
   - 新卡上线或离线时 `art_crop` 尚未就绪，**严禁显示浏览器默认破图图标或纯白占位块**；必须按卡牌颜色身份渲染暗色径向微光渐变底纹，加载期间叠加柔和暗色骨架屏（`animate-pulse bg-white/5`）。
   - 中文长卡名与双面牌（`正面 // 背面`）在 `CardBar` 中默认仅展示正面名并启用 `truncate` 省略号，悬停 `CardHoverPreview` 时展示完整双面卡图与规则。

### 10.2 后端代码可维护性与可扩展性（Rust / Tauri）

1. **核心 Trait 解耦边界（防死耦合）**：
   - `trait CardDataProvider`：抽象本地 `.mtga`、`mtgch.com` 与 Scryfall 数据源，未来新增或替换上游源零侵入；
   - `trait OverlayPlatform`：严格隔离 `overlay/win32.rs` 平台实现，未来扩展 macOS / Linux 只需新增平台实现文件；
   - `trait InferenceProvider`：统一封装本地启发式与云端 FastAPI 推理（选牌/组牌/点评），未来接入本地 ONNX 或新模型无需改业务层。
2. **前后端类型同步与统一错误模型**：
   - 所有跨 IPC 的 Rust 结构体统一标注 `#[serde(rename_all = "camelCase")]`（推荐引入 `ts-rs` 单元测试校验类型契约不漂移）；
   - 所有 Tauri Command 统一返回 `Result<T, AppError>`（`AppError { code: String, message: String, retryable: bool }`），前端按错误码做中英文友好提示，严禁把 Rust `panic` 或原始堆栈直接暴露给用户。
3. **可观测性与数据库版本迁移**：
   - 接入 `tracing` + 滚动日志文件（保留最近 5 份，单份上限 5MB）；**日志脱敏硬约束：严禁输出 `access_token`、密码、6 位 OTP、Ed25519 私钥或完整玩家账号 ID**。
   - `db/mod.rs` 必须基于 SQLite `PRAGMA user_version` 实现幂等增量迁移脚本，确保未来发版升级绝不破坏用户历史战绩与轮抓回放数据。

### 10.3 安全性、防破解与游戏合规红线

1. **WotC 合规红线（零封号风险保障）**：
   - **严禁读取、注入或挂钩 `MTGA.exe` 进程内存**；
   - **严禁模拟鼠标点击或键盘输入执行任何自动选牌、自动出牌操作**；
   - 本软件仅允许被动尾追官方开放的 `Player.log` 与只读访问 `.mtga` 静态数据库。
2. **Tauri v2 最小权限原则（`capabilities/default.json`）**：
   - `assetProtocol` 仅授权 `$APPDATA/cache/images/**`；
   - `shell:open` 仅白名单放行 `https://accounts.google.com/**` 与指定官网/支持域名，禁止开放通用 Shell 命令执行权限。
3. **凭据与租约防篡改**：
   - 生产环境强制全链路 HTTPS（仅 `127.0.0.1` / `localhost` 回调与本地调试允许 HTTP）；
   - Ed25519 租约除校验签名与本机 `device_id` 外，需本地持久化单调递增的 `last_verified_server_ts`，若检测到系统时钟明显回拨（如倒退超过 5 分钟）则拒绝离线租约并要求联网刷新；
   - 用户导出「诊断日志包」用于排查 Bug 时，后端自动正则脱敏 `Player.log` 中的 Arena Account ID 与昵称。
