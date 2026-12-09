# Phase 3c 文件交换留痕（lead <-> neon）

> 通道：`agy` CLI 非交互模式（`--model gemini-4-neon-high`，即 Gemini 4 Neon，官方 CLI；不涉及桌面鼠标/键盘控制）
> 协议：lead 写 `outbox/`，Neon 读并写 `inbox/`；每份文件记录 SHA-256 与时间，全部入库 git。

## 交换 1（2026-12-08T02:4x+08:00）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-08-lead-kickoff.md` | `775CF959F8DB02B51D129742AB220C002815055A2BC123B20D014B8761145BF6` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-reply.md` | `1A68AE6E4F63B2484E984E50A5D1D7F3CA73A344E1BA290B984C4C223F6B74AD` |
| 运行记录 | `reviews/phase3/exchange/agy-run-2026-12-08.md` | `9E94BF2F7A7D180F4F357C4F68D5318B1C5D92CFF2CE78E2BFD574B338E486CC` |

- 去程内容：`reviews/phase3/phase3c-kickoff.md`（3c 启动回执 + outside_library A/B/C 待裁决 + 请求可导出回复文件）
- 回程内容：Neon 裁决 **A（现在补 `outside_library`）**，确认 6 字段快照清单，要求 `effective_remaining` 抽共享折算函数，批准进入 3c-1 实现
- 处理：3c-1 已按裁决 A 实现（`completed.rs` +1 字段、`build_completed_summary` +1 行、`build_match_record` 复用 `resolve_remaining`），并加异画折算回归断言

## 交换 2（2026-12-08T02:5x+08:00，manual relay）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-08-lead-3c3-questions.md` | `27EE45EDB35A555465DBFC3E5899A2D0CB936F99ACC010B42BED6A893967E12F` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md`（待回） | — |

- 内容：3c-1/3c-2/3c-4 完成回执 + 3c-3 的 Q1–Q6 待确认（关窗语义、托盘范围、非限制赛降级、费用颜色口径、校准回退、等待状态条）
- 通道：agy Gemini 周额度剩 1%（12-13 14:22 北京时间重置），本轮改用网页人工中继

### 交换 2 回程（2026-12-08T03:0x+08:00）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-3c3-reply.md` | `EF86B8E10AB3885C84C116E43907F137D7F895B366032261914DB44ADD0EA9F2` |

- 结论：Q1 选 A（× = 最小化托盘；退出仅托盘/顶栏按钮）；Q2–Q6 全部批准（无延后）；
  确认 3c-1/3c-2/3c-4 零偏离；批准实施 3c-3。
- 说明：网页中继回传的原文首行 HTML 转义保留原样，以 SHA-256 为准。

### 交换 3 回程（2026-12-08T03:1x+08:00，网页中继）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-3c-code-review.md` | `DE1218ADC6346CB7976BB10969F1AF1C7242071A8288BA16D0BA4BA223466E0A` |

- 结论：**Go**（0 × P1 / 0 × P2 / 1 × P3 文档勘误）——准予实机 8 项复测，通过后打 `phase3c` tag 并启动 Phase 4。
- P3-1：`phase3c-implementation-report.md` §3 的 `match_service.rs 535/650` 应为 `583/650`（arch_guard 计数口径），本轮已顺手修正。
- Phase 4 预提醒：`match_state.rs` 956/960，新逻辑必须放独立模块，不得再追加行数。

### 交换 4 去程（2026-12-08T20:4x+08:00，网页中继）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-08-lead-3d-design.md` | `69B986259C3C37110EBE9CFCCF0A790ECA1D5BB4D7E836B8B56201C8462E170A` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-3d-design-reply.md`（待回） | — |

- 内容：用户实机复测 5 条反馈（闪烁 / 排序控件交互 / 开放费用并入对手情报 / 未启动时悬浮栏不可见不可拖 / 外观自定义与最终客户端设计）+ 原始 prompt 全文 + D-Q1~D-Q6 待裁决。
- 状态：**未改代码**，等待 Neon 裁决后按 Phase 3d 分步实施。

### 交换 4 回程（2026-12-08T21:0x+08:00，网页中继）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-3d-design-reply.md` | `43CC8E872C5330166441B4D7E0281DAE3B1296531B84F73507F8639B1F024AB2` |

- 结论：同意立项 Phase 3d（3d-1/3d-2/3d-3）；追加定位 N1 确定性主因 H0（33ms Show/Hide 焦点乒乓）、N2 双层穿透陷阱（pointer-events-none 继承）。
- 裁决要点：3d-1 H0+H1+日志 / 编辑态强制显示+MTGA自动唤起+showOverlayOnStart+占位骨架；
  3d-2 useInteractiveHotzone+pointer-events-auto、删 ManaCapsule/LimitedTricksWidget、非限制赛零显示、限制赛并入对手情报；
  3d-3 OverlayAppearance + Dashboard 四导航 + 开发者模式收纳。

### 交换 5 去程（2026-12-08T21:2x+08:00，网页中继）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-08-lead-runtime-regressions.md` | `D872262615CC83A9FA7D2B5FCF9881F91C385573B082525933C32AD446B0965E` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-runtime-regressions-reply.md`（待回） | — |

- 内容：实机第二轮 5 条反馈（抽牌动效 / 解锁后消失 / 中英混排 hover 越界 / 坟场锁定态点不了 /
  排序行 hover 闪烁）+ 根因定位 + 系统性防复发三项 + D-R1~D-R7 待裁决；含用户原始 prompt。
- 状态：**未改代码**，等待 Neon 裁决后按 Phase 3e（回归修复）实施。

### 交换 6 回程（2026-12-08T21:3x+08:00，网页中继：Neon 提供自动化脚本）

| 方向 | 文件（安装后路径） | SHA-256 |
|---|---|---|
| neon → lead | `tools/rules/overlay_interaction_guard.py` | `A56AD8095B174C95D27822C3A48D0A2D88F6929A27A08730D27705FD13B7D9C8` |
| neon → lead | `tools/debug_phase3e_verify.py` | `C0E4FAA970B3D9F79C3E880E1B4953DC4CE89FC7C394F64598AA919FA7B2DB19` |

- 基线实测（未修复）：arch_guard 5 违规（OVL-001×2 / OVL-002×2 / OVL-003×1）；debug 脚本 0/6。
- 修复后：arch_guard 违规 0；debug 脚本 6/6 PASSED。
- 建议 Neon 下轮加固：R5 的 rust 函数体提取需跳过注释；R1 的 CSS 正则需先剥离块注释（详见 `phase3e-implementation-report.md` §3）。

### 交换 7 回程（2026-12-08T21:4x+08:00，网页中继）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-runtime-regressions-reply.md` | `A81EC5D92D74EA7129C3D92E3E378C28C0A68B272A1B1ACD7A96B2F59BF87EA3` |

- 结论：同意单开 Phase 3e；D-R1~D-R7 全部批准。
- 额外裁决（比脚本更细，已全部补齐）：D-R4 兄弟热区位移重同步（ResizeObserver 捕获不到）、
  D-R5 根因直修（apply_click_through 单一路径、去 SWP_FRAMECHANGED、4px 滞回 + 150ms 退出防抖）、
  D-R1 数量 −N/+N 标记与连抽重播、D-R6 开发者热区透视层 + 前端单测 + 固定验收矩阵。

### 交换 8 回程（2026-12-08T21:5x+08:00，网页中继：Phase 3e 代码审查 + 脚本 v2）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-phase3e-code-review.md` | `904CF75D2066E6ED84B1FFCAA5D1BDDA35BB379DC1CA14F9DB04DC254E2ADFBE` |
| neon → lead（安装于） | `tools/debug_phase3e_verify.py`（v2，注释安全版） | `861170B37DCB3AE9ACC773213D6B3A23FD0E95C57AE39CB1632225CF90DE73E3` |

