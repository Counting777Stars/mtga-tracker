# ADR-001：悬浮窗穿透、焦点、热区与 DPI 机制

- 状态：Accepted
- 日期：2026-12-09
- 关联：Issue #15（协作架构 v2 迁移前提）；Batch 2C-2 `5d88150`；回退基线 `25e3439` / tag `rollback-phase3g-3h`
- 影响层级：**Tier 2**（Win32/焦点/穿透底层，任何改动必须先 RFC + Mutual Go）

## Context（为什么必须做决定）

MTGA 记牌器是**覆盖在游戏之上的透明窗口**，必须同时满足：

1. 游戏有焦点时鼠标事件**穿透**到 MTGA（否则会挡住操作）；
2. 用户悬停/编辑时窗口要能**接收交互**（拖拽、筛选、悬停预览）；
3. MTGA 全屏/切换焦点/最小化时窗口需正确显隐，不能抢焦点、不能闪烁；
4. 4K + 175% 缩放下位置/尺寸必须按**物理像素**换算。

Phase 3g/3h 曾尝试改动该路径，直接引发「锁定态点击失效 + 编辑态显示异常」，最终整体回退
（`72cce5f`，回退到 `25e3439`；tag `rollback-phase3g-3h`）。这证明该子系统是**高风险 Tier 2 区**，
不能靠「看着没问题」的局部改动推进。

## Decision（决定了什么）

### D1. 点击穿透只走一条原生路径

- 唯一入口 `overlay::manager::apply_click_through_reason(window, ignore, reason)`：
  调原生 `set_ignore_cursor_events(ignore)`，成功后通过 `app.run_on_main_thread` 排一个
  `win32::after_click_through_apply` 回调，在回调里重新断言扩展样式不变量
  `WS_EX_TRANSPARENT`（ignore 时）/`WS_EX_NOACTIVATE|WS_EX_LAYERED`，并输出**一行** EXSTYLE 自证日志
  （`overlay click-through state` / `... mismatch`，含父窗口与前 4 个子窗口）。
- 不再存在第二套「JS 侧忽略鼠标」或「定时器反复 set」的并行实现——多路径会互相覆盖状态。

### D2. show 路径必须同步 tao 的 VISIBLE 缓存

- 显示窗口优先 `overlay.show()`；失败/无焦点场景用原生 `SW_SHOWNA` 兜底。
- **原生 `SW_SHOWNA` 会绕过 tao 的 `WindowFlags::VISIBLE` 缓存**：若不同步，下一次
  `set_ignore_cursor_events(true)` 时 tao 认为窗口已隐藏，会走 `ShowWindow(SW_HIDE)` 把悬浮窗弄没。
- 因此原生 show 之后必须同步 tao 的 VISIBLE flag（Batch 2C-2 修正 A），再执行穿透状态应用。
  `tao 0.38` 的 `WindowFlags::apply_diff` 只处理**变化**的 flag，缓存不同步时行为不可预测。

### D3. 焦点/热区用轮询 + 迟滞，不用事件驱动

- `poll_loop.rs` 每 **33ms** 采样前台窗口，`decide_focus_visibility(...)` 决定显隐；
- 失焦有 **250ms** 去抖（防焦点乒乓闪烁）；
- 热区进出用 **4px 迟滞 + 150ms 退出去抖**（`useInteractiveHotzone`），避免边缘抖动；
- **列表滚动热区（Issue #89）**：牌库列表锁定态滚轮热区覆盖**整个可滚动列表矩形**（热区 id 以 `-scroll` 结尾，如 `match-deck-scroll` / `opponent-deck-scroll`），`sanitize_hotzones` 对该类热区允许 420×1400；非滚动热区仍受 420×120 上限。列表未溢出或折叠时热区自动注销，恢复穿透。
- 编辑态强制显示、MTGA 聚焦自动现身、`showOverlayOnStart` 开关均为该状态机的输入。

### D4. DPI 一律用物理矩形

- `set_position`/`set_size` 用**物理像素**；4K@175% 下逻辑约 2194×1234、物理 3840×2160（dpr 1.75）。
- 热区、命中测试、窗口 bounds 日志统一物理坐标，禁止在跨层调用里混用逻辑坐标。

## Consequences（后果、红线、禁止事项）

- **禁止**在未 RFC 的情况下改 `overlay/` 下的穿透/显隐/焦点/热区/DPI 代码；这类改动默认 Tier 2。
- **禁止**同时使用原生 Win32 窗口操作与 tao 窗口 API 而不做缓存同步（D2 的教训）。
- 新窗口/子 WebView 必须沿用 D1 的单一入口并产出 EXSTYLE 日志；否则回归无法取证。
- 保留行为：`×` = 最小化到托盘，托盘/顶栏按钮才退出。
- 回归验证：`tools/debug_phase3e_verify.py` / `debug_phase3f_verify.py` 各 6/6，外加用户实机锁定态点击测试。

## References

- 源码：`src-tauri/src/overlay/{mod.rs, manager.rs, win32.rs, poll_loop.rs}`、`src/components/overlay/*`
- 提交：`5d88150`（Batch 2C-2）、`72cce5f`（回退）、tag `rollback-phase3g-3h`
- 历史取证：`docs/archive/phase3-exchange/inbox/2026-12-09-neon-batch2c2-*.md`、`outbox/2026-12-09-lead-batch2c2-*.md`
