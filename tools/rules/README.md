# `tools/rules/` —— 自定义架构规则插件

> 声明式规则写在 `tools/arch_rules.json`；**只有 JSON 表达不了的复杂判定**才写成这里的 Python 插件。
> 插件目录由 `tools/arch_guard.py` 自动扫描：`*.py` 全部加载，文件名以 `_` 开头则跳过。

## 契约

每个插件模块实现一个函数：

```python
def check(root: Path, phase: str) -> list[dict]: ...
```

| 参数 | 含义 |
|---|---|
| `root` | 项目根目录的**绝对** `pathlib.Path` |
| `phase` | `"all"` 或 `"phase1"` … `"phase6"`，与 `--phase` 参数一致 |

返回值是**结果列表**，每项可以是一个 `dict`，也可以是 `arch_guard.Finding` 实例。用 `dict` 更省事，字段与 `Finding` 对齐：

| 字段 | 必填 | 说明 |
|---|---|---|
| `rule_id` | ✅ | 规则 ID，沿用现有命名风格，如 `CUSTOM-001-no-xxx` |
| `severity` | ✅ | `"P1"` / `"P2"` / `"P3"` |
| `path` | ✅ | 相对 `root` 的路径，统一用 `/` 分隔 |
| `line` | ❌ | 1 基行号；整文件级问题传 `None` |
| `message` | ✅ | 人话描述，写清「哪条约束、怎么破的」 |
| `hint` | ❌ | 最小修复建议 |
| `baselined` | ❌ | `True` 表示这是已认账的历史欠账，不算失败（默认 `False`） |

## 判定语义

- `P1` / `P2` 且未 `baselined` → **FAIL**，退出码 `1`。
- `P3` 且未 `baselined` → **WARN**，退出码 `0`；加 `--strict` 才算失败。
- `baselined=True` → **DEBT**，只打印不判失败。
- 引擎自身跑不动（规则清单缺失、或插件异常）→ 退出码 `2`。

## 异常隔离

插件在三个环节抛异常都会被引擎捕获，**不会中断其他规则与其他插件**：

| 环节 | 触发条件 |
|---|---|
| `load` | 语法错误、`import` 失败、`spec` 构建失败 |
| `run` | `check(root, phase)` 内部抛异常 |
| `result` | 返回的不是 `dict`/`Finding`，或 `dict` 缺必填字段 |

表现：输出一行 `[PLUGIN_ERROR] 文件名（stage）-> 异常类型: 原因`，`--json` 输出里对应 `plugin_errors` 字段，
并且**整个进程返回退出码 `2`**——刻意与「规则违规 = 1」「全部通过 = 0」区分开，避免"插件写崩了"被误读成"代码违规"。

## 最小示例

```python
# tools/rules/no_console_log.py
from pathlib import Path


def check(root: Path, phase: str) -> list[dict]:
    if phase not in ("all", "phase3"):
        return []
    findings = []
    for path in (root / "src").rglob("*.tsx"):
        for lineno, text in enumerate(
            path.read_text(encoding="utf-8", errors="ignore").splitlines(), start=1
        ):
            if "console.log(" in text:
                findings.append(
                    {
                        "rule_id": "CUSTOM-001-no-console-log",
                        "severity": "P3",
                        "path": path.relative_to(root).as_posix(),
                        "line": lineno,
                        "message": "前端组件里残留 console.log",
                        "hint": "改用项目的日志/错误上报通道，或直接删除。",
                    }
                )
    return findings
```

## 约定

1. **只读**：插件不得写盘、不得改状态；审查引擎要能被 CI 反复跑。
2. **只用标准库**：`arch_guard.py` 是零依赖脚本，插件跟随这一约束。
3. **必须可解释**：`message` 要说清约束与违规点，`hint` 给最小修法，别只丢一个「不符合规范」。
4. **优先声明式**：能用 `arch_rules.json` 的 `forbid_pattern` / `import_boundary` / `max_lines` / `json_assert` 表达的，不要写插件。
5. **历史欠账走 `baseline`**：不要靠在插件里写 `if 文件名 == "xxx": return []` 来豁免，那会让欠账隐形。