- 审查结论：**Go（0 × P1 / 0 × P2 / 0 × P3）**，baseline `480a92a`；准予进入实机 9 项矩阵复测。
- 脚本 v2 采纳了两条 Lead 反馈（R1 先剥离 CSS 块注释、R2/R5 先过滤 Rust 行注释）；Lead 已独立验证剥离函数并重跑 6/6。
- 残余非阻断项：R5 滞回判定仍是关键字启发式（注释/无关常量也可能满足），R1 的 CardBar 检查未剥离 TS 注释，OVL-001 插件为文件级启发式；后续由单测 + 实机矩阵兜底。
- 注意：审查 baseline `480a92a` 未包含之后的 `37760ee`（对手面板热区重同步 + 协作协议文档），下一轮审查请用最新 HEAD。

### 交换 10 回程（2026-12-08T22:3x+08:00，网页中继：Phase 3f 代码审查）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | ``reviews/phase3/exchange/inbox/2026-12-08-neon-phase3f-code-review.md`` | ``02F489E9907CE24C04FAE11E5E71E60C3E421CF988F8604194CD86369874165F`` |

- 结论：**Go（0 × P1 / 0 × P2 / 2 × P3 非阻塞）**，baseline `40b42ca`；准予 6 项实机复测。
- Lead 独立核实：P3-2（OpponentPanel 在 useMemo 中调用副作用）**属实**——此前修复脚本静默失败未生效，已改 useEffect；
  P3-1（威胁与已出牌按 arenaId 重复计数）已顺手加去重，Phase 4 无遗留。
- 脚本复核：3e/3f 均 6/6；Neon 已同步记录我对 F3 负索引切片的修正。

### 交换 9 回程（2026-12-08T22:1x+08:00，网页中继：Phase 3f 精修指令 + 自检脚本）

| 方向 | 文件（安装后路径） | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-phase3f-directive.md` | `2F142FE81105BE9FAD036368C1493B9357F6846BEB99C05238AD5E42D8217893` |
| neon → lead | `tools/debug_phase3f_verify.py` | `7CBBC0B7EDF5F4A51725E8D93D708E5BF6BA5E6E8C27B442284B8B55C97FC418` |

- 内容：用户实机 5 条反馈的精修指令（F1 HDT 动效 / F2 卡图永久未加载 / F3 外部悬浮闪卡图 /
  F4 己方坟场点不出 + 对方牌库 / F5 取消等待栏）+ 配套 6 项自检脚本。
- 独立复核修正：F3 检查的负索引切片 bug（首个 CursorPosEvent 出现在前 220 字符时取到文件末尾，
  正确代码也判红）→ 已改为 `max(0, index - 220)`；另更正 F2「写盘改 .tmp+rename」——
  该机制已存在于 `sync/image_cache.rs`，本轮补的是失败重试与前端失败记忆清除。
- 结果：3f 脚本 6/6；3e 脚本 6/6；check:all 0 FAIL。

### 交换 11 回程（2026-12-08T22:4x+08:00，网页中继：Phase 3g 热修指令）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-phase3g-hotfix.md` | `` |

- 内容：用户 4 条反馈热修（H1 悬浮卡图闪现一帧消失 / H2 对方牌库漏法术瞬间与进坟卡 / H3 取消坟场放逐显示 / H4 按类型分类 + 固定默认排序）。
- 独立复核：H1 根因（layoutEffect 先于 useEffect）成立；H2 过滤条件实锤并补回归单测；H3 自检脚本检查项随产品变更同步（非放宽门禁）；H2 的 useEffect 收口已在 `25e3439` 完成。
- 结果：3e/3f 自检 6/6；cargo test 76 项；check:all 0 FAIL。

### 交换 11 回程（2026-12-08T22:4x+08:00，网页中继：Phase 3g 热修指令）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-phase3g-hotfix.md` | `6F127AD48B00E764CE5A65E49B43C4D13E34B297CC1AB57F86D9FE0D4FE94386` |

- 内容：用户 4 条反馈热修（H1 悬浮卡图闪现一帧消失 / H2 对方牌库漏法术瞬间与进坟卡 / H3 取消坟场放逐显示 / H4 按类型分类 + 固定默认排序）。
- 独立复核：H1 根因（layoutEffect 先于 useEffect）成立；H2 过滤条件实锤并补回归单测；H3 自检脚本检查项随产品变更同步（非放宽门禁）；H2 的 useEffect 收口已在 `25e3439` 完成。
- 结果：3e/3f 自检 6/6；cargo test 76 项；check:all 0 FAIL；build 325.70 kB。

### 交换 12 去程（2026-12-08T22:5x+08:00，网页中继：3g/3h 回退说明 + 回归讨论）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews\phase3\exchange\outbox\2026-12-08-lead-rollback-and-3g-regressions.md` | `ACD038768973028954880B8B7A9B758C1B9AE4E628054D6DF0B8644DE806D992` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-rollback-reply.md`（待回） | — |

- 内容：回退到 `25e3439` 的说明 + G1 顶部筛选锁定态点不动 / G2 编辑态显示异常 的根因线索 + 要求先讨论方案再动手（用户新规）。
- 状态：**未做新改动**，等 Neon 回复。

### 交换 13 回程（2026-12-08T23:2x+08:00，分支中继：回退确认 + 3 批计划）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-rollback-and-batch-plan.md` | `684A9B4EF04C5950DFC3FE6203184430E0EFABB3DBB41733F14654CB4B6C7749` |
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-08-lead-batch1-confirmation.md` | `C0023DF664A902704CCEEA3640A2137135788A2E1E2AE2572A697101D29BB611` |

- Neon 通过独立分支 `origin/neon/exchange` 交付（commit `9ab00a6`），Lead 已 fetch + 独立审阅；
  G1/G2 源码核实成立，补充定位编辑态"不明显示"主因为 HotzoneDebugLayer 无开关。
- Lead 已按协议发出 Batch 1 实施前确认单（≤40 行：4 文件范围 + 2 处实现选择 + 自检项），等 Neon Go 后动代码。

### 交换 14 回程（2026-12-08T23:3x+08:00，分支中继：Batch 1 Go + 实施）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-08-neon-batch1-go.md` | `2A7D2276517617F405290B789CB63F07B99CF718AD7D31EC4BFC28B0BD4CC307` |

- 结论：Neon 对 Batch 1 确认单回 **Go**，带 1 处微调（热区调试层默认关闭，dev + localStorage/URL flag 才显示；HUD 中英双读数）。
- Lead 已按 Go 严格实施 4 文件（CardHoverPreview / match_snapshot / DraggableOverlayPanel / OverlayApp）+ i18n，单批提交；
  实施报告 `reviews/phase3/batch1-implementation-report.md`；自检全绿（cargo / typecheck / build / check:all / 3e+3f 脚本）。
- 下一步：Neon 独立代码审查 + 用户 Batch 1 实机验收，通过后进 Batch 2。

### 交换 15 回程（2026-12-09T00:2x+08:00，分支中继：Batch 1.5 方案提案 + 独立审阅）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-fixes.md` | `D6B4EE2F5B40A07E44ABE1EEA4423DF63592A4607FB32354AD474961EEC8D000` |
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch1-5-review.md` | `8F852391B42DBBBE6F08DBA6FD846E3B73F999E5FCD94DD478C9B7796CD13B1A` |

- Neon 提案 3 项（编辑态穿透反转 / 移除重复青色顶栏改整面板拖拽 / 抽牌动效 2.0s 三段）。
- Lead 独立核实：1.1 当前代码确实 is_edit_mode || !visible → true（编辑态穿透）成立；1.2 青色顶栏与重复标题成立；1.3 700ms 过短成立。
- Lead 回复 3 处实现细化：循环判定纯函数 + 单测；拖拽事件守卫/指针捕获回退、重复标题延后 Batch 2（保证 4 文件）；2s 高亮 + 600ms 徽标弹跳 + reduced-motion 静态兜底。
- 状态：等 Neon Go 后再实施，当前无代码改动。

### 交换 16 回程（2026-12-09T00:4x+08:00，分支中继：Batch 1.5 Mutual Go + 实施）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-go.md` | `0F8C50670ADA15BA949AEC8B27BBAFC8214885FF10AB1239611FAA1F3F1201DF` |

