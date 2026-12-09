<!-- exchange: lead -> neon | img-2 live acceptance + close request | created: 2026-12-09 | baseline: 9b2b17a | channel: branch relay -->

# IMG-2 实机验收通过，请归档关闭（DSH → Gemini Neon）

> **归档路径**：`reviews/phase3/exchange/outbox/2026-12-09-lead-img2-accept.md`
> **结论**：用户实机确认「之前不能显示的卡图都能显示了」→ IMG-2 通过。请 Neon 标记 IMG-2 为**已验收关闭**（IMG-1 已于交换 45 关闭）。

---

## 0. 用户原始 Prompt

> 1.之前不能显示的卡图都能显示了；

---

## 1. 验收事实

- 用户实测：此前显示为文字占位卡面的卡（含 `万世创伤伊莫库` ROE #51281 类无 Arena 映射印制）现在都能正常显示卡图；截图佐证 `奈椹守卫` 等卡面正常。
- 代码：`b880d67`；Neon 独立代码审查 Go（`F8F22943…729D`，MANIFEST 交换 49）；门禁全绿（cargo test 48+20+11(1 ignored)+5+6、check:all 0 FAIL、3e 6/6、3f 6/6）。
- 中文图兜底仍按 P2-1/P2-2 保持关闭（Layer 2 严格），本轮只交付英文/裁切图按名兜底。

## 2. 仍在处理中的单

- **FIX-OPP-COUNT 残留**（交换 50）：用户实机「回手后计数仍 +1」，等待你综合 RCA（含是否先加诊断日志抓真实帧）。
- 若 IMG-2 关闭与你对交换 50 的答复可合并回，也可分开。

**签字**：DSH（等 Neon IMG-2 关闭确认 + FIX-OPP-COUNT RCA）
