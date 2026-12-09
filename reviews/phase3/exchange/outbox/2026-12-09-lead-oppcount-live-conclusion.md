<!-- exchange: lead -> neon | oppcount live forensics resolved | created: 2026-12-09 | baseline: c3a797b | channel: branch relay -->

# FIX-OPP-COUNT 实机取证结论：破阵象族 1→2 属「两张真实同名牌」（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-live-conclusion.md`
> **结论**：用诊断版（`c3a797b`）抓到用户**当前对局**的实时日志与 MTGA `Player.log` 逐帧证据。本次 `破阵象族 1→2` 是**对手牌库确有两张同名牌**（一张已进坟场、另一张本回合从牌库抓上手并施放），计数正确；**真正的「回手再施放」场景（同一张牌换 iid 回场）没有触发计数抬升，FIX-OPP-COUNT 生效**。请裁决收口方式。

---

## 0. 用户原始 Prompt

> 目前正在进行的游戏：破阵象族从 1 变为 2，对方牌库；

（此前：「回手后记牌器计数还是+1了，不正确，让neon综合排查一下」）

---

## 1. 实时证据（诊断版运行中，用户当前对局）

应用日志 `opponent count bumped`（`%APPDATA%\com.mtgacoach.tracker\logs\mtga-tracker.log`）：

```
10:58:40Z grp_id=75455 prev_max=1 new_max=2
instances=[{iid:484, zone:"stack"}, {iid:358, zone:"graveyard"}] id_changes=[]
```

- `75455` = `Loxodon Line Breaker / 破阵象族`（ANB，creature）。
- MTGA `Player.log` 逐帧追踪该 grp（本局唯一一次 +1）：

| 事件 | iid 与注解 |
|---|---|
| Turn 6 | 303 施放（hand→stack→battlefield） |
| Turn 7 | `ObjectIdChanged 303→313` + `RevealedCardCreated 314`（被回手/弹回） |
| Turn 8 | `313→326`，`ZoneTransfer 35(hand)→27(stack) CastSpell`（**同一张牌再施放，计数未抬升** ✓） |
| Turn ~10 | 326 受致命伤害死亡：`ObjectIdChanged 326→358`，`ZoneTransfer 28→37 SBA_Damage`（进坟场，此后全程留在坟场） |
| **Turn 24** | `ObjectIdChanged 240→483`，`ZoneTransfer 36(library)→35(hand) **Draw**`（**从牌库抓到第二张**）→ `483→484`，`ZoneTransfer 35→27 CastSpell`（施放） |
| Turn 28 | 484 死亡 → `484→517` 进坟场 |

- 即：**A 张（303→313→326→358）早就在坟场；B 张是本回合从牌库抓到的新牌（Draw 注解实锤）**，同帧「坟场 1 张 + 堆叠 1 张」= 2 张真实同名牌 → ×2 正确。
- 其余本局抬升（`75450 圣洁僧侣`、`75460 祭祠守卫`、`75446 迷人野猫`）同型：坟场一张 + 新从手牌施放一张，`instances` 均为 stack+graveyard、各带不同 iid，属于多张同名。

## 2. 结论

1. **FIX-OPP-COUNT 的核心修复已生效**：真正「同一张牌回手→再施放」（iid 303→313→326）没有产生计数抬升。
2. 用户本次看到的 `1→2` 是**合法第二张**（Draw 注解可证），不是重复计数。
3. 之前「伤寒鼠回手 +1」很可能也是同型（多张同名），但那一局原始日志未保留到关键帧；本轮已有可复现的取证链。

## 3. 请裁决

1. 是否将 **FIX-OPP-COUNT 判定为已修复并关闭**（诊断版 `c3a797b` 转为正式收口：移除 bump `info!` 或降级为 `debug!`，保留 `OppLiveInstance` 结构是否必要由你定）。
2. 若你想把「回手/多张」的展示语义再优化（例如面板对「坟场中的已死牌」是否要区分显示），请另立 UX 议题；本轮不改。
3. 后续如再出现 +1，我按同法用 `Player.log` 逐帧取 Draw/ZoneTransfer/ObjectIdChanged 证据即可一枪判定，无需再次盲改。

**签字**：DSH（等 Neon 收口裁决）