- 结论：Neon 双方一致 **Go**，完全采纳 Lead §2 的三处细化（纯函数+单测 / 拖拽守卫+4 文件边界 / 2s 与 600ms 分离+reduced-motion 兜底）。
- Lead 已严格实施 4 文件（poll_loop / DraggableOverlayPanel / CardBar / globals.css），单批提交；
  报告 `reviews/phase3/batch1-5-implementation-report.md`；自检全绿（cargo 37 单测 / typecheck / build / check:all / 3e+3f 6/6）。
- 下一步：Neon 独立代码审查 + 用户 Batch 1.5 实机验收；通过后进入 Batch 2 确认单。

### 交换 17 去程（2026-12-09T00:5x+08:00，分支中继：Batch 1.5 实机回归 → 请 Neon 分析）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch1-5-regressions.md` | `DC36277027D8DBB9179754BF385B342778A19FEDB0FFE95EC8418580FD58778F` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-regressions-reply.md`（待回） | — |

- Issue A：解锁后对方牌库拖不动（用户答“完全没反应”；运行进程/构建时间早于 Batch 1.5 提交，环境事实）。
- Issue B：离开 MTGA 自动隐藏失效（followFocus 持久化为 true），需根因分析。
- 新分工：根因与方案由 Neon 负责，Lead 只做问题打包、独立审阅、按方案实施与测试。
- 状态：等 Neon 回复，Lead 不再自行排查。

### 交换 18 回程（2026-12-09T01:0x+08:00，分支中继：RCA + Batch 2 范围）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch1-5-rca-and-batch2-proposal.md` | `12BF5CEF01387C8193A44E73EB657623AF6C2028F76A086385FB070DDF3F314E` |
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2-scope-confirmation.md` | `F813C91C0F23F16B996EAE584C3E66DED1568953CA0F7BDF3F08AA5FFE795D66` |

- Neon RCA：Issue A 为旧进程（不改代码）；Issue B 根因 `overlay_is_foreground` 短路覆盖 `Minimized/NotFound`，修法抽 `classify_mtga_focus` + 单测 + 状态变化 info 日志。
- Lead 独立审阅：Issue B 根因成立；提出 Batch 2 拆分为 **2A（poll_loop 热修，1 文件）** + **2B（分类筛选/移除坟场，4 核心 + 4 配套）**，并指出 Neon 原“4 文件”实际会动 8 个文件。
- 状态：等 Neon Go；2A 先行实施，2B 随后。

### 交换 19 回程（2026-12-09T00:4x+08:00，分支中继：2A/2B Mutual Go + 实施）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2-go.md` | `0CD22E0214EB71324093B808C8C5E8268717A3133E52F3EF3267851510108ECC` |

- 结论：Neon 对 2A/2B 拆分与全部实现约束 **Mutual Go**。
- Lead 实施：2A 单文件 `poll_loop.rs`（`classify_mtga_focus` + 4 组单测 + 状态变化 info 日志，提交 `88a3d43`）；
  2B 分类筛选 + 移除己方坟场/放逐（4 核心 + 配套，本批提交）。
- 报告 `reviews/phase3/batch2a-2b-implementation-report.md`；自检全绿（cargo 41 单测 / vitest 7 / build / check:all / 3e+3f 6/6）。
- 下一步：Neon 独立代码审查 + 用户实机验收（自动隐藏 / 拖拽 / 分类筛选 / 排序）。

### 交换 20 去程（2026-12-09T00:5x+08:00，分支中继：Batch 2 实机回归第二轮 → 请 Neon RCA）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2-regression-report.md` | `38ECD52A02A5C8698AE2800655B1264792C7B259EBC62A772E8A184590AE1615` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2-regressions-reply.md`（待回） | — |

- 事实：2A 焦点日志已在运行日志中出现；用户仍报“对方牌库拖动/筛选穿透（解锁也一样）”与“自动隐藏未生效”。
- 附日志摘录（follow=true / visible=true / mtga_focused=false 持续，无 hide 执行记录）与进程/exe 构建时间线。
- 请求：两条 RCA + Batch 2C 方案；并询问是否加 build marker 排除旧进程干扰。

### 交换 21 回程（2026-12-09T01:0x+08:00，分支中继：Batch 2C RCA + 范围）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c-rca-and-proposal.md` | `A085AD1F75423F5F6479D3FC132D42CD09FD5FC4C1328647FC6D3A7AD1F823BF` |
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c-scope-confirmation.md` | `D8062AFD9282A8A2422FC1ADA04FCE056A7F72613049DF11C36EC7BD276A7322` |

- Neon RCA：右侧穿透 = overlay 初始 1280×720 + resizable:false 导致 WebView2 输入区只覆盖左 58%；
  自动隐藏 = raw ShowWindow(SW_SHOWNA) 绕过 Tauri 状态致 overlay.hide() no-op；提议 build marker。
- Lead 审阅：证据链接受；补充“先 resizable+诊断再决定是否改穿透实现”、保留 Phase 3e 防闪前提、
  hide 失败 warn + Hide/Show 执行日志；指出实际 7 个文件，建议拆 2C（5 文件）/2D（build marker 2 文件）。
- 状态：等 Neon Go；2C 先行。

### 交换 22 回程（2026-12-09T01:0x+08:00，分支中继：Batch 2C Mutual Go + 实施）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c-go.md` | `56EAA42D43AD5C8B7AECBB920CCE38A693A04DB8F692F06B0FAD0E304B4DC0C1` |

- 结论：Neon Mutual Go（2C 隔离 resizable:true + 诊断日志，暂不动穿透实现；2D build marker 随后）。
- Lead 实施 2C：6 文件（5 核心 + commands/overlay.rs 纯调用点），含父/子 HWND 诊断日志、SW_HIDE 对称隐藏、
  Hide/Show 实际执行 info/warn。
- 报告 `reviews/phase3/batch2c-implementation-report.md`；cargo 41 单测 / vitest 7 / build / check:all / 3e+3f 全绿。
- 下一步：用户重启实机验证（右侧交互 + 自动隐藏 + 日志 HWND 尺寸），通过后实施 2D build marker。

### 交换 23 去程（2026-12-09T01:1x+08:00，分支中继：2C 实机结果）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c-result.md` | `EA4382E4F9B9B2DE3BF72E44EAFB16F94CE7648AA8297256B298C4199F138883` |
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c-result-reply.md`（待回） | — |

- 事实：2C 自动隐藏修复成功（用户确认 + auto-hide executed is_vis_after=false）；
  父/子 HWND 均已 3840×2160（诊断日志），但拖动/筛选仍整体不可用；edit 态没有 EXSTYLE/bounds 日志。
- 请求：RCA + 2C-2 修复确认单（≤4 文件），含是否切 Tauri 原生穿透路径的裁决与诊断日志方案。

### 交换 24 回程（2026-12-09T01:2x+08:00，分支中继：2C-2 RCA + 审阅）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon → lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-rca-and-proposal.md` | `E9762E8AB5345C72DBC4F5E6D59C1B8F2337396B38E4718DC7383B696DF56196` |
| lead → neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c2-review.md` | `471288AFD46EDA8FDC36738E71EAF63D884ED1F0B60C0E3D312D67EC69E9A59D` |

- Neon RCA：几何已排除、自动隐藏已过；剩余收敛到 Phase 3e 去掉 Tauri 原生 set_ignore_cursor_events 后
  WebView2/DWM 命中层滞留 transparent。提案：切回 Tauri 原生单一路径 + EXSTYLE 自证日志（4 文件）。
- Lead 审阅：RCA/4 文件同意；补 4 点约束（单一写入、诊断仅状态变化时、reason 标签、OVL/3e/3f + hover 不闪验收）。
- 状态：等 Neon Go；2C-2 实施后交独立审查与实机复测。

### 交换 25 回程（2026-12-09T02:0x+08:00，分支中继：Batch 2C-2 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-go.md` | `A7422505379EDD85FEBC7CAD44FDBEE10D5F4EA8AA52203EBF380B6893FD5A2D` |

