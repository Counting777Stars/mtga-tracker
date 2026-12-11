# Phase 4B-1：离线 Meta 快照管线（MTGTop8 → 冻结 JSON）

从 [MTGTop8](https://mtgtop8.com/) **离线**聚合构筑/争锋 Meta 统计，产出 Neon 已冻结的
静态 JSON（`schemaVersion=1`），供仓库 `meta-data` 分支与后续客户端消费。

本目录只做"抓取 → 解析 → 聚合 → 校验 → 写盘"；不修改 Rust/前端、不提交 git，
也**不把任何真实抓取内容写进仓库**：仓库内只有本管线代码、README 与**合成** fixture。

## 目录

| 文件 | 职责 |
|---|---|
| `pipeline.py` | CLI + 抓取编排 + 保留策略 + 原子写盘（入口） |
| `config.py` | 冻结赛制键、抓取预算/延迟/超时、聚合门槛等全部常量 |
| `fetcher.py` | 礼貌延迟/总请求预算/固定 UA/连接与读取分离超时/ISO-8859-1 解码 |
| `mtg_parse.py` | MTGTop8 赛制页/赛事页/牌表页解析（纯标准库） |
| `aggregate.py` | 原型、metaShare、inclusionRate、avgCopies、staples 聚合 |
| `schema.py` | 输出 schema 构造、确定性序列化、严格校验、manifest |
| `fixture_site.py` | 用合成数据渲染"类 MTGTop8"页面（离线模式/测试，零网络） |
| `fixtures/site_model.json` | 合成站点数据模型（全部是 `Fixture*/Sample*/Mock*` 假数据） |
| `test_self.py` | 完全离线自测（解析/聚合/预算/保留/占位/manifest/确定性） |

零第三方依赖：仅 Python 3.10+ 标准库（`urllib`/`html.parser` 同族能力/`re`/`json`）。

## 快速开始

```powershell
# 1) 完全离线自测（零网络；内置合成 fixture）
python tools\meta_pipeline\test_self.py
# 等价入口
python tools\meta_pipeline\pipeline.py --self-test

# 2) 用离线 fixture 生成一套示例 meta/（不触网、不落真实数据）
python tools\meta_pipeline\pipeline.py `
  --offline-fixtures tools\meta_pipeline\fixtures `
  --out out\meta-sample

# 3) 真实抓取（本地调试；遵守 5s/请求，整轮约 20 分钟）
$env:HTTPS_PROXY="http://127.0.0.1:7897"; $env:HTTP_PROXY="http://127.0.0.1:7897"
python tools\meta_pipeline\pipeline.py --out out\meta-live --existing out\meta-previous
```

输出位置：`--out <DIR>` 会写出 `<DIR>/meta/manifest.json` 与
`<DIR>/meta/{standard,pioneer,historic,historic_brawl,timeless}.json`。

`--existing <DIR>` 兼容两种传参：meta-data 仓库根（其下有 `meta/`）或 `meta/` 目录本身；
用于"单赛制有效牌表 < 8 份时保留上期快照"。

## 输出 schema（schemaVersion=1）

`manifest.json`：

```json
{
  "schemaVersion": 1,
  "generatedAt": 1765000000,
  "formats": {
    "standard": {
      "generatedAt": 1765000000,
      "sizeBytes": 12074,
      "schemaVersion": 1,
      "quality": "direct",
      "sampleSize": 64
    }
  }
}
```

单个赛制文件顶层固定为：
`schemaVersion, format, generatedAt, source, license, attribution, quality, sampleSize`
再加上：

- 构筑赛制（`standard/pioneer/historic`）：`archetypes: [{ id, name, metaShare,
  signatureCards: [{ nameEn, inclusionRate, avgCopies }],
  mainboardCards: [{ nameEn, inclusionRate }], sideboardCards: [{ nameEn, inclusionRate }] }]`；
- `historic_brawl`：`staples: [{ nameEn, inclusionRate }]`；
- `timeless`：`quality:"none", sampleSize:0, archetypes:[]`（纯占位，不抓数据）。

`source` = `"MTGTop8"`；`license` = `"详见源站；仅聚合统计"`；`attribution` 指向
对应 MTGTop8 赛制页（`timeless` 指向站点首页）。**输出只含聚合统计**：没有原始牌表、
没有牌手名、没有卡图/规则文本。`schema.py` 用严格键白名单校验，未知字段直接判失败。

## 抓取预算与礼貌（`config.py` 常量，代码强制生效）

| 约束 | 值 |
|---|---|
| Crawl-delay（相邻 HTTP 请求起点间隔） | **5 秒** |
| User-Agent | 固定 `mtga-tracker-meta-pipeline/1.0 (+repo issues)` |
| 连接 / 读取超时 | **10s / 30s** |
| 响应解码 | `ISO-8859-1` |
| 整轮请求总上限（含失败请求） | **280** |
| ST / PI / HI | 最近最多 **8 场**赛事，每场最多 **8** 份牌表（Top 8） |
| EDH（Duel Commander） | 最近最多 **6 场**赛事，每场最多 **8** 份牌表 |
| 静态最坏请求数 | 73×3 + 55 + 1（Explorer 补充列表页）= **275 ≤ 280** |

- 固定赛制键：`standard`(ST)、`pioneer`(PI)、`historic`(HI)、`historic_brawl`(EDH)、
  `timeless`(无数据源)。
- `pioneer` 的 "合并 Explorer"：仅当 PI 样本仍不足 8 份时，才用剩余预算抓 Explorer（EXP）
  的最近赛事兜底；补充抓取受"剩余预算 − 后续赛制最坏预留"守卫，绝不会挤占 HI/EDH。
  正常情况（PI 样本充足）不会请求 EXP。
- 失败请求也计入 280；不重试、不并发（保持礼貌间隔）。

## 聚合口径

- `sampleSize`：该赛制本轮使用的**有效牌表**总数（有效 = 牌表页能解析出主牌区且
  去重行数 ≥8、总张数 ≥20；每份牌表按 deck id 全局去重）。
- 构筑原型至少命中 **2 份**有效牌表才独立入榜；`metaShare = 该原型牌表数 / sampleSize`
  （未达门槛的单份原型仍计入 sampleSize，但不入 archetypes，故 `metaShare` 之和可能 <1）。
- `inclusionRate = 该原型样本内带这张牌的牌表数 / 该原型牌表数`
  （主牌区、SIDEBOARD 区分开算；Duel Commander 的指挥官行归主牌区）。
- `avgCopies = 该原型样本内该牌总张数 / 该原型牌表数`（没带的按 0 计），只出现在
  `signatureCards`（主牌命中率最高的前 8 张）。
- `historic_brawl` 是 **proxy**：MTGTop8 的 `EDH` 是 Duel Commander（100 张 singleton），
  不是 Arena Brawl；`staples` 用跨全部有效牌表的主牌/指挥官区并集算
  `inclusionRate = 带牌牌表数 / sampleSize`。
- 排序固定：(数值降序, 名称 casefold 升序)；浮点固定 4/2 位小数，JSON 紧凑 UTF-8 +
  末尾换行，因此同一 `generatedAt` 下字节可复现（自测校验 sha256 稳定）。

## 保留策略与原子性

- 某赛制本轮有效牌表 < 8：若 `--existing` 有该赛制**合法**上期快照，则保留旧文件字节
  （manifest 沿用旧 `generatedAt/quality/sampleSize`，`sizeBytes` 取旧文件实际字节数）；
  旧 manifest 项只用于一致性核对，冲突时以快照文件为准并打 WARN。
- `timeless` 每轮重新生成占位（不依赖旧数据）。
- 任一数据赛制"既无新样本也无上期快照"、或输出 JSON 自检失败：整轮失败（非零退出），
  **一个文件都不写**（先完成全部抓取/聚合/校验，最后才落盘）。
- 写盘顺序：先 5 份快照，最后写 manifest（保证 manifest 指向的文件已存在）。

## 解析口径（以 2026-12 实测服务端渲染 HTML 为准）

1. 赛制页 `/format?f=ST`：只取 `LAST N EVENTS` 标题之后、`MOST PLAYED CARDS` /
   分页 / 下一标题之前的区域；行内 `event?e=<id>&f=<code>` 去重保序。
   归档下拉、Decks to Beat/Rogue Corner 里的旧 event 链接不参与。
2. 赛事页 `/event?e=<id>&f=<code>`：左侧栏每份牌表固定为
   `名次 div (class=S14)` + 缩略图链接（`?e=..&d=..&f=..` + `metas_thumbs`）
   + 原型名链接；侧栏顺序即名次顺序，取前 8 行；`<a class=player>` 从不捕获。
3. 牌表页 `/event?e=<id>&d=<deck>&f=<code>`：文本区从 `align-content:stretch` 到
   `id=card_div` 之前；`O14` 分区标题区分主牌/SIDEBOARD/COMMANDER，牌行形如
   `<div id=md... class="deck_line...">4 <span class=L14>Card</span>`。
   注意 Duel Commander 指挥官行的 id 前缀也可能是 `sb`，因此**按分区标题**而不是
   id 前缀判断主/备（id 前缀仅在分区缺失的畸形页面兜底）。

**页面结构可能变化的位置**：`LAST N EVENTS` 标题/区域结束标记、侧栏牌表行 markup、
`O14` 分区标题、`md/sb` 牌行；以及 MTGTop8 的站内格式码（如 Explorer 是否复更）。
解析失败会被统计并跳过（写 WARN 日志），不会 panic；单赛制失败走"保留旧快照"。

## 合规/许可/署名

- 只从 MTGTop8 读取公开的赛事聚合信息，遵守 5 秒 Crawl-delay 与固定 UA；
- 仓库与产物**只保留聚合统计**，不保存原始牌表、牌手名、页面 HTML；
- 输出保留 `source=MTGTop8`、`license=详见源站；仅聚合统计`、`attribution=<源站链接>`；
- 本目录 fixture 全部为合成假数据，可安全入库；不要把真实抓取结果复制进仓库。

## 测试

```powershell
# 完全离线自测（socket/urllib 全局闸门会拦截任何真实网络访问）
python tools\meta_pipeline\test_self.py
python tools\meta_pipeline\pipeline.py --self-test

# 离线 fixture 端到端：生成 + 校验 manifest.sizeBytes / schema / quality / timeless 占位
python tools\meta_pipeline\pipeline.py --offline-fixtures tools\meta_pipeline\fixtures --out out\meta-sample
```

自测覆盖：解析（区域/干扰项/名次/上限/分区/实体/编码/坏页面）、聚合（门槛/占比/
命中率/平均张数/signature/幂等 id/staples）、预算（Crawl-delay/上限/Explorer 预算守卫）、
保留（<8 保留旧快照、缺失即原子失败）、输出（manifest sizeBytes、确定性 sha256）。

## GitHub Actions（`.github/workflows/meta-snapshot.yml`）

- 触发：`workflow_dispatch` + 每周一次 `schedule`。**注意 `schedule` 只在默认分支 `main`
  上生效**（GitHub Actions 限制）；job 内 checkout 使用**触发 ref**（schedule 默认 `main`，
  `workflow_dispatch` 签出所选分支，便于在未合入 `main` 前先做只校验不推送的验证），
  `actions/checkout` 按提交 SHA 固定（v4.2.2），不引入其他第三方 action。
  **v0.4.0 发版暂时关闭 `schedule`，仅保留 `workflow_dispatch`**：先手动 dispatch 验证
  `meta-data` 分支/样本量，再恢复每周定时。
- `permissions: contents: write`；`concurrency: {group: meta-snapshot, cancel-in-progress: false}`；
  `timeout-minutes: 45`。
- 步骤：checkout main → 拉取/创建 `meta-data` 分支到 `$RUNNER_TEMP`（首次运行从空分支
  创建）→ 以该分支上期 `meta/` 为 `--existing` 运行管线到临时目录 → Python 独立校验
  schema/format/quality/sizeBytes → 全部成功才把 `meta/*.json` 拷回并**一次 commit**
  原子推送到 `meta-data`；任何失败步骤直接非零退出、不 push、不动 `main`/`develop`。
- 首次运行注意：`meta-data` 分支不存在时工作流会创建孤儿分支；此时没有上期快照，
  若任一数据赛制有效牌表 < 8（例如 Historic 恰好无近期赛事）则整轮失败、不创建分支，
  这是预期行为；等数据恢复后再手动 `workflow_dispatch` 即可。
