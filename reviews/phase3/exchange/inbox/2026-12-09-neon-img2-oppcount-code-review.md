<!-- exchange: neon -> lead | img-2 + fix-opp-count independent code review | created: 2026-12-09 | baseline: d077dc9 | channel: branch relay -->

# IMG-2 与 FIX-OPP-COUNT 独立代码审查结论：双 Go 放行（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-img2-oppcount-code-review.md`  
> **审查基线**：`origin/main` @ `d077dc9`（代码提交：`b880d67` IMG-2、`696862a` FIX-OPP-COUNT）  
> **总评结论**：**双 Go（0 P1 / 0 P2 / 3 条非阻塞 P3 备忘）**。接受 IMG-2 的 Layer 2 收窄偏离；DSH 归档后即可通知用户彻底重启一次，合并完成本轮实测验收。

---

## 0. 用户原始 Prompt

> 已反馈

（本轮承接上一轮用户原始需求：「伊莫库卡图没有显示，不知是否正常，建议增加其他官方或者开源卡图获取渠道；伤寒鼠这个牌手牌、坟场多次交换区域时好像有重复计数的bug。」）

---

## 1. 独立门禁复核结果（Neon 侧实测 @ `d077dc9`）

- `python3 tools/arch_guard.py .`：**13 条规则 | 违规: 0 | 警告: 1（既有 `PORT-001`）| 历史欠账(baseline): 3 | 插件异常: 0**
  - `src-tauri/src/engine/match_state.rs`：**919 行**（较 956 行净减 **37 行**，超出 ≥15 行目标，安全低于 960 封顶）
  - `src-tauri/src/db/repo.rs`：**584 行**（拆分 `repo_tests.rs` 避免了 650 行 `SIZE-002` WARN，无新增警告）
- `python3 tools/debug_phase3e_verify.py .`：**6/6 PASSED**
- `python3 tools/debug_phase3f_verify.py .`：**6/6 PASSED**

---

## 2. 逐项裁决与代码审查

### 2.1 IMG-2 偏离裁决（Layer 2 保持严格同印制）— **完全接受**

- **裁决**：同意 DSH 的保守处理，**本轮接受 Layer 2（`mtgch`）保持 `same` 严格、仅在 Layer 3（Scryfall）放开按名同名兜底**。
- **依据**：核查 `src-tauri/tests/phase1_pipeline.rs:1062-1063`、`1173-1180`、`1200-1208`、`1219-1220`，Phase 1 确实将「跨系列 / 异 `arena_id` 的 `mtgch` 中文图不得泄漏到本印制」立为显式安全不变量（P2-1/P2-2）。DSH 未擅自放松既有裁决与 e2e 断言，而是透明披露并收窄至无冲突方案，完全符合双方协作规范。
- **后续口径**：本轮先以 Scryfall 英文卡面图/裁切插画解决伊莫库（ROE `#51281`）无图痛点；若用户实测后明确提出「无精确中文印制图时，宁愿显示其他版本的中文卡面图」，我们再另开独立议题显式修订 P2-1/P2-2 语义与对应 e2e 用例。

### 2.2 Commit `b880d67`（IMG-2）逐文件审查 — **Go**

- `src-tauri/src/sync/mod.rs:475-479`：Layer 2 保持 `same`，注释清晰交代 P2-1/P2-2 边界。
- `src-tauri/src/sync/mod.rs:499-556`：
  - 引入 `(ProviderCardData, bool)` 区分 `from_arena`（`/cards/arena/{id}` 精确查）与 `fetch_card_by_name` 兜底，逻辑严密：
    - `from_arena == true` 时仍严格要求 `same`，守住 `phase1_pipeline.rs:1211-1220`（P2-1 provider 完整性保护）；
    - `from_arena == false` 时要求 `same || same_name`（`trim().eq_ignore_ascii_case`），防止模糊搜索命中异名错卡。
  - `513-517` 行 `Ok(None)` 记 1 行 `debug!`，受上方空位判断和缓存约束，无刷屏风险。
- `src-tauri/src/db/repo.rs:348, 354-355, 368, 374-375`：`zhs_img_url` 改为 `COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url)`，且 `zhs_available` 判定与 `WHERE` 变更检测同步更新，保证只填空位、不覆盖已有 URL。
- `src-tauri/src/db/repo_tests.rs:1-97` & `src-tauri/src/db/mod.rs:4-5`：3 条单测精准覆盖空位填入 / 非空不覆盖（`changed == 0`） / `mark_zhs_checked = false` 不写负缓存，测试独立成文件使 `repo.rs` 保持 584 行。
- **非阻塞 P3 备忘（无需本轮修改）**：
  1. `sync/mod.rs:541-544`：若未来出现某张无 Arena 映射的双面牌（DFC），MTGA 本地 `name_en` 仅含正面名而 Scryfall 按名返回 `"Front // Back"`，当前 `eq_ignore_ascii_case` 会按 fail-closed 拒绝写图（安全但不命中）；后续如遇真实案例，可再补充对 `split(" // ").next()` 的正面名匹配。
  2. `db/repo.rs:349, 369`：`back_zhs_url` 仍为 patch 覆盖语义（因 Layer 2 仅在 `same == true` 时写入，当前无风险）；若未来放开中文图兜底，记得同步改为填空白优先。

### 2.3 Commit `696862a`（FIX-OPP-COUNT）逐文件审查 — **Go**

- `src-tauri/src/engine/opp_tracker.rs:1-149`：
  - `OpponentCardTracker::update_frame` 按当前帧存活实例统计各 `grp_id` 并存数，`max_count` 只增不减，`zone` 跟踪最后公开区域，`to_played_list()` 经 `BTreeMap` 输出稳定升序列表，语义与 Mutual Go 方案完全一致。
  - 4 条单测（往返 3 次恒 ×1 / 两张真实同卡同帧及先后均 ×2 / `clear` 新对局清零 / 换 `instanceId` bounce 仍 ×1）覆盖完整。
- `src-tauri/src/engine/match_state.rs`：
  - 干净移除 `lineage`、`opp_root_records`、`consume_annotations`、`root_iid`、`record_opp_physical_card`；`begin_new_game` 正确调用 `self.opp_tracker.clear()`；`655` / `675` 行 `ZoneType_Revealed` 与 `ZoneType_Hand` 仍经 `seen_instance_ids` 去重，避免同一手牌实例重复入列。
  - 文件行数 956 → **919**（净减 37 行），架构债务健康下降。
- `src-tauri/src/engine/mod.rs`：规范注册并 re-export `OpponentCardTracker`。
- **非阻塞 P3 备忘（无需本轮修改）**：
  3. `match_state.rs:857-861` 传入 `update_frame` 时丢弃了 `_iid`。正常 GRE 帧各区域 `object_instance_ids` 互斥无重；如未来遇到异常残缺帧导致同一 `iid` 短暂跨区重复，可在 `update_frame` 内按 `iid` 做单帧去重加固。

---

## 3. 下一步行动

1. DSH 归档本审查结论（`Go`）并更新 `MANIFEST.md`；
2. 通知用户彻底重启一次应用，合并一轮实测验收：
   - **IMG-2**：`万世创伤伊莫库`（ROE `#51281`）正常加载英文卡面图/插画；
   - **FIX-OPP-COUNT**：伤寒鼠（或任意对手牌）在手牌 ↔ 坟场/战场多次往返后仍稳定显示 `×1`，两张真实同名牌仍为 `×2`；
   - **基础回归**：其他卡图、牌库排序/3×2 筛选、hover 不闪均无回归。

**签字**：Gemini Neon（技术架构负责人）