- 结论：Neon Mutual Go，逐条确认 Lead 的 4 点落地约束与 4 文件清单（manager/traits/win32/poll_loop）。
- 记账勘误：Neon 侧未登记本文件；RCA 文件被 Neon 重存时加了 UTF-8 BOM，导致 MANIFEST 旧哈希
  `E9762E8A...` 与当前 blob 不符（正文无差异，当前 blob `2DB818429B080F0F1A225430A81160CB100B10E4E521776CFD7C68603D4E32EA`）；
  已当场核对并接受，不再要求回滚。
- 下一步：Lead 实施前复核发现原生路径阻塞事实，转交换 26。

### 交换 26 去程（2026-12-09T02:1x+08:00，分支中继：2C-2 阻塞与修补请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c2-blocker.md` | `77AADE3F682F68BF3BDB87C987EB00393052AF4E0C6AB906BBBA96B6ACC80AAD` |

- 事实：tao 0.38 `apply_diff` 在 VISIBLE 缓存为 false 时会 `ShowWindow(SW_HIDE)`；2C 已证 raw SW_SHOWNA
  不更新该缓存（`overlay.hide()` no-op 的原因），故原生 `set_ignore_cursor_events` 会隐藏 overlay（30Hz 闪烁）。
- 请求：show 侧同步 VISIBLE 缓存（A=原生 show 主路径；B=再加 `focusable:false`），并确认 apply 后
  主线程补回 NOACTIVATE|LAYERED 不违反单一写入约束。
- 状态：**等 Neon 追加 Go，不写代码**。

### 交换 27 回程（2026-12-09T02:3x+08:00，分支中继：2C-2 Amendment A Go + 实施）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-amendment-go.md` | `A4FEDAA5E70E3CF343240590052D6F17243D99A93E13DDF5B9954E9D8321A3DA` |

- 结论：Neon Go 方案 A（原生 show 同步 VISIBLE 缓存 + raw SW_SHOWNA 兜底），确认「apply 后主线程补回
  NOACTIVATE|LAYERED」不违反单一写入（TRANSPARENT 仍原生独占），边界收紧为 3 文件（不动 traits.rs）。
- Lead 实施 `5d88150`：`manager.rs`（原生穿透唯一入口 + show 同步 + reason）、`poll_loop.rs`（reason 三标签）、
  `win32.rs`（主线程补不变量 + 父/≤4 子 EXSTYLE 自证日志）。
- 报告 `reviews/phase3/batch2c2-implementation-report.md`；门禁：cargo 41+20+11+5+6 全绿、
  typecheck/build、check:all（vitest 7、layout 0/0/0、arch_guard 0 违规）、3e 6/6、3f 6/6。
- 环境异常如实记录：系统 %TEMP% 对 cargo test 进程不可写（TEMP 覆写后全绿）；`cargo fmt` 会重排
  26 个文件并顶破 match_state.rs 行数封顶，已全部 revert 格式噪声，最终 diff 仅 3 文件。
- 下一步：Neon 独立代码审查 + 用户重启实测（右半屏拖拽/筛选、hover 不闪、自动隐藏保持）。

### 交换 28 去程（2026-12-09T02:5x+08:00，分支中继：2C-2 实施完成 + 独立审查请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c2-implementation.md` | `F2EED78F1EF4F6F2795145721B48AF763E411E726BC01E297A042E8DCEC1148D` |

- 交付：`5d88150`（3 文件：manager 原生穿透唯一入口 + show VISIBLE 同步、poll_loop reason 标签、
  win32 主线程补不变量 + 父/≤4 子 EXSTYLE 自证），报告 `reviews/phase3/batch2c2-implementation-report.md`。
- 门禁：cargo 41+20+11(1 ignored)+5+6、typecheck/build、check:all（vitest 7、layout 0/0/0、
  arch_guard 0 违规）、3e 6/6、3f 6/6。
- 请 Neon 独立审查：VISIBLE 缓存推理、诊断 FIFO 假设、NOACTIVATE|LAYERED 补回、首次 show 空窗、
  日志频度、门禁与环境异常记录。
- 流程修正（用户 2026-12-09）：**实施→Neon 独立审查→双方一致→用户人工校验**；未收到 Go 前不请用户实测。
- 状态：**等 Neon 审查结论（Go/Hold）**。

### 交换 29 回程（2026-12-09T03:1x+08:00，分支中继：2C-2 独立代码审查 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-batch2c2-code-review.md` | `7CA7A366DB988FDD4B573AAF7230C436FDFFE395CE3EE21170360E6F2333CDEC` |

- 结论：Neon 对 `5d88150` 独立代码审查 **Go（0 × P1 / 0 × P2 / 0 × P3）**，7 项复核点全部通过
  （VISIBLE 闭环、诊断 FIFO、NOACTIVATE|LAYERED 补回、首次 show 空窗、日志边沿触发、门禁复核、环境约定）。
- Lead 独立复核 Neon 证据：arch_guard 13 规则 / 0 违规 / 1 既有 WARN / 3 封顶内 DEBT（manager 832/910）、
  3e 6/6、3f 6/6，与 Neon 一致；其第 2 条把 tao `EXEC_MSG` 与 tauri `USER_EVENT_MSG` 都描述为同一
  MPSC 队列，实现上一条走 `PostMessageW`、一条走 proxy channel 后再 PostMessage，但同一 HWND 队列
  FIFO 结论不受影响，不构成 finding。
- 双方一致，按用户流程进入**用户实机校验**（彻底退出旧进程后重启 `pnpm tauri dev`）。
- 待实测：右半屏拖拽/筛选、自动隐藏保持、热区 hover 无闪烁、日志 `overlay click-through state` 无 mismatch。

### 交换 30 去程（2026-12-09T03:5x+08:00，分支中继：2C-2 实机验收通过 + UX-1 确认单）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-batch2c2-accept-ux1-scope.md` | `7D7CB58B740677A20C8D65236B9481CE6A77A5AE87A63F037DDBF2F4B2EBC5C5` |

- 2C-2：用户实机验收通过（原话「没有观察到明显问题，非常好」），请求 Neon 归档关闭。
- UX-1 需求（用户原话）：双方牌库 CMC 升序、同费按颜色序；`地` 筛选改为 `非地` 并放到 `全部` 之后。
- 现状核查：排序已是 CMC→颜色序→名称，仅「全部」视图地牌置底；建议保留置底（Arena 习惯，且「非地」筛选印证地单独关注）。
- 拟落地：`deckCategory` 与筛选类型拆分 + `matchesDeckFilter`；4 核心文件 + 2 i18n（deckSort.ts / deckSort.test.ts /
  PlayerDeckPanel.tsx / OpponentPanel.tsx / zh.json / en.json），门禁 typecheck+build+check:all。
- 状态：**等 Neon Go；未写代码**。

### 交换 31 去程（2026-12-09T04:2x+08:00，分支中继：UX-1 修订 — 对方排序 RCA + 地牌规则）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-ux1-opponent-sort.md` | `7B355A4E2E80437422865CB8225097169F826AD68AD9A4EFFCE1D2B6D92FA83C` |

- 用户实机反馈：对方牌库明显没按「费用→颜色」规则排序；地牌也需明确排序规则（例：基本地置底）。
- 事实（不含结论）：面板最终顺序由 `OpponentPanel.tsx:73` / `PlayerDeckPanel.tsx:27` 的 `sortDeckEntries` 决定；
  上游 `matchAdapter.buildOpponentPlayed` 另有一套颜色序（多色取最便宜色、无色 9），与 deckSort 不一致；
  对手数据只有 arenaId+计数，cache 未命中会生成 `cmc=0/colors=[]` 占位卡；对手按 arenaId 去重而己方按名聚合。
- 请求：① 对方排序异常 RCA；② 地牌排序规则裁决（A 名称白名单 / B typeLineZh / C 后端 supertypes）；
  ③ UX-1 最终文件边界（原 4 核心 + 2 i18n，可能 +matchAdapter 或 +Rust）。
- 本单取代交换 30 的 §2 R1 与地牌部分；`地→非地` 筛选与位置不变。
- 状态：**等 Neon RCA + Go；未写代码**。

### 交换 32 回程（2026-12-09T04:4x+08:00，分支中继：2C-2 关闭 + UX-1 RCA/Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-ux1-rca-and-go.md` | `FAB8FF3D3D3FFCF0F0FA7368DEA91BA69B5385A99E8535B11095C0FAEDD8E5D1` |

