# ADR-004：Phase 4 威胁预测契约、内嵌互动区与 Meta/评分数据源

- 状态：Accepted（Mutual Go：Issue #53，2026-12-10；4B-1 修订：Issue #96，2026-12-11）
- 日期：2026-12-10
- 关联：Issue #53 / Phase 4A-1 首个实施 PR（`feat/53-4a1-seventeen-lands`）
- 影响层级：Tier 2（IPC 契约、数据源与合规、UI 信息架构）

## Context（为什么必须做决定）

Phase 4 拆成 4A（限制赛免费战术引擎）与 4B（全赛制 Meta 原型 + 构筑/争锋威胁预测）后，必须在 4A 就冻结跨端契约与数据源边界，否则 4B 会返工。用户与 Neon 在 Issue #53 已确认：

- 4A 负责 17Lands 评分缓存、威胁/开放费用互动引擎、内嵌互动区 UI、轮抓/现开落库（sample-gated）。
- 4B 才做 Meta 数据（首批 6 赛制，去除 Alchemy），数据只能来自离线生成的静态快照。
- 4A 的 IPC 结构要为 4B 预留扩展位，但**不能**把 4B 的重量级数据塞进每帧快照。

同时，实施期实测发现两个必须写进决策的外部约束：

1. 17Lands 的 [Usage Guidelines](https://www.17lands.com/usage_guidelines) 明确**不鼓励自动化抓取其 API**，并给出「新系列上线前 12 天不得在第三方工具展示」的 embargo 请求；公开数据集（CC BY 4.0）才是被鼓励的渠道。
2. 17Lands 网站在中国大陆网络环境下可达性不稳定，且 `/card_ratings/data` 可能返回 HTTP 200 但指标全为 `null` 的响应；任何自动同步都必须以「不污染缓存、不阻塞对局」为前提。

## Decision（决定了什么）

### 1. 威胁预测 IPC 契约（4A-2 冻结「信封」，不冻结算法）

- `MatchLiveSnapshot` 增加可选字段 `threatPrediction`，与既有单帧通道 `overlay:match_update` / `get_live_match_snapshot` 复用，不新增事件通道（启动补帧天然覆盖）。
- `ThreatPredictionSnapshot` 只携带当前帧的小对象（`schemaVersion`、`generatedAtMs`、`ratingsSource`、`items[]`、`archetypeCandidates[]`、`selectedArchetypeId`、预留 `opponentCommanderGrpId`），单帧目标 ≤3KB；`items` ≤10 条，**不包含** 4B 的原型卡表明细。
- 4B 的 Meta 原型卡表/互动池走**独立查询命令**（如 `get_meta_archetype_cards`），不进入高频快照。
- Rust 只下发 id、分数、枚举与 **i18n key + 参数**，绝不下发本地化文案；`ptText` 由结构化 P/T 字段在前端拼装。
- 4A 启动时不向 4B 的 SQLite 表做任何迁移；4B 的表在 4B 子 RFC 中通过 `PRAGMA user_version` 递增新增。

### 2. 交互区信息架构：内嵌，不新增独立挂件

- 取消原「独立可拖拽 `LimitedTricksWidget`」方案，威胁/互动预测区作为 **`ThreatTricksSection` 内嵌在既有 `OpponentPanel`**（标题 → 原型候选栏（4B）→ 开放法术力行 + 手动覆盖 → 可折叠威胁互动区 → 已见对手牌列表）。
- **不新增第 5 个布局锚点**：复用 `OpponentPanel` 的 `DraggableOverlayPanel` / `Hotzone` / `requestHotzoneResync()`；高度变化纳入既有热区重同步。
- `set_manual_open_mana` 的 live 手动覆盖控件在 4A-3 补齐（此前只有 Mock 链路）。

### 3. 17Lands 评分数据（4A）

- 来源：`https://www.17lands.com` 的公开评分接口，字段映射以实测为准（`ever_drawn_win_rate`→`gih_wr`、`drawn_improvement_win_rate`→`iwd`、`avg_seen`→`alsa`、`mtga_id`→`cards.arena_id`）；`grade` 为本项目自定义派生，不冒充 17Lands 官方评级。
- 合规约束（硬性）：
  - **仅用户显式触发**同步（DevTools/设置页按钮）；4A-1 不做后台自动抓取，自动触发方案须 Neon 重新裁定后才可加；
  - 7 天 TTL + 单飞 + 失败节流；失败/异常响应绝不覆盖既有缓存；
  - **12 天 embargo**：系列上线不足 12 天时拒绝自动同步（`RATINGS_SET_EMBARGOED`），`force` 允许开发期显式绕过；
  - HTTP 200 但全部指标为 `null` 视为错误（`RATINGS_EMPTY_PAYLOAD`），不落库；
  - 响应中的卡图 `url` / `types` / `rarity` 不入库、不下载（不碰 WotC 资产红线）；
  - 串行请求 + ≥300ms 间距 + 固定 UA；应用内保留 17Lands 署名与 usage guidelines 链接。
- 已知风险：中国大陆直连 17Lands 可能失败（本机实测 TLS 连接失败）。若实机验证不可达，4A-1 的同步入口继续保留但只能手工导入/离线快照；是否切换为「离线评分快照（公开数据集/授权）」由 Neon + 用户另行裁定。

### 3a. Hover 信息分层与 `CardMeta.limited_rating` 回填（Issue #64）

- 限制赛/轮抓的卡牌悬停信息卡分三层展示：**17Lands**（GIH WR / IWD / ALSA / grade；无数据显示统一「暂无 17Lands 评分」）、**威胁评估**（命中时显示 `[tier] 威胁分 xx/99` + reasons）、**互动提示**（trick tags）。实机与调试台/Mock 共用同一 `CardHoverPreview` 渲染路径。
- 实机 `CardMeta.limited_rating` 由 `lookup_cards_batch` / `lookup_card` 从 `limited_ratings` 回填：arena_id 优先，缺失时按 `(set_code, name_en)` 回退；多赛制优先级与威胁引擎共用 `db::limited_ratings_repo::{PREMIER_PRIORITY, SEALED_PRIORITY}`，查询参数 `formatKey` 缺省按 Premier、含 `sealed` 按 Sealed 优先级；全 `null` 评分行不展示。
- `sync_limited_set` 成功后广播 `cards:ratings_synced`（setCode），Dashboard/Overlay 各自重查本窗口 `cardCache` 中该 set 的卡牌（`fetchImages:false`），保证同步后悬停评分即时刷新；Premier↔Sealed 赛制切换时按新 `formatKey` 重查一次。
- 不引入人工手写卡评/外部攻略抓取；"卡牌简评"仅由 17Lands 量化指标与引擎结构化 reasons 组成，无数据时不伪造文案。

### 3b. 互动 trick 功能标签（Issue #72）

- `engine/threat_eval.rs::trick_reasons` 按固定战术优先级输出 8 类功能 key：`counter → removal → bounce → protection → combatTrick → tapControl → cardDraw → flash`，不再输出泛化 `instantInteraction`（可互动牌本来就是瞬间/闪现，无信息量）。`counter` 还覆盖软反击/放逐咒语/回手咒语（`spell an opponent controls + exile it`、`exile target ... spell`、`return target spell ... owner's hand`，Issue #77）。
- 行内 pill 只取第一个命中功能类；无功能类（仅 `rating`）时不渲染 pill。悬停仍展示全部命中标签 + 17Lands rating。
- 前端按 reason key 映射颜色（`src/lib/trickTags.ts`），不依赖翻译文案；`CombatTrickCandidate.tagKeys` 携带后端 key（不改变 IPC 契约），Mock 示例同步补 key。
- 威胁行不再重复显示生物身材（`rightSubtext` 移除），身材统一在悬停卡面查看。

### 3c. 开放费用自动识别（Issue #75）

- 正式 UI **取消手动/自动模式**：威胁互动区始终使用后端自动识别的 `opponentOpenManaTotal/Colors`，不再提供 WUBRG/`−/+`/Auto 手动覆盖控件。
- 前端不再读取 `MatchLiveSnapshot.manual_open_mana` 决定展示；后端 `set_manual_open_mana`、`manualOpenMana` 快照字段与 `ThreatService::predict(manual)` 入参**保留但标为 deprecated / internal-only**，避免破坏既有跨端契约与测试；运行期正式路径恒走自动值。
- 牌库面板 Header 改为整条按钮点击折叠（锁定态），编辑态禁用按钮点击以保留拖拽。

### 4. 4B Meta 数据源与托管（方向冻结，4B 子 RFC 细化）

- 数据源：**MTGTop8 + magic.gg / melee.gg 官方赛事牌表**离线汇总（用户拍板，规避 MTGGoldfish 条款/反爬风险）；不使用客户端直连抓取。
- 生成：独立 `meta-data` 分支 + 每周 GitHub Actions，产出**每赛制一个** JSON（`schemaVersion`/`generatedAt`/`source`/`license`/`attribution` + 聚合统计；不含原始牌表、卡图或规则文本）。
- 分发：`cdn.jsdelivr.net` 主源 → GitHub Release asset 兜底 → 本地 SQLite 7 天缓存（过期仍可用 stale）→ 高级设置「自定义快照 URL」兜底；默认不打进安装包。
- 赛道身份：`format_key → metaFormatKey` 映射（Standard/Pioneer/Historic/Timeless/Standard Brawl/Historic Brawl；Alchemy/AI Bot/unknown 不出预测）在 4A-2 一并落定，禁止在 4B 重新发明。

### 4B-1 修订（2026-12-11，Issue #96 Mutual Go；U2 覆盖本文件第 4 节的 6 赛制表述）

- **赛制与质量**：最终覆盖 5 个键——`standard` / `pioneer`（合并 Explorer）/ `historic`（`quality: "direct"`）、`historic_brawl`（`quality: "proxy"`，sample-gated）、`timeless`（`quality: "none"`，仅占位；合规数据源见 Issue #97）。**删除 `standard_brawl`**：`engine::format::meta_format_key("brawl.standard")` 返回 `None`；`alchemy` / AI Bot / unknown 继续不出预测。
- **数据源**：自动管线**仅抓 MTGTop8**（robots 允许、`Crawl-delay: 5`）；`magic.gg` / `melee.gg` 因 ToS 禁止自动抓取，不进入自动路径。管线只做聚合统计（原型占比、卡名纳入率、主备牌、样本量），不抓 Scryfall、不输出卡牌颜色/类型/角色；客户端用本地 `cards` 表解析/过滤并丢弃未命中卡。
- **快照 schema v1**：`meta/manifest.json` 带每赛制 `generatedAt/sizeBytes/schemaVersion/quality/sampleSize`；每赛制 JSON 带顶层 `schemaVersion/format/generatedAt/source/license/attribution/quality/sampleSize`，构筑赛制带 `archetypes[]`（`signatureCards/mainboardCards/sideboardCards` 均为 `nameEn + inclusionRate[+avgCopies]`），争锋带 `staples[]`。发布用单 commit 原子更新全部文件；单赛制有效样本 <8 份保留上期快照，全部失败不推送。
- **客户端同步协议**：启动静默检查仅拉 manifest（24h 内已检查或上次失败 24h 内不重试），仅当当前赛制无缓存或 manifest `generatedAt` 更新时才懒拉单文件；全局单飞、失败不覆盖有效缓存、stale 可用；manifest ≤64KB、单赛制 ≤2MB；`schemaVersion == 1` + `format` 校验；**不新增 `sha2` 等 crate**。手动「立即更新」忽略 24h 检查与失败退避，但同样不覆盖好缓存。自定义快照 URL 指向 manifest（http/https），作为最后兜底。4B-1 的 DevTools 显式更新会一次性拉取全部 5 个赛制用于验收；4B-2 起对局内按当前赛制触发单文件懒拉。
- **分发修正**：jsDelivr **不代理 GitHub Release asset**，删除该兜底；默认主源 `cdn.jsdelivr.net/gh/Counting777Stars/mtga-tracker@meta-data/meta/manifest.json`，自定义 URL 与本地 stale 缓存兜底。jsDelivr branch 缓存 12h / 浏览器 7 天与 7 天 TTL 相容，UI 显示实际 `generatedAt`。
- **SQLite/CI**：`PRAGMA user_version` 2 → 3，仅新增单表 `meta_snapshots(format_key, schema_version, generated_at, fetched_at, source_url, payload_json)`；manifest 检查时间与失败退避存 `app_settings`。`.github/workflows/meta-snapshot.yml` 每周生成，`permissions: contents: write`、`timeout-minutes: 45`、抓取预算 ≤280 请求、失败不发布；schedule 合入默认分支 `main` 后生效。
- **本 ADR 原第 4 节的 6 赛制与 Release asset 兜底表述由本小节取代**；其余 4A 契约不变。

### 4B-3 修订（2026-12-11，Issue #96 Mutual Go，收缩版）

- **用户验收后收缩范围**：非限制赛（Constructed / Historic Brawl）**只保留基本对手套牌识别**——悬浮窗展示 Top-3 原型候选（名称 + 置信度）与已识别争锋指挥官；不展示威胁/开放费用互动/备牌提醒，也不展示完整典型构筑。
- **限制赛 100% 不变**：`ThreatTricksSection` 仍只用于 limited，保留 17Lands 威胁与开放费用互动。
- **后端**：非限制赛 `ThreatPredictionSnapshot.items` 返回空，只保留 `archetypeCandidates` / `metaFormatKey` / `ratingsSource` / `opponentCommanderGrpId`；`ThreatService` 的构筑威胁评估代码保留但不再下发。
- **未采用**：聚合 `avgCopies` 的完整典型套牌、`get_meta_archetype_deck`、候选点击展开、Dashboard 正式 Meta 设置入口——作为远景目标后置，需另开 RFC；本次不新增 schema/IPC。
- **本 ADR 原 4B-3 的威胁 UI/备牌 UI 表述由本小节取代**；4B-1/4B-2 的已合并后端能力不变。

## Consequences（后果、红线、禁止事项）

- 4A 的所有新逻辑必须落在独立模块（`engine/threat_eval.rs`、`engine/mana_cost.rs`、`sync/seventeen_lands.rs`、`services/limited_ratings_service.rs`、`db/limited_ratings_repo.rs`），`engine/match_state.rs` 行数只降不增，`match_state.rs` 不得被本决策触碰。
- 不新增 crates；不新增 Tauri capability；不改 CSP。
- 任何新增的「自动拉取」路径都必须重新走 Tier 2 RFC；本 ADR 默认值是「显式触发 + 缓存 + embargo」。
- 4B 若需要变更数据源/托管方式，先开新 ADR 或 Supersede 本 ADR 的对应段落，不得在实现中静默变更。
- 公开仓库不得出现未脱敏日志、本机路径或 17Lands 原始大文件；测试 fixture 只保留最小子集并注明许可（见 `src-tauri/tests/fixtures/README-phase4a.md`）。

## References（源码、测试、历史）

- Issue #53 评论：DSH 独立复核（M1–M8）与 Neon Mutual Go + UX 修正。
- 代码：`src-tauri/src/sync/seventeen_lands.rs`、`src-tauri/src/services/limited_ratings_service.rs`、`src-tauri/src/db/limited_ratings_repo.rs`、`src-tauri/src/models.rs`（`ThreatPredictionSnapshot` 于 4A-2 加入）。
- 测试：`src-tauri/tests/phase4a_pipeline.rs`、`src-tauri/src/sync/seventeen_lands_tests.rs`。
- 外部：<https://www.17lands.com/usage_guidelines>、<https://www.17lands.com/public_datasets>、<https://www.mtgtop8.com/robots.txt>、<https://www.mtggoldfish.com/robots.txt>。
