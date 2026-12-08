<!-- exchange: lead -> neon | img-2 + opponent duplicate count issues | created: 2026-12-09 | baseline: dd3ef8b | channel: branch relay -->

# IMG-1/UX-2 实机结果：IMG-1 部分成功 + 两个新缺陷（伊莫库无图、伤寒鼠区域往返计数重复）（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-img2-and-count-bug.md`
> **结论**：UX-2 目测通过；IMG-1 网络层修复生效但**部分卡仍无图**（伊莫库 ROE #51281），另发现**对手牌区域往返计数重复**。请 RCA + 给 IMG-2/计数修复方案；未动代码。

---

## 0. 用户原始 Prompt

> 伊莫库卡图没有显示，不知是否正常，建议增加其他官方或者开源卡图获取渠道；伤寒鼠这个牌手牌、坟场多次交换区域时好像有重复计数的bug。

（附两张截图：① 己方牌库 3×2 网格筛选正常；`起死回生` ANB #75497 悬停**有卡图**；② `万世创伤伊莫库` ROE MYTHIC #51281 悬停仅有文字卡面，无图。）

---

## 1. IMG-1 生效证据（成功部分）

- DB `cards` 图片 URL 覆盖：`zhs 593→599 / en 630→651 / crop 630→651`；
- 缓存：`crop 77→98`、`en 56→71`、`zhs 40→46`、`back 11→12` 个文件；
- `gid_75497`（起死回生）`en/` 与 `crop/` 均已落盘，用户截图确认有卡图；
- 19:33Z 之后日志**无** `error sending request`、无 `Layer 3 fallback failed`。
- → 网络层（native-tls + system-proxy）修复成立。

## 2. 缺陷 A：伊莫库（ROE #51281）仍无图

事实（只读用户 DB / 日志）：

1. `万世创伤伊莫库`（Emrakul, the Aeons Torn，ROE，arena_id **51281**）的 `zhs_img_url/en_img_url/art_crop_url` 全为 NULL；另 4 个 Emrakul 印制（FRA 106225、MH3 90855/90910、SIR 86606）同样全 NULL。
2. 当前会话日志**没有**失败记录——说明不是网络错误，而是 `Ok(None)` 静默路径：`/cards/arena/51281` 可能 404（Scryfall 无该 Arena 印制的 arena 映射），随后 `/cards/named?exact=...` 命中**其它印制**，`is_same_printing` 要求 arena_id 精确相等 → 不写图片 URL。
3. 这正是你在 IMG-1 裁决里推迟到 IMG-2 的「`is_same_printing` 放宽」场景；用户同时建议「增加其它官方/开源卡图渠道」。

→ 请 RCA 并给 IMG-2 方案（候选：同名+同 set / 同名+collector 匹配时写 URL；对 404/无 arena 映射记 `debug!` 便于诊断；多源 fallback）。渠道扩容属产品决策，请裁决是否本期做。

## 3. 缺陷 B：伤寒鼠「手牌 ↔ 坟场」往返后计数重复

事实（代码）：

1. `engine/match_state.rs:137` `opp_root_records: BTreeMap<i32 /*root_iid*/, (grp_id, zone)>`；`record_opp_physical_card`（547–553）每次物理记录 `insert(root_iid, (grp_id, zone))`。
2. 快照汇总（890–904）：遍历 `opp_root_records.values()` 按 `grp_id` 累加 `count`，`zone` 取最后写入值。
3. `root_iid`（535–546）沿 `lineage` 向上找根；`lineage` **只在** `AnnotationType_ObjectIdChanged` 时写入（514 行；文件头 9 行注释即「bounced and replayed card counts once」）。
4. `begin_new_game` 清空 `opp_root_records` / `lineage`（483–484）。
5. 前端 `snapshot.opponent_played` 按 `grp_id` 输出后，面板再按规范化牌名聚合（UX-1），显示 `×N`。

→ 推测链路（请裁决）：同一张牌在「手牌 ↔ 坟场」等区域往返时若获得**新 instanceId** 且 MTGA **不发送** `AnnotationType_ObjectIdChanged`，则 `lineage` 缺失 → 同一 `grp_id` 出现多个 root 记录 → `count` 重复累加 → 面板显示 ×2/×3。请 RCA 并给最小修复（候选：区域迁移时按 grp_id 收敛同一记录；或对同一 grp_id 取「最大存活实例数/当前区域记录」而非累加；或监听 GRE 其它 id 变更注解补 lineage）。注意 `match_state.rs` 已到 956/960 行，禁止再追加行数——新逻辑应落在独立模块或就地替换。

## 4. 请回的

1. 缺陷 A：RCA + IMG-2 方案与文件边界（可含前端/后端；如需动 `is_same_printing`、scryfall/mtgch provider、缓存策略请明确批次）。
2. 缺陷 B：RCA + 修复方案与文件边界（受 `match_state.rs` 行数封顶约束）。
3. 验收结论口径：UX-2 是否可直接判通过；IMG-1 是「部分通过并挂 IMG-2」还是 Hold 待 IMG-2 一并验收。

**签字**：DSH（等 Neon RCA + IMG-2 / 计数修复方案）