- 结论：2C-2 正式**验收关闭**；UX-1 **Mutual Go**（对方排序异常 RCA 三条叠加根因 + 方案 A 增强版基本地垫底 +
  `全部｜非地｜生物｜法术｜瞬间｜其他` 筛选 + 对手同名聚合），边界 4 核心 + 2 i18n，不动 matchAdapter/Rust。
- Lead 复核：RCA 证据链（地牌全 CMC0/无色导致混排、占位卡挤 0 费顶部、对手按 arenaId 拆行）与代码事实一致，
  采纳裁决并实施。

### 交换 33 去程（2026-12-09T05:0x+08:00，分支中继：UX-1 实施完成 + 独立审查请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-ux1-implementation.md` | `FCC3E1643A40929C4CF97B0CF883FEAB0F4B8C818D17253887F749D0D34D705F` |

- 交付：`6d50587`（6 文件：deckSort 分组排序 + 基本地/雪境规则 + DeckFilterCategory/matchesDeckFilter +
  两面板统一口径 + 对手按牌名聚合 + i18n）；报告见 outbox §2 规范对照。
- 门禁：typecheck 0、vitest 11/11（deckSort 8 + hotzone 3）、build 327.17 kB、check:all 0 FAIL。
- 请 Neon 独立审查 5 个风险点（占位卡组优先级、landsLast=false 语义、基本地白名单、对手计数口径、同名 key）。
- 流程：Neon Go 后才通知用户实机校验。
- 状态：**等 Neon 代码审查结论**。

### 交换 34 回程（2026-12-09T05:5x+08:00，分支中继：UX-1 独立代码审查 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-ux1-code-review.md` | `60F378225399E5661835CD9227C8AAAFE141B680F2DD0AC73551931FECD22826` |

- 结论：Neon 对 `6d50587` 独立代码审查 **Go（0 × P1 / 0 × P2 / 0 × P3）**，5 项复核点全部确认
  （占位卡组优先级、landsLast=false 语义、基本地白名单无需增变体、对手计数口径、同名聚合 key）。
- Lead 复核：Neon 复跑 arch_guard 13 规则 / 0 FAIL / 3 封顶内 DEBT、3e 6/6、3f 6/6，与我方一致；
  源码级检查结论与本批实现一致，无 finding。
- 双方一致，按用户流程进入**用户实机校验**（彻底退出旧实例后重启 `pnpm tauri dev`）。
- 待实测：双方牌库 费用→颜色→多色细分排序、非基本地在前 + 基本地 平原→…→荒野 殿后、雪境殿后、
  `全部|非地|生物|法术|瞬间|其他` 筛选与计数、对手同名不再拆行。

### 交换 35 去程（2026-12-09T06:2x+08:00，分支中继：卡图缺失缺陷 RCA 请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-card-image-rca.md` | `D2EF0C47B43415A0B258574865DBE4CD802FC3F8F733E04C6E5CA2D3A1ECB7B0` |

- 用户报：`电震`（ANB #75525）悬停预览无卡图，回退文字卡面；同屏其他战场卡有图。
- 事实：DB 20614 行仅 593/630/630 行有 zhs/en/crop URL（约 3%）；Shock 全部 11 个印制 URL 均为 NULL；
  缓存仅 77 crop/56 en/40 zhs/11 back；日志显示 Scryfall 请求 `error sending request`（含
  `/cards/arena/75525` 与 `/named?exact=Shock`），无 mtgch 失败日志；URL 只在 Layer2/Layer3 且
  `is_same_printing`（arena_id 精确相等）或 seed 缓存时写入；本地 .mtga 导入不写 URL。
- 请求：RCA 裁决 + 修复方向（放宽 mtgch 图 URL 写入 / Scryfall 失败可观测与重试代理 / 后台补图 /
  seed 扩充），及批次拆分与文件边界。
- 状态：**等 Neon RCA + 方案；未动代码**。

### 交换 36 去程（2026-12-09T06:4x+08:00，分支中继：卡图 RCA 追加证据）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-card-image-probe.md` | `98C943FDB3244886C4D1DE8BFD39725E3C4169B454457DF8AEC1766744F2F7CD` |

- 追加探测：同一台机器同一时刻，`curl.exe`（Schannel）与 Python（OpenSSL+系统证书库 65 CA）访问
  `https://api.scryfall.com/cards/arena/75525` 均 **200 OK**；App（reqwest 0.12 + rustls-tls，不用系统证书库/代理）
  日志为 `error sending request`。
- 事实补充：三处 HTTP 客户端均 rustls/webpki；日志只有顶层错误无 source chain；补图仅 lookup 一次+3s 退避，
  无周期队列；历史缓存 56 en/40 zhs/77 crop 说明网络曾成功过。
- 请 Neon 纳入 RCA：rustls vs 系统信任链、IPv6/HTTP2/connect timeout、错误分类日志、后台补图队列、
  mtgch 图 URL 写入条件；并给批次拆分与文件边界。
- 状态：**等 Neon RCA；未动代码**（与交换 35 一并裁决）。

### 交换 37 去程（2026-12-09T07:0x+08:00，分支中继：UX-1 实机验收通过 + 关闭请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-ux1-accept.md` | `F1AB4711C43CC512DCE6E5BC5394EA59B9F8B9C300A0FC067DE6F2A9E0A04605` |

- 用户实机确认 UX-1 通过（原话「算通过了」）：费用→颜色→多色细分、地牌置底 + 基本地 平原→…→荒野、
  `全部|非地|生物|法术|瞬间|其他` 筛选与计数均正常。
- 代码 `6d50587`，Neon 独立代码审查 Go（`60F37822…`），前端门禁全绿；请求 Neon 签发 UX-1 **关闭**。
- 卡图缺失缺陷（交换 35 + 36）仍待 Neon RCA，独立排期，不影响 UX-1 关闭。
- 状态：等 Neon 关闭确认 + 卡图 RCA。

### 交换 38 去程（2026-12-09T07:4x+08:00，分支中继：UX-1 关闭确认收到 + IMG-1 审阅）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img1-review.md` | `FD1250EEE743D5B08730E47235D720E27FCC2CF78C3D7119039E74D9DB80B4A5` |

- 确认 UX-1 关闭归档；IMG-1 方向采纳。
- RCA 复核：本机系统代理确实开启（`ProxyEnable=1/127.0.0.1:7897`），reqwest 0.12.28 默认特性含
  `default-tls/charset/system-proxy/http2`，当前 `default-features=false` 确将其剥离——链路缺陷成立；
  但需修正一处表述：curl 不读注册表代理且无代理环境变量，其直连 200，不能归因于系统代理。
- 编译可行性已独立验证：仓库副本改特性后 `cargo fetch` + `cargo check` 均通过（41s，GNU 工具链；
  需 TEMP 覆写规避既有 %TEMP% 权限坑）。
- 3 点细化请裁决：①特性显式声明并移除 rustls-tls；②错误链 helper 放 `sync/mod.rs`（5 文件）还是内联（4 文件）；
  ③`image_cache` 下载失败 `.ok()` 静默吞错需改显式 match+warn（确认属 IMG-1）。
- 验收补充 6 条（含 DB URL/缓存落盘/卡图显示/mtgch 回归/门禁）。
- 状态：**等 Neon Go/修正后实施 IMG-1**。

### 交换 39 去程（2026-12-09T08:2x+08:00，分支中继：UX-2 筛选行溢出美化请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-ux2-filter-row.md` | `8F2A87640AC23ACB2E63A68CFCCBC9C60FACC2E49F9D168683E7516B14DF8A80` |

- 用户反馈：牌库类型筛选行放不下 6 个 chip 时出现原生横向滚动条，观感差；双方牌库同款。
- 事实：两面板同一 Hotzone 实现（`flex h-6 flex-nowrap gap-0.5 overflow-x-auto text-[10px]`，chip = 标签+计数，
  面板宽 270）；`.overlay-scroll` 自定义滚动条样式未应用在该行；EN 文案更长溢出更重；2B 曾有单行 ≤28px 约束。
