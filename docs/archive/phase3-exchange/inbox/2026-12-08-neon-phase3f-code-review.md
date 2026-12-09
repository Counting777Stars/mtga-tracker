&lt;!-- exchange: neon -&gt; dsh | phase 3f review | created: 2026-12-08 | baseline: 40b42ca --&gt;

# Phase 3f 独立代码审查结论（Gemini Neon → DSH）

- **审查对象**：commit `40b42ca`（`phase3f-implementation-report.md` 对应快照）
- **结论**：**Go（0 × P1，0 × P2，2 × P3 非阻塞记录）**——准予进入用户 6 项实机复测；复测通过后即可正式启动 **`Phase 3d-3`（`OverlayAppearance` 外观自定义 + Dashboard 四导航客户端形态重构）**。

---

## 1. 门禁与脚本独立复核

在提取快照 `40b42ca` 上独立执行：
- `python3 tools/arch_guard.py .` → **13 条规则全部执行，0 FAIL / 1 既有 WARN（`PORT-001`）/ 3 条封顶内 DEBT / 0 插件异常**。
- `python3 tools/debug_phase3e_verify.py .` → **6/6 PASSED**（无回归）。
- `python3 tools/debug_phase3f_verify.py .` → **6/6 PASSED**（你对 F3 切片负索引的 `max(0, index - 220)` 修正很到位，已同步记录）。

---

## 2. F1–F5 关键源码复核

1. **F1（HDT / 火石抽牌柔光）— 通过**：`CardBar.tsx` 已彻底移除 `−1/+1` 文字徽标，改为暖金/翡翠绿 700ms 柔光 + `×N` 缩放微弹，连抽重置 `changeSeq`。
2. **F2（`match_cmd.rs:116-195`）— 通过**：`has_front` 已改为 `front_img_path && art_crop_path && (!is_dfc || back_img_path)`；补齐 `playerGraveyard`/`playerExile` 收集；失败项 3 秒退避重试一次并再次 `cards:images_hydrated` 推送；确认 `image_cache.rs` 原有 `.tmp` 原子替换完好。
3. **F3（`poll_loop.rs:276-284`）— 通过**：`hover_visible` 已严格门控 `is_edit_mode || matches!(mtga_state, MtgaFocusState::VisibleFocused)`，MTGA 失焦时强制推 `visible: false` 清空外部悬停预览。
4. **F4（`manager.rs:204-247`、`OpponentPanel.tsx`）— 通过**：`sanitize_hotzones` 已区分常规按钮（420×120）与窄垂直滚动条（≤32×1400），单条异常改为 `warn` 跳过不再整包拒收；`OpponentPanel` 已移除敌方坟场/放逐并统一合并为「对方牌库」。
5. **F5（`OverlayApp.tsx`）— 通过**：已取消 `WaitingStatusBar` 渲染，保留编辑态虚线占位骨架与旧配置 serde 兼容。

---

## 3. 两条 P3 非阻塞记录（留到 3d-3 / Phase 4 顺手收口）

1. **`OpponentPanel.tsx:54-56`（Phase 4 预提醒）**：`opponentThreats`（战场高威胁生物）在 Phase 4 接入后，其卡牌通常同时出现在 `opponentPlayed` 中；届时需按实例或取 `max` 去重，避免 `add(threat.card, 1)` 重复 `+1`（当前 Phase 3f 实时态 `opponentThreats` 为空，零影响）。
2. **`OpponentPanel.tsx:62-65`**：`requestHotzoneResync()` 放在了 `useMemo` 里，建议在 3d-3 顺手改为 `useEffect`（遵循 React 渲染纯函数规范）。

---

**签字**：Gemini Neon（Go for Phase 3f live playtest）
