# Phase 4A 测试 fixture

本目录中与 17Lands / 轮抓日志有关的文件只用于离线单元/集成测试，不含任何玩家账号、对局 ID 或原始日志。

## 文件

| 文件 | 性质 | 说明 |
|---|---|---|
| `seventeen_lands_filters.json` | **真实响应子集** | 2026-12-10 抓取 `https://www.17lands.com/data/filters` 后裁剪为 `BLB`/`ECL` 两套；仅保留 `expansions`、`start_dates`、`formats_by_expansion`。 |
| `seventeen_lands_blb_premier.json` | **真实响应子集** | 同日抓取 `card_ratings/data?expansion=BLB&format=PremierDraft` 的前 3 行；抓取时该接口对归档系列返回的指标全为 `null`（见 Issue #53 评论与本 PR 说明），因此这份 fixture 专门覆盖"HTTP 200 但无可用指标"的防护路径。 |
| `seventeen_lands_ratings_sample.json` | **结构真实 / 数值示例** | 字段名与真实响应一致（`mtga_id` / `ever_drawn_win_rate` / `drawn_improvement_win_rate` / `avg_seen` / `avg_pick`），数值为示例值，用于验证指标映射、`grade` 派生与缓存写入；**不代表真实卡牌数据**。 |
| `player_log_quickdraft_trk.log` | **真实结构 / 已脱敏裁剪** | 用户实机 TRK Quick Draft（42 抓，`QuickDraft_TRK_20261208`）的 `Player.log` 子集：保留真实 CardIds、包序/选择序与最终 42 张 pool；UUID/`CourseId` 替换为确定性假值，删除 cosmetics/styles 与所有无关行。用于 4A-4 解析 → 落库 → 重复回放幂等回归。 |

## 许可与署名

- 17Lands 来源：<https://www.17lands.com>，公开评分数据/公开数据集按 **CC BY 4.0** 使用；运行期使用规范见 <https://www.17lands.com/usage_guidelines>。
- 本项目仅在测试中携带上述最小子集，并在应用内保留 17Lands 署名（`docs/THIRD-PARTY-NOTICES.md`、DashboardFooter）。
- 不下载、不缓存 17Lands 响应中的卡图 URL；`url`/`types`/`rarity` 等字段不入库。
- `player_log_quickdraft_trk.log` 为本地脱敏裁剪切片，不包含账号/设备信息与完整原始日志；未脱敏 `Player.log` 不入库（项目红线）。