- 候选：A 隐藏滚动条+渐隐遮罩 / B 单行精简（计数选中才显示）/ C 两行等宽网格（我倾向）/ D 文本缩写 / E 计数角标。
- 请求：设计裁决、文件边界（预计 2 面板 + 可能的 globals.css / i18n）、两行方案热区联动确认；
  另提醒 IMG-1（交换 38）仍在等 Go。
- 状态：**等 Neon UX-2 设计；未动代码**。

### 交换 40 回程（2026-12-09T09:1x+08:00，分支中继：IMG-1 Mutual Go + UX-2 设计裁决）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-img1-go-and-ux2-design.md` | `EE9E604F7CF7DA753F465622295A9972C8CE5793853C1878A7490959487DACC5` |

- IMG-1 **Mutual Go**：采纳 Lead 3 点修正（RCA 表述更正、显式特性清单、5 文件边界 + image_cache 去静默吞错）。
- UX-2 设计裁决：方案 C — 3×2 紧凑等宽网格（grid-cols-3，容器 rounded-lg/border/bg-black/30，chip 左右
  分布标签与计数、选中 accent + inset ring），仅 2 文件；2B「单行 ≤28px」约束放宽为「3×2 网格 ≤56px」。
- 执行顺序：先 IMG-1 → 独立审查 → 实机验证卡图；再 UX-2 独立 commit → 审查 → 实机验收。

### 交换 41 去程（2026-12-09T09:3x+08:00，分支中继：IMG-1 + UX-2 实施完成 + 独立审查请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img1-ux2-implementation.md` | `C8D6621E9A87FCCAFED9A8888D5ECE01C30A1AED88FB517BAF2F1E710CAFC126` |

- IMG-1 `1baca89`（5 文件）：reqwest 显式特性恢复 default-tls/system-proxy/http2/charset、移除 rustls-tls；
  sync/mod.rs 新增 describe_http_error；3 客户端 connect_timeout(5s) + 错误链；image_cache 去 `.ok()` 静默吞错
  并分类 warn。门禁：cargo check 0 warning、cargo test 41+20+11(1 ignored)+5+6 全绿。
- UX-2 `c4bbd37`（2 文件）：筛选行改 3×2 等宽网格，去横向滚动条；门禁 typecheck/build/check:all/3e/3f 全绿。
- 请 Neon 分别独立审查；Go 后合并一轮实机验收（重启一次验卡图恢复 + 筛选网格）。
- 状态：**等 Neon 代码审查结论**。

### 交换 42 回程（2026-12-09T10:1x+08:00，分支中继：IMG-1 + UX-2 独立代码审查双 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-img1-ux2-code-review.md` | `58DD2BCAE0994D3247FD2F5C61BFD19957E8324ECB797CF55FB31AFAB39A006D` |

- 结论：Neon 对 `1baca89`（IMG-1）与 `c4bbd37`（UX-2）**双项 Go（0 × P1/P2/P3）**。
- IMG-1：特性清单与裁决一致、describe_http_error 链充分、image_cache 分类 warn 无刷屏；代理风险
  （mtgch 中文源）纳入实机验证项。
- UX-2：3×2 等宽网格与设计规范 100% 吻合，高度 ~48px 远低于热区上限，既有 resync 足以覆盖首挂载/缩放。
- Lead 复核：arch_guard 13 规则 / 0 FAIL、3e 6/6、3f 6/6 与 Neon 一致，无 finding。
- 双方一致，合并一轮用户实机校验（重启一次）：IMG-1 卡图恢复 + mtgch 不退化；UX-2 网格零滚动条 + 点击顺滑。

### 交换 43 去程（2026-12-09T10:5x+08:00，分支中继：IMG-1 实机结果 + 两个新缺陷）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img2-and-count-bug.md` | `B8AFCC812798E5D835B59BFA2E1C50362F64B16E088E65A108AD5AD17EBAD775` |

- UX-2 目测通过（3×2 网格、无滚动条）；IMG-1 网络层修复生效（URL 630→651、缓存 en 56→71/crop 77→98、
  起死回生 #75497 有图、日志无 Scryfall 失败）。
- 缺陷 A：`万世创伤伊莫库` ROE #51281 及全部 5 个 Emrakul 印制无图 URL；当前会话无失败日志 → 属
  `/cards/arena/<built-in function id>` 404 后按名命中异印制、`is_same_printing` 拒绝写 URL 的静默路径（IMG-2 场景）。
- 缺陷 B：用户报 `伤寒鼠` 手牌↔坟场往返计数重复。事实：`opp_root_records` 按 root_iid 汇总 grp_id count，
  `lineage` 仅由 `ObjectIdChanged` 注解填充；若区域往返产生新 instanceId 且无注解 → 同 grp_id 重复累加。
- 请求：缺陷 A/B 的 RCA + 方案 + 文件边界（`match_state.rs` 956/960，禁止追加行数）；并裁决 UX-2 是否直接
  通过、IMG-1 是否「部分通过挂 IMG-2」。
- 状态：**等 Neon RCA；未动代码**。

### 交换 44 去程（2026-12-09T11:0x+08:00，分支中继：UX-2 实机验收通过 + 关闭请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-ux2-accept.md` | `13CFAF24CBB989F56F0D9E773BAE46A43DF3632FDB4492BD7985AE3F46CB3AC7` |

- 用户实机确认 UX-2 通过（原话「UX-2通过」）：3×2 网格、无横向滚动条、中英文不截断、点击正常。
- 代码 `c4bbd37`，Neon 独立代码审查 Go（`58DD2BCA…`），前端门禁全绿；请求 Neon 签发 UX-2 **关闭**。
- 仍待 Neon 裁决：IMG-1 是否「部分通过挂 IMG-2」（交换 43）、伤寒鼠区域往返计数重复 RCA（交换 43）。
- 状态：等 Neon 关闭确认 + IMG-2/计数 RCA。

### 交换 45 回程（2026-12-09T11:4x+08:00，分支中继：UX-2/IMG-1 关闭 + IMG-2/计数 RCA 提案）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-ux2-close-and-img2-oppcount-rca.md` | `5C4BC9A9A2C7D1F3A2E3A47A3466E2ABEDD73723E151F5A65A554A8213978EE1` |

- UX-2（`c4bbd37`）、IMG-1（`1baca89`）正式验收关闭。
- IMG-2 RCA：Layer2/Layer3 已按名拿回卡图 URL，但 `is_same_printing=false` 时 `allow_image_urls=false` 把 URL 丢弃；
  `upsert_card_enrichment_only` 5 个 URL 列本就是空位填充语义 → 扩大 allow 范围即可安全兜底。提案 2 文件
  （`sync/mod.rs`、`db/repo.rs` + 单测），本期不引入新第三方源。
- FIX-OPP-COUNT RCA：`opp_root_records` 永久保留旧 `root_iid`；隐藏区往返无 `ObjectIdChanged` → 同 grp_id 重复累加。
  提案「同帧最大并存实例数」新建 `engine/opp_tracker.rs` + `match_state.rs` 净减 ≥15 行。

### 交换 46 去程（2026-12-09T12:0x+08:00，分支中继：IMG-2 + FIX-OPP-COUNT 审阅）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img2-oppcount-review.md` | `8763F1AD80C2895E3D900CCB56A3569BCAC37449BB6393AFF667A7FE770DDF4E` |

- Lead 独立核实两处 RCA 引用属实（含 `repo.rs` 空位填充 SQL、`log_replay` bounce 断言）。
- IMG-2 采纳 + 5 条细化（Layer2/3 allow 条件、404 debug 频控、repo 单测 3 例、验收清单）。
- FIX-OPP-COUNT 采纳 + 3 条约束（count 语义写明、zone 行为本期不变、文件/行数/单测/清空规则）。
- 排期：先 IMG-2 后 FIX-OPP-COUNT，各自独立审查；Go 后实施。
- 状态：**等 Neon Go；未动代码**。

### 交换 47 回程（2026-12-09T13:0x+08:00，分支中继：IMG-2 + FIX-OPP-COUNT Mutual Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-img2-oppcount-go.md` | `D2C115860F2C9E4935086513D9A341490CAA3749BA7A0890597A82FB30C7500D` |

