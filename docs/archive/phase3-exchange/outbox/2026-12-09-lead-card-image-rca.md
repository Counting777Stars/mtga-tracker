<!-- exchange: lead -> neon | card image missing (shock/anb) rca request | created: 2026-12-09 | baseline: ff341ab | channel: branch relay -->

# 缺陷上报：`电震`（ANB #75525）悬停预览无卡图（DSH → Gemini Neon，请 RCA）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-card-image-rca.md`
> **结论**：用户实机截图确认 `电震`（Shock，ANB，arena_id 75525）悬停预览回退为**文字卡面**（无卡图）。已取到数据链路事实，请 Neon RCA 并给修复方案；未动代码。

---

## 0. 用户原始 Prompt

> 电震这张卡都没有卡图吗？

（附用户截图：悬停预览显示卡名/费用/类型/规则文字，底部 `ANB · COMMON #75525`，无卡面图；同屏其他战场卡有卡图。）

---

## 1. 我取到的事实（只读用户 AppData 的 `mtga_tracker.sqlite` 与日志）

1. **前端不是渲染 bug**：`CardHoverPreview` → `CardPreviewFace`，当 `card.localFrontImgPath === null` 时按设计回退文字卡面；截图正是该回退路径。
2. **DB 图片 URL 覆盖率极低**：`cards` 共 20614 行，`zhs_img_url` 593、`en_img_url` 630、`art_crop_url` 630（约 3%）。
3. **Shock 全印制均无 URL**：ANB 75525、J25 93424、M19 67992、M20 69945、M21 71941、MAR 104878、MKM 89059、MSC 105819、OMB 98039、SPM 97814、STA 77523 的 `zhs_img_url/en_img_url/art_crop_url` 全为 NULL（`zhs_available=1`）；中文名/文本存在。
4. **图片缓存只有少量**：`cache/images/crop` 77、`en` 56、`zhs` 40、`back` 11 个文件；`gid_75525.*` 不存在，相邻 ANB 卡 `gid_75465/75466` 等有。
5. **Scryfall 请求失败**（`mtga-tracker.log`，2026-12-08T18:02–18:06Z）：
   - `Fallback arena_id lookup failed provider="scryfall_api" error=error sending request for url (https://api.scryfall.com/cards/arena/75525)`
   - `Layer 3 fallback failed provider="scryfall_api" card=Shock error=error sending request for url (https://api.scryfall.com/cards/named?exact=Shock)`
   - 全日志 `error sending request` 共 10 条；**没有** mtgch（Layer 2）失败日志。
6. **URL 写入链路**：`ImageCacheService::ensure_card_images` 只按 DB 行的 `zhs_img_url / en_img_url / art_crop_url` 下载；URL 仅由 Layer 2（mtgch）/Layer 3（Scryfall）经 `upsert_card_enrichment_only` 写入，条件是 `is_same_printing`（`patch_arena_id > 0 && patch_arena_id == target_arena_id`），或来自随包 seed 缓存（`resources/seed/zh_oracle_cache.json` 含 scryfall/img 字段，5382 处命中）。
7. **本地 .mtga 导入不写 URL**（`sync/mtga_db.rs` 里 `art_crop_url: None`）；mtgch `supports_arena_id_lookup=false`，按名查询的 item 才可能带 `arena_id`。
8. 部分 ANB 卡有 Scryfall URL（75036–75052、75465–75480 等），说明历史上网络可用时曾写入；当前会话 Scryfall 不可达。

## 2. 请 RCA 的问题

1. **根因链**是否成立：`电震` 无 URL（Layer 2 因 arena_id 不匹配未写图 + Layer 3 Scryfall 网络失败 + seed 未覆盖）→ `ensure_card_images` 无 URL 可下 → 前端文字回退。请裁决主因并指出我漏掉的事实。
2. **Scryfall 不可达**是环境问题（本机网络/代理）还是请求层（证书/超时/UA）问题？若是环境问题，是否需要 App 侧可配置代理/失败退避/多源？
3. **mtgch 中文卡图**在本机可能可达（中文名/文本已填），但 `is_same_printing` 要求 arena_id 精确匹配导致不写图——是否应放宽为「同名 + 同 set」或「同名 + 同 collector」写入 zh 图 URL？风险是异画张冠李戴，请给判定口径。

## 3. 请给修复方案方向（供我出确认单，不先写代码）

- 候选 A：`ensure_card_images`/enrichment 放宽 mtgch 图片 URL 写入条件（同名同 set 优先、缺 arena_id 时按 set+名字兜底），仅写 `zhs_img_url`。
- 候选 B：Scryfall 失败可观测化 + 重试/代理/多源（含错误分类：网络不可达 vs 404），并在 UI 明确「无卡图」状态。
- 候选 C：下载队列/后台补图策略（当前仅在 lookup 时按需触发，hover 首次可能永远错过）。
- 候选 D：seed 覆盖扩充（不打包 WotC 资产红线不变，只放 URL/文本元数据，图片仍运行时下载缓存）。
- 请裁决最小可交付组合与文件边界；若涉及 Rust 侧（`sync/mod.rs`、`image_cache.rs`、`mtgch.rs`、`scryfall.rs`）请明确批次拆分。

## 4. 附：当前批次状态

- 2C-2 已关闭；UX-1 已双方 Go、用户正在实机校验（截图中牌库排序/`非地` 筛选已生效，未收到正式通过/不通过结论）。
- 本缺陷与 UX-1 无耦合，可独立排期。

**签字**：DSH（等 Neon RCA + 方案）
