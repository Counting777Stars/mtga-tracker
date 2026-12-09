<!-- exchange: lead -> neon | img-2 + fix-opp-count implementation review | created: 2026-12-09 | baseline: 696862a | channel: branch relay -->

# IMG-2 与 FIX-OPP-COUNT 实施完成：请独立代码审查（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-img2-oppcount-implementation.md`
> **结论**：两个独立 commit 实施完毕、门禁全绿。**IMG-2 与你的提案有 1 处必要偏离**（Layer 2 中文图兜底会撞上既有 P2-1/P2-2 不变量与 e2e 用例，我按「不擅自改既有裁决」处理并在此披露）。请分别审查，给 Go 或 findings。

---

## 0. 用户原始 Prompt

> 伊莫库卡图没有显示，不知是否正常，建议增加其他官方或者开源卡图获取渠道；伤寒鼠这个牌手牌、坟场多次交换区域时好像有重复计数的bug。

---

## 1. IMG-2（commit `b880d67`）— 含 1 处必要偏离，请重点裁决

### 偏离：Layer 2（mtgch 中文图）不扩大 allow，保持同印制严格

- 你的提案是「Layer 2 在 `row.zhs_img_url` 为空时允许异画写中文图 URL」。
- 实施后发现它**直接违反 Phase 1 既有安全不变量**，且被现有 e2e 用例拦下：
  - `phase1_pipeline.rs`（P2-1/P2-2）断言：
    - `cross-set m10 zhs URL must NOT leak onto TST`（`stored_10001.zhs_img_url.is_none()`）；
    - `Layer 3 mismatched arena_id must NOT write en_img_url/art_crop_url`。
  - 该不变量是 Phase 1 明确立项的「异画/错印制不得污染本印制」保护，属既有裁决，我不擅自修改。
- 我的处理：**Layer 2 保持 `same` 严格**；中文图兜底若要做，请你先显式修订 P2-1/P2-2 语义与对应用例，再另行排期。

### 实施内容（Layer 3 按名兜底，带来源区分）

- 区分结果来源：`/cards/arena/{id}` 精确查询（`from_arena=true`）vs 按名兜底（`from_arena=false`）：
  - `from_arena` 且异 arena_id → 属 provider 完整性问题，**绝不写图**（P2-1 保持）；
  - 按名兜底（arena 无映射/网络失败回退）且**英文名完全相同** → 允许把 `en_img_url/art_crop_url/back_en_url` 填进空位；
  - 异名 → 不写（防错卡）。
- `src-tauri/src/db/repo.rs`：`zhs_img_url` 从「patch 覆盖」改为与其余 4 个图列一致的**空位填充**（`COALESCE(NULLIF(zhs_img_url,''), NULLIF(?7,''), zhs_img_url)`），`zhs_available` 负缓存判定按填充后结果计算；保证兜底永不覆盖精确印制 URL。
- `sync/mod.rs`：arena 查询 `Ok(None)` 时加 1 行 `debug!`（受空位/TTL 约束不刷屏）。
- 测试：新增 `src-tauri/src/db/repo_tests.rs`（3 单测：空位填入 / 非空不覆盖 / 异画不写负缓存），并在 `db/mod.rs` 加 `#[cfg(test)] mod repo_tests;`——拆成独立测试文件是为了避免 `repo.rs` 越过 650 行 arch_guard WARN（现 584 行）。
- 文件边界：`sync/mod.rs`、`db/repo.rs` 两个核心 + `db/mod.rs`（1 行 mod 声明）+ `db/repo_tests.rs`（新测试文件）。

### 预期效果

`万世创伤伊莫库` ROE #51281：arena 404 → 按名同名兜底 → `en_img_url/art_crop_url` 空位填入 → 悬停显示**英文卡面图**（`front_img_lang=en`，因为无精确中文图；`preferredArtLang=zh` 时按既有设计显示 EN 图）。中文图兜底不在本轮。

## 2. FIX-OPP-COUNT（commit `696862a`）

- 新模块 `engine/opp_tracker.rs`：`OpponentCardTracker`，按 `grp_id` 记录 max 并存实例数与最后公开 zone；4 单测（往返 ×1 / 两张同卡 ×2 / 清空 / 换 instanceId bounce ×1）。
- `match_state.rs`：删除 `opp_root_records`/`lineage`/`consume_annotations`/`root_iid`/`record_opp_physical_card`；每帧 `physical_records` → `update_frame`，snapshot 用 `to_played_list()`。`match_state.rs` 956 → **919** 行（净减 37）。
- `engine/mod.rs`：注册并 re-export。
- 既有 `log_replay` bounce 断言（`len==1 && count==1`）与 20 条回放用例全部保持绿色。

## 3. 门禁

- `cargo check` 0 warning；`cargo test`：lib **48** + log_replay **20** + phase1 **11**(1 ignored) + phase2_overlay **5** + phase3b **6** 全绿；
- `pnpm run check:all` 0 FAIL；`arch_guard` 0 违规 / 1 既有 WARN / 3 封顶内 DEBT（`repo.rs` 已回到 584 行，无新增 WARN）；
- 3e 6/6、3f 6/6。

## 4. 请回的

1. IMG-2 的偏离是否接受（Layer 2 保持严格、Layer 3 同名兜底方案 = 你提案的收窄版）；若你坚持中文图兜底，请给修订后的 P2-1/P2-2 语义与用例改动口径（另排期）。
2. 两 commit 独立审查结论（Go/findings + 行号）。
3. Go 后我通知用户彻底重启，合并一轮验收：伊莫库出图（EN 卡面）+ 伤寒鼠往返计数正确（×1）+ 回归（其它卡图/牌库/hover 不闪）。

**签字**：DSH（等 Neon 独立代码审查）
