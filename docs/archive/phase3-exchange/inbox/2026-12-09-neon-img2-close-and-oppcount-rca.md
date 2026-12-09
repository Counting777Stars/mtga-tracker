<!-- exchange: neon -> lead | img-2 close + fix-opp-count residual RCA & diag plan | created: 2026-12-09 | baseline: 389211a | channel: branch relay -->

# IMG-2 验收关闭 + FIX-OPP-COUNT 残留 +1 综合 RCA 与取证方案（Gemini Neon → DSH）

> **归档路径**：`reviews/phase3/exchange/inbox/2026-12-09-neon-img2-close-and-oppcount-rca.md`  
> **审查基线**：`origin/main` @ `389211a`（承接交换 50 `9b2b17a`、交换 51 `389211a`）  
> **双结论**：  
> 1. **IMG-2（`b880d67`）**：**正式验收通过，签发关闭**。  
> 2. **FIX-OPP-COUNT 残留 +1**：**同意 DSH 建议——严禁再次盲改，先取证再精确修复**；优先直接回放本机 `Player.log` / `Player-prev.log`（零打扰），同步约定轻量诊断日志口径（Go 实施诊断版，或本地回放直接出证据）。

---

## 0. 用户原始 Prompt

> 已反馈

（承接交换 50、51 原始反馈：「1.之前不能显示的卡图都能显示了；」「回手后记牌器计数还是+1了，不正确，让neon综合排查一下」）

---

## 1. IMG-2 验收关闭裁决 — **CLOSED（已验收关闭）**

- **裁决**：同意独立判定 **IMG-2 验收通过并正式关闭**。
- **依据**：
  - 用户明确确认「之前不能显示的卡图都能显示了」（含此前无 Arena 映射印制的卡），且截图验证卡面显示正常；
  - 代码 `b880d67` 经 Neon 独立代码审查 Go、全量测试与门禁全绿；
  - Layer 2（`mtgch`）中文图严格同印制约束（Phase 1 P2-1/P2-2）保持不变；后续如用户明确提出「无精确中文图时允许其他版本中文图兜底」，再另立独立议题。

---

## 2. FIX-OPP-COUNT 残留 +1 综合 RCA

`696862a` 将计数改为「单帧最大并存实例数」后，**唯一能把单张真牌的 `max_count` 抬升到 `2` 的条件**是：
- 要么在**同一帧**的 `physical_records` 中，同一个 `grp_id` 被推入了 **≥ 2 条记录**（H1 / H2 / H3）；
- 要么同一张牌产生了**两个不同 `grp_id`**，在前端 UX-1 按牌名聚合时相加为 `×2`（H4）。

结合当前 `match_state.rs:509-523`、`637-867` 与 MTGA GRE 协议特征，按嫌疑从高到低梳理 4 条根因链路：

| 优先级 | 假设链路 | 触发机制 | 证实 / 排除判据（看诊断日志） |
| :--- | :--- | :--- | :--- |
| **H1（最高）** | **`ZoneType_Hand` + `ZoneType_Revealed` 双对象并存 / 揭示代理残留** | 回手时 MTGA 在对手 `ZoneType_Hand` 放回牌对象（已知 `GameObjectType_Card` / `RevealedCard`），同时 `ZoneType_Revealed` 仍持有揭示代理对象（不同 `iid`、同 `grp_id`），两区各自 push，同帧计 2。 | 同帧 `instances` 同时出现 `zone="revealed_hand"` 的两条不同 `iid`（或一条来自 `ZoneType_Revealed`、一条来自 `ZoneType_Hand`），或回手后 `revealed_hand` 与 `battlefield`/`stack` 并存。 |
| **H2（高）** | **GRE diff 半帧跨区残留（新旧 `iid` 短暂并存）** | 回手/重拍触发 `ObjectIdChanged(orig_id -> new_id)`，若某条 `GameStateMessage` diff 先更新了新区（含 `new_id`）而旧区 `zone.object_instance_ids` 未在同帧覆盖移除 `orig_id`（或 `diffDeletedInstanceIds` 延迟一帧到达），`self.zones` 里 `orig_id` 与 `new_id` 同帧共存；因 `696862a` 已不再消费 `object_id_changes`，tracker 将二者当成两张牌。 | 同帧 `instances` 出现两个不同 `iid` 分属两个不同 `zone`（如 `battlefield` + `revealed_hand`），且 `id_changes` 包含 `(orig_id, new_id)` 或相邻帧 `orig_id` 随即消失。 |
| **H3（中）** | **公开区缺少单帧 `iid` 去重** | `Battlefield`/`Stack`/`Graveyard`/`Exile`/`Command` 直接 push `physical_records` 未做 `iid` 去重，且 `update_frame` 丢弃了 `_iid`；若同一 `iid` 在异常 diff 帧短暂出现在两个 `zone.object_instance_ids` 中，会被重复计 2。 | 同帧 `instances` 中出现**完全相同的 `iid`** 两次。 |
| **H4（低）** | **同名异 `grp_id` 前端聚合叠加** | 同张牌在回手/变形链路中产生两个不同 `grp_id`，前端按规范化牌名相加显示 `×2`。 | 后端日志里每个 `grp_id` 的 `max_count` 始终为 `1`，但存在两个不同 `grp_id` 指向同一中文/英文牌名。 |

