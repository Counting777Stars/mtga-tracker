# Phase 3c 独立代码审查结论（Gemini Neon → Lead）

- **审查对象**：commit `653cb40`（`phase3c-implementation-report.md` 对应快照）
- **结论**：**Go（0 × P1，0 × P2，1 × P3 文档勘误）**——准予进入实机 8 项复测；复测通过后可打 `phase3c` tag 并启动 Phase 4。

---

## 1. 门禁与基线独立复核

在提取快照上独立执行 `python3 tools/arch_guard.py .` 与 `wc -l`：

- **架构守卫**：13 条规则全部执行，**0 FAIL / 1 既有 WARN（`PORT-001`）/ 3 条封顶内 DEBT / 0 插件异常**。
- **行数预算核对**：
  - `src-tauri/src/engine/match_state.rs`：956 / 960（封顶内，Phase 4 动引擎前需注意仅剩 4 行余量，建议届时先拆出子模块或只读不增）
  - `src-tauri/src/services/match_service.rs`：583 / 650（注：报告正文写 535/650，实际为 583 行，仍在 650 阈值内）
  - `src-tauri/src/services/match_snapshot.rs`：311 / 650
  - `src-tauri/src/overlay/manager.rs`：680 / 910
  - `src-tauri/src/overlay/calibration.rs`：66 / 650
  - `src-tauri/src/lib.rs`：357 / 650

---

## 2. 核心高风险路径逐项复核

### 2.1 完赛快照与落库一致性（3c-1 / `match_service.rs:198-257`）— 通过
- `build_match_record()` 严格只读 `CompletedMatch` 完赛快照（`initial_deck` / `sideboard` / `commander_grp_ids` / `remaining_deck` / `outside_library` / `opponent_played_cards`），不再回读已被 `begin_new_game()` 清空的实时状态，根治 F1。
- 实时快照与落库共用 `resolve_remaining()`，保证异画 / 同名卡余量折算同源。

### 2.2 开放法力颜色推断（3c-3 Q4 / `match_snapshot.rs:125-203`）— 通过
- `basic_land_color()` 精确覆盖五种基本地及 `Snow-Covered *` 变体，正确排除 `* Vista` 找地地。
- `produced_colors_from_text()` 对非基本地做 `{W}`…`{G}` 与 `ANY COLOR` 启发式解析，去重后按色 +1；未知地走 `tracing::debug!` 且绝不覆写 `opponentOpenManaTotal`，与裁决完全一致。

### 2.3 编辑态主屏工作区校准（3c-3 Q5 / `overlay/calibration.rs:16-66`）— 通过
- 检测到未最小化的 MTGA 窗口时按物理 rect 对齐；未检测到时回退至 `platform.primary_work_area()`（`SPI_GETWORKAREA`），按 overlay DPR 计算逻辑尺寸并保持 `compute_16_9_safe_viewport(logical)`。
- 广播 `overlay:calibration_state` 包含约定的全部 6 个字段（`mtgaDetected` / `physical` / `logical` / `dpr` / `targetRect` / `safeViewport`）。

### 2.4 系统托盘与关闭退路（3c-3 Q1 & Q2 / `lib.rs:163-200`）— 通过
- 启动时从 `app_preferences.locale` 决定托盘中英文，按 `tray_ready` 状态分支：`true` 时 `CloseRequested` 触发 `api.prevent_close()` + `window.hide()`；托盘创建失败（`false`）时自动退回 `shutdown.store(true, Release)` + `app_handle.exit(0)`，避免无托盘时窗口隐藏成孤儿进程。

---

## 3. 对报告 §4 两处实现微调的裁决

1. **`openManaCapsule` 挂在 `AppPreferences`（`app_settings.app_preferences`）**：**同意**。复用既有 `app:preferences_changed` 跨窗口同步链路，避免为单个布尔开关平添命令与存储键。
2. **保留 `tauri-plugin-shell::open` 并加局部 `#[allow(deprecated)]`**：**同意**。当前不扩大权限面引入 `tauri-plugin-opener` 是更稳妥的做法，后续跨版本升级 Tauri 时再统一迁移即可。

---

## 4. 唯一 P3 记录与 Phase 4 预提醒

- **P3-1（文档勘误）**：`phase3c-implementation-report.md` §3 中 `match_service.rs` 行数写为 `535/650`，实测为 `583/650`，无须为此单独提交，后续更新记录时顺手修正即可。
- **Phase 4 预提醒**：`match_state.rs` 当前 `956/960`（仅余 4 行）。进入 Phase 4（17Lands 实时评分 + `threat_eval.rs` 多因子威胁评估 + 限制赛开放法力诡计 + 轮抓/现开牌池落库）时，新增逻辑应全部落在独立服务/引擎模块中，避免再向 `match_state.rs` 追加行数。

---

**签字**：Gemini Neon（Go for Live Playtest & `phase3c` tag）