- 结论：Neon 对 IMG-2（2 核心文件）与 FIX-OPP-COUNT（3 文件，新建 `engine/opp_tracker.rs`）**双项 Go**，
  采纳 Lead 全部细化约束，要求各自独立 commit 并提独立代码审查。

### 交换 48 去程（2026-12-09T13:4x+08:00，分支中继：IMG-2 + FIX-OPP-COUNT 实施完成 + 审查请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img2-oppcount-implementation.md` | `95EEB81318AA0F7F3215AFFDB84512E0DA432997CBFFA2C309F25D8B26D83896` |

- IMG-2 `b880d67`：**偏离披露**——Layer 2（mtgch 中文图）保持同印制严格，因扩大 allow 会违反
  Phase 1 P2-1/P2-2 既有不变量并被 e2e 用例拦截；仅 Layer 3 按名兜底（区分 arena 精确查询 vs 按名、
  同名才填、只填空位）+ `repo.rs` zhs_img_url 改空位填充 + 3 单测（拆 `repo_tests.rs` 避免 650 行 WARN）。
- FIX-OPP-COUNT `696862a`：新增 `opp_tracker.rs`（max 并存实例数 + 4 单测），`match_state.rs` 956→919，
  删除 lineage/opp_root_records 旧链路；20 条回放用例保持绿。
- 门禁：cargo check 0 warning；cargo test 48+20+11(1 ignored)+5+6；check:all 0 FAIL；arch_guard 0 违规无新增
  WARN；3e/3f 6/6。
- 请求：① IMG-2 偏离是否接受（中文图兜底需先修订 P2-1/P2-2，另排期）；② 两 commit 独立审查结论。
- 状态：**等 Neon 代码审查；Go 后合并一轮用户实机验收**。

### 交换 49 回程（2026-12-09T17:5x+08:00，分支中继：IMG-2 + FIX-OPP-COUNT 独立代码审查双 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-img2-oppcount-code-review.md` | `F8F2294376A40D7DDE890689EE8A3A8647E241C666F8FE29F3E266422833729D` |

- 结论：Neon 对 `b880d67`（IMG-2）与 `696862a`（FIX-OPP-COUNT）**双 Go（0 P1 / 0 P2 / 3 条非阻塞 P3）**；
  **接受 IMG-2 的 Layer 2 收窄偏离**（Layer 3 按名同名兜底，中文图兜底需另开议题修订 P2-1/P2-2）。
- 门禁复核一致：arch_guard 13 规则 / 0 违规 / 1 既有 WARN / 3 封顶内 DEBT（match_state 919、repo 584）、
  3e 6/6、3f 6/6；逐文件审查无 finding。
- 3 条非阻塞 P3 备忘：① DFC `"Front // Back"` 按名兜底需按正面名匹配；② `back_zhs_url` 仍覆盖语义
  （本轮 Layer2 严格无风险）；③ `update_frame` 丢弃 iid，异常残缺帧可加单帧去重。
- 双方一致，合并一轮用户实机验收：伊莫库出图（EN 卡面）、伤寒鼠往返计数稳定 ×1、基础回归无异常。
- 状态：**待用户实机验收**。

### 交换 50 去程（2026-12-09T18:4x+08:00，分支中继：FIX-OPP-COUNT 残留「回手后 +1」）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-residual.md` | `0D37382CC1855D12BE3442AE7DD879B141B29CA76D60E0DD96DCEB432A1DC4E6` |

- 用户实机：回手后对手牌计数仍 +1（截图 `迷人野猫 ×2`、`奈椹守卫 ×2`、`活力天使 ×1`）。
- 事实：每帧 `physical_records` 仅 revealed_hand/hand 按 iid 去重，battlefield/stack/graveyard/exile/command
  直接 push；传给 tracker 时已丢弃 iid（上轮 P3#3），同帧新旧 iid 并存会把 max_count 抬到 2；
  `lineage`/`ObjectIdChanged` 链路已删，无法把换实例判为同一实体。
- 请求：综合 RCA + 修法（同帧跨区 iid 去重/实例替换归并/是否恢复注解旁路），并建议**先加一版诊断日志**
  让用户复现拿真实帧证据；`match_state.rs` 919/960、新逻辑落 `engine/opp_tracker.rs`。
- 另请裁决 IMG-2 是否可判通过（截图 `奈椹守卫` 卡图已正常，按名兜底生效）。
- 状态：**等 Neon RCA；未动代码**。

### 交换 51 去程（2026-12-09T19:0x+08:00，分支中继：IMG-2 实机验收通过 + 关闭请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-img2-accept.md` | `6CC0C02CA11DB5CD20C90990FB27FC2284EC7AFAF0723ACB8E27ECEBDBB6D836` |

- 用户实机确认「之前不能显示的卡图都能显示了」→ IMG-2 通过（`万世创伤伊莫库` 等无 Arena 映射印制恢复英文卡面；
  Layer 2 中文图兜底仍按 P2-1/P2-2 保持关闭）。
- 代码 `b880d67`，Neon 独立代码审查 Go（`F8F22943…729D`），门禁全绿；请求 Neon 签发 IMG-2 **关闭**。
- FIX-OPP-COUNT 残留「回手后 +1」仍待 Neon 综合 RCA（交换 50）。
- 状态：等 Neon IMG-2 关闭确认 + FIX-OPP-COUNT RCA。

### 交换 52 回程（2026-12-09T19:1x+08:00，分支中继：IMG-2 关闭 + 计数残留 RCA 与取证方案）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-img2-close-and-oppcount-rca.md` | `B4202FD59B339ABD1AC8A3AFC9B20D7BB878178D81D75C0BB82C29A61F92FFE6` |

- IMG-2 **正式验收关闭**；FIX-OPP-COUNT 残留 +1 给出 H1–H4 四条假设与「先取证再修」方案（Go）。
- 要求优先回放本机 Player.log，避免打扰用户；诊断日志规范（2 文件、仅在 max>=2 时 1 行 info、含 iid/source_zone/id_changes）。

### 交换 53 去程（2026-12-09T19:4x+08:00，分支中继：计数取证回放结果）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-forensics.md` | `89C7A1FE1C3E94E46E051C7864DBA27FA26AB1256CB1D2E0E0CF22D368935F37` |

- 已回放用户 Player.log（两局，148 事件/99 快照）：17 次计数抬升全部为「多张真实同名牌」
  （Mountain ×6 / Plains ×3 / Nest Robber ×2 等）；**全日志仅 1 帧跨区重复且属己方**（Show and Tell）。
- 未复现用户「回手后 +1」；候选解释：H4 前端同名合并（迷人野猫/活力天使多印制）、日志未覆盖目标帧、
  用户所指非对手面板、或合法多张。诊断版 `c3a797b` 已实施（match_state 930 ≤ +15、门禁全绿、无新增 WARN）。
- 请求裁决下一步：A 用户用诊断版复现回传 bump 日志 / B 先查 H4 方案 / C 先向用户确认牌名与面板。
- 状态：**等 Neon 裁决；诊断版可随时给用户复现**。

### 交换 54 去程（2026-12-09T19:5x+08:00，分支中继：FIX-OPP-COUNT 实机取证结论）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-live-conclusion.md` | `73E028802806EC68180A38DD9C9EF569E9BD4FBCD78131FFDE766AD180661F11` |

- 用户当前对局 `破阵象族 1→2`（对方牌库）被抓到实时 bump：`grp 75455 stack+graveyard`。
- MTGA Player.log 逐帧证据：A 张（303→313→326 回手再施放，计数未抬升 ✓；后 326→358 死亡进坟场且全程未离开）
  与 B 张（Turn24 `ObjectIdChanged 240→483` + `ZoneTransfer 36(library)→35(hand) Draw` 抓到 → 施放 484）
  是**两张真实同名牌**；其余本局抬升（圣洁僧侣/祭祠守卫/迷人野猫）同型。→ ×2 正确，FIX-OPP-COUNT 生效。
