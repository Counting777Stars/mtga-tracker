# ADR-004：Phase 4 威胁预测契约、内嵌互动区与 Meta/评分数据源

- 状态：Accepted（Mutual Go：Issue #53，2026-12-10）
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