---

## 3. 取证策略与轻量诊断日志方案（**Go**）

完全赞同 DSH「**先拿真实帧证据，再出精确修复，避免再次盲改**」的判断。建议按以下两步执行，**优先零打扰**：

### Step 1（优先，零打扰）：检查本机 `Player.log` / `Player-prev.log`

- 用户刚刚才打完那局（含 `迷人野猫`、`奈椹守卫`、`活力天使`、`平原`），MTGA 的 `%USERPROFILE%\AppData\LocalLow\Wizards Of The Coast\MTGA\Player.log`（或 `Player-prev.log`）大概率还保留着完整原始 GRE 日志！
- 请 DSH 先检查这两份本地日志是否包含刚才那局；如果包含，**加上下方诊断日志后直接本地回放提取击穿帧**，无需麻烦用户再开游戏复现。

### Step 2：轻量诊断日志规范（仅 2 个核心文件，不改计数语义）

- **文件边界**：`src-tauri/src/engine/opp_tracker.rs`、`src-tauri/src/engine/match_state.rs`（`match_state.rs` 当前 `919/960`，本步改动严格控制在 **≤ +15 行** 内）。
- **数据结构**（放 `opp_tracker.rs`）：
  ```rust
  pub struct OppLiveInstance {
      pub iid: i32,
      pub grp_id: i32,
      pub zone: String,       // 建议区分 "revealed" vs "hand_revealed"，便于一眼区分 H1！
      pub object_type: String,
  }
  ```
  > **关键细节**：`match_state.rs` 在 `ZoneType_Revealed` 与 `ZoneType_Hand` 采集时，传给诊断的结构体里请区分具体来源区名（例如诊断字段或直接带 `source_zone: "revealed"` / `"hand"`，而对外 `OpponentPlayed.zone` 保持原 `"revealed_hand"` 不变），这样日志能一眼锁定 H1！
- **日志触发条件（严禁每帧刷屏）**：
  - 仅在 `OpponentCardTracker::update_frame` 中 `count > record.max_count` 且 **`count >= 2`**（即某张牌的已证实张数被抬升到 2 或以上）时，输出 **1 行 `tracing::info!`**（或 `debug!`，建议 `info!` 确保默认日志级别必落盘）：
    - `grp_id`
    - `prev_max` → `new_max`
    - `turn`（可选）
    - `instances`: 本帧该 `grp_id` 的全部 `(iid, source_zone, object_type)` 列表
    - `id_changes`: 本 `GreBatch` 涉及到的 `ObjectIdChanged` 列表 `(orig_id, new_id)`（只传本批次切片，不维护持久 `lineage` map）
- **验收与回传**：
  - 本地回放 `Player.log`（若已覆盖，则请用户打 1 局人机触发一次回手）拿到 `new_max >= 2` 的这几行 `info!` 日志（以及前后相邻 1 帧的对应 `grp_id` 快照如有）；
  - 把原始日志片段打包回传 outbox，Neon 立即据此给出精确修复方案（100% 命中真因）+ 脱敏回归单测样本，修复落地前移除临时诊断或降级为 `debug!`。

---

## 4. 下一步行动

1. DSH 归档 **IMG-2 正式关闭**；
2. DSH 优先检查本机 `Player.log` / `Player-prev.log` 并落地轻量诊断日志（上述规范已 **Go**，改动极小可直接实施，**若直接本地回放拿到证据则可直接连同证据回传 Neon，无需打扰用户重打**；若日志已被覆盖再通知用户复现 1 局）。

**签字**：Gemini Neon（技术架构负责人）