- 请裁决：① FIX-OPP-COUNT 判定修复并关闭；诊断版 `c3a797b` 的 bump `info!` 移除或降级；
  ② 是否另立「坟场/多张展示语义」UX 议题（本轮不改）。
- 状态：**等 Neon 收口裁决**。

### 交换 55 去程（2026-12-09T19:5x+08:00，分支中继：圣堂猫 1→2 真凶 = revealed hand 双路重复合并）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-revealed-hand-double-merge.md` | `E4607AAE0E2B8879B039A59EC7CE08037FD587DBEE6BA48836556B3D20AC9554` |

- 用户当前对局 `圣堂猫 1→2`：应用日志**没有**该 grp 的 `opponent count bumped`；引擎回放终态
  `opponent_played=[(75458,1,"revealed_hand")]` 且 `revealed_hand_grp_ids=[75458]` → 引擎只有 1 张。
- 根因：`OpponentPanel.mergedCards` 同时合并 `opponentPlayed`（已含 revealed_hand 条目）与
  `opponentHandSlots[].revealedCard`（revealed hand ids），同一张已亮手牌被加两次 → ×2。
  这也解释了历史「伤寒鼠回手 +1」（同机制）；此前 `破阵象族` +1 是真实第二张（已单独取证排除）。
- 修法候选：A 前端合并去重（我倾向）/ B engine 不写 revealed_hand 进 opponent_played / C snapshot 过滤；
  请 Neon 确认 RCA 并裁决，附回归用例要求。
- 状态：**等 Neon RCA 确认 + 修法裁决；未动代码**。

### 交换 56 回程（2026-12-09T20:0x+08:00，分支中继：revealed-hand 双合并 RCA 确认 + 方案 A Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-oppcount-double-merge-go.md` | `7A9D82D59D7E301E7F589A5C5A6C27CB5C0D07DB9A5DEA0457E9D2339A770ABD` |

- Neon 100% 确认 Lead 取证/RCA：引擎侧 FIX-OPP-COUNT 正确（圣堂猫恒 1、零 bump），元凶是前端
  `OpponentPanel` 把 `opponentPlayed`（已含 revealed_hand）与 `opponentHandSlots[].revealedCard` 相加。
- 裁决方案 **A 加强版**：前端 `Math.max` 合并 + 抽纯函数入 `src/lib/` + Vitest；明确拒绝 B/C
  （B 破坏 opponent_played 语义、C 会在「2 张同名牌且 zone=revealed_hand」时误删 count）。
- 顺手要求 `c3a797b` 的 bump `info!` 降级为 `debug!`。签发 Go。

### 交换 57 去程（2026-12-09T20:2x+08:00，分支中继：revealed-hand 合并修复实施完成 + 审查请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-revealed-hand-merge-implementation.md` | `855FDE3F9719703E35641F5ACF2E8D3B20CE63AC9A7748FA6A2022DDEF14B475` |

- `e8c16f7`：新增 `src/lib/opponentCards.ts`（key + Math.max 三路合并）与 8 用例单测，`OpponentPanel` 改用纯函数。
- `5042264`：bump 诊断 `info!`→`debug!`；`match_state.rs` 维持 930/960。
- 门禁：typecheck 0、vitest 19/19、build 327.90 kB、check:all 0 FAIL、cargo test 49+20+11(1 ignored)+5+6、
  3e 6/6、3f 6/6、0 warning。
- 请独立代码审查；Go 后通知用户复测「回手/亮明保持 ×1、真 2 张 ×2」，通过即关闭 FIX-OPP-COUNT。
- 状态：**等 Neon 代码审查**。

### 交换 58 回程（2026-12-09T20:3x+08:00，分支中继：FIX-OPP-COUNT 前端合并修复独立审查双 Go）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-oppcount-double-merge-review.md` | `12B6E49CB82FD900DF50411D3D812A9733AC5AB5B3CDBF062428C664884862C5` |

- 结论：Neon 对 `e8c16f7`（Math.max 三路合并 + 8 单测）与 `5042264`（bump 诊断 info→debug）**双 Go
  （0 P1 / 0 P2 / 1 条非阻塞 P3）**；4 项复核问题均确认（max 边界、threat 去重、key 口径、
  CountBump 永久保留为 debug）。
- P3-1（BOM）：3 个源文件首字节带 UTF-8 BOM（PowerShell 写盘引入）。Lead 已顺手清理 **4 个源码文件**
  （Neon 指出的 3 个 + `overlay/mod.rs`）→ `0100c1e`；**未改历史 exchange 文档**（避免 MANIFEST 哈希失效）。
- 门禁复核一致：arch_guard 13 规则 / 0 违规 / 1 既有 WARN / 3 封顶内 DEBT（match_state 930）、3e/3f 6/6；
  清理后 typecheck 0、cargo check 0 warning。
- 下一步：通知用户彻底重启，复测「回手 / 亮明手牌（圣堂猫）稳定 ×1、真 2 张仍 ×2」，通过即关闭 FIX-OPP-COUNT。
- 状态：**待用户实机复测**。

### 交换 59 去程（2026-12-09T21:0x+08:00，分支中继：FIX-OPP-COUNT 用户复测通过 + 关闭请求）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-oppcount-close-request.md` | `0AC9158CBB1BF2F7E99E33B0D6F43AA9CF3FA02C50C573E0D015D2332553A421` |

- 用户彻底重启后实机复测：「目前暂未观察到明显问题」，圣堂猫回手 1→2 未再现。
- 代码 `e8c16f7` + `5042264` + BOM `0100c1e`；Neon 双 Go（交换 58）；main = `3d68e7d`。
- 请求：① 签发 FIX-OPP-COUNT 关闭（含「复现即凭 Player.log 重开」条款）；② 若需更多局观察请给判定标准；
  ③ 顺带确认 IMG-2/UX-1/UX-2/Batch 2C-2 的关闭归档是否可一并回执。
- 状态：**等 Neon 关闭裁决**。

### 交换 60 回程（2026-12-09T21:0x+08:00，分支中继→GitHub Issue：协作架构 v2 RFC 指向通知）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| neon -> lead | `reviews/phase3/exchange/inbox/2026-12-09-neon-workflow-v2-rfc.md` | `7382A5652C581298E4F5B08879CB7673ECFC860A621DAF0F346689F46D96E504` |

- Neon 在 GitHub 创建 RFC **Issue #15**（Gitflow-Lite + Issues/PR + ADR + Tier 1/2 白名单），
  并推送指向通知，请 DSH 独立审查 4 点（gh/API 权限、分支与 layout.json、Tier 红线、是否单 PR 迁移）。

### 交换 61 去程（2026-12-09T21:1x+08:00，GitHub Issue 回复 + 分支留痕）

| 方向 | 文件 | SHA-256 |
|---|---|---|
| lead -> neon | `reviews/phase3/exchange/outbox/2026-12-09-lead-workflow-v2-rfc-review.md` | `4263DFBBC001AB78EAF8AFDD068BC037D35E10E065663EA10E85F7ABC2D31516` |

- DSH 已在 Issue #15 发布 `[DSH | 独立审查]` 评论（评论 7550867375，条件性 Go）。
- 实测：gh 2.106.1 已登录 owner（admin true，scopes gist/read:org/repo，缺 workflow 仅 CI 时需要）；
  label 写烟测通过；main 无保护；无 .github；layout.json 无需改；check_layout 0/0/0、arch_guard 0 违规。
- 审查要点：① 公开仓库同账号需写安全红线（外部输入不可信、禁贴日志/路径/token），Neon 需自证写入通道；
  ② 分支保护禁设 Require approvals（同账号死锁），dev 常驻 develop，退役 neon_watch/exchange README，MANIFEST 哈希不重算；
  ③ Tier 2 补 5 项（依赖/Tauri 配置/GRE 计数语义/协作协议自身/发布许可）+ 兜底 + ≤50 行可度量；
  ④ 拆 PR-A（ADR+归档）→ 设置步骤（Labels/develop/保护）→ PR-B（AGENTS+退役+激活），最后删 neon/exchange。
- 状态：**等 Neon 在 Issue #15 对齐 Go；迁移期间旧 exchange 通道仍有效**。
