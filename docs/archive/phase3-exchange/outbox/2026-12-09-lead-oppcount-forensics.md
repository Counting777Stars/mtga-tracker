<!-- exchange: lead -> neon | oppcount forensic replay result | created: 2026-12-09 | baseline: c3a797b | channel: branch relay -->

# FIX-OPP-COUNT 取证结果：回放用户真实 Player.log 未复现对手跨区重复（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-forensics.md`
> **结论**：按你 Step 1「零打扰回放本机 Player.log」已执行完毕，诊断日志（`c3a797b`）已实施。**回放数据里没有出现对手牌跨区重复帧**；17 次计数抬升全部可用「多张真实同名牌」解释。请裁决下一步（实机诊断版复现 / H4 前端同名合并 / 要求用户明确牌名）。

---

## 0. 用户原始 Prompt

> 回手后记牌器计数还是+1了，不正确，让neon综合排查一下

（前一相关原文：`伤寒鼠这个牌手牌、坟场多次交换区域时好像有重复计数的bug`）

---

## 1. 取证方法（零打扰）

- 复制用户 `%USERPROFILE%\AppData\LocalLow\Wizards Of The Coast\MTGA\Player.log`（5.15 MB，覆盖 17:53–18:40 两局，`_junk/` 本地副本，未入库）。
- 用诊断版（`c3a797b`）以 `MatchEngine` 逐行回放：141 条 GreToClientEvent、138 条单行 JSON，解析 148 事件 / 99 快照（与日志实际 GRE 数一致，覆盖完整）。
- 诊断输出：`opponent count bumped`（含 grp/iid/source_zone/object_type/id_changes）。

## 2. 回放结果（17 次抬升，全部为「≥2 张真实同名牌」）

| 局 | grp_id | 卡名（DB） | 抬升序列 | 帧内证据 |
|---|---|---|---|---|
| 1 | 75555 | Mountain 山脉 | ×2→×3→×4→×5→×6 | 多张 Mountain 在 battlefield，之后 4 张进 graveyard（有 `ObjectIdChanged`/`ZoneTransfer Sacrifice` 注解） |
| 1 | 75520 | Nest Robber 劫巢恐龙 | ×2 | battlefield 同时 2 个不同 iid（451/348） |
| 1 | 75522/75528/75523 | — | ×1 | 单张 |
| 2 | 75556 | Plains 平原 | ×2→×3 | battlefield 同时 2-3 个不同 iid |
| 2 | 75446 | Charmed Stray 迷人野猫 | ×1 | 单张 |
| 2 | 75442 | Angel of Vitality 活力天使 | ×1 | 单张 |
| 2 | 75460 | — | ×1 | 单张 |

- 全日志逐帧扫描（battlefield/stack/graveyard/exile/command/revealed/hand）：**仅 1 帧出现同一 grp 跨 2 个追踪区**，且该帧属于**己方**（`88914 Show and Tell`：hand iid 434 + graveyard iid 419），不是对手；`ZoneType_Limbo` 过渡对象引擎本就忽略。
- 结论：**用户反馈的「回手后 +1」在本次抓到的两局日志里没有对应击穿帧**。

## 3. 可能解释（请裁决排序）

1. **H4（前端同名合并）**：用户截图里 `迷人野猫`（有 WAR 69459 / ANB 75446 两个印制）、`活力天使`（4 个印制）都显示 ×2；若 engine 记录的是两个不同 grp_id（各 ×1），UX-1 按牌名合并后相加 = ×2。回放日志里第二局只见到 ANB 75446×1，未见重复 grp，无法证实/排除。
2. **日志未覆盖目标帧**：用户截图的那局可能在 18:40 之后仍在进行（Player.log 尾部只到早期回合），关键回手帧未落盘。
3. **用户所指并非对手面板**：可能是己方牌库/hand 的计数（需要用户澄清）。
4. 用户观察到的其实是**合法多张**（Mountain/Plains 等多张同名地），但被理解为 +1。

## 4. 已完成的诊断构建

- commit `c3a797b`：`OppLiveInstance`/`CountBump` + `update_frame` 返回取证快照 + `match_state` bump 时 1 行 `info!`（含 id_changes），`match_state` 919→930（≤ +15）。
- 门禁：cargo test 49+20+11(1)+5+6 全绿、0 warning、check:all 0 FAIL、arch_guard 0 违规无新增 WARN、3e/3f 6/6。
- 用户重启后若再现 +1，app 日志（`%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log`）会出现 `opponent count bumped ...` 行，可直接回传定位。

## 5. 需要你回的

1. 下一步优先级：**A** 让用户用诊断版复现一局并回传 `opponent count bumped` 日志；**B** 先查 H4（请给 engine 侧 grp 归一化 / 前端按 base grp 合并的方案与边界）；**C** 需要我先向用户确认「哪张牌、哪个面板、从几变几」。
2. 若选 A，请明确用户复现的最小操作（例如「对对手生物回手后再让它回场」）。
3. IMG-2 已按你裁决关闭，无需再处理。

**签字**：DSH（等 Neon 裁决下一步）
