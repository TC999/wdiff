# 0003 termcap → ANSI 映射

- 状态：Accepted
- 日期：2026-12-13
- 关联：AGENTS.md §2.3、docs/ai-rules/04-parity-and-testing.md

## 背景

上游 `-t`（termcap 模式）在 `wdiff.c`/`mdiff.c` 中通过 `tgetent`/`tgetstr` 读取终端能力 `us`（下划线开始）、`ue`（下划线结束）、`so`（standout 开始）、`se`（standout 结束），再以 `tputs` 输出。Rust 标准库没有 termcap/terminfo；在零依赖约束下改用 ANSI 转义序列。

## 决策

| 上游能力 | 语义 | ANSI 映射 |
|---|---|---|
| `us` | 下划线开始 | `\x1b[4m` |
| `ue` | 下划线结束 | `\x1b[24m` |
| `so` | 插入词强调开始 | `\x1b[1m`（加粗） |
| `se` | 插入词强调结束 | `\x1b[22m`（取消加粗） |

- 理由：wdiff 文档将插入词描述为 "bolded"，`so/se` 选加粗比反显（`\x1b[7m`）更贴近语义；`us/ue` 保持下划线。
- `-t` 输出与 C 版**不逐字节相同**（C 版序列取决于终端数据库）；该偏差仅限 `-t` 模式，并且测试必须显式断言本映射，不得声称整体等价。
- `TERM` 未设置：保持原版报错文案（"select a terminal through the TERM environment variable"）并退出 2。
- 不查询 termcap/terminfo 数据库：因此"未知终端类型"不再报错（与 C 版差异，登记于此）；`TERM` 只需非空。
- `-K`/`--no-init-term`：保持为 no-op 兼容选项（原用于抑制 termcap 初始化）。
- 与 `-p`（overstrike）、`-k`/`-l`（less）模式的优先级与互斥关系以源码为准，本 ADR 不改变。

## 备选方案

- 自读 terminfo 数据库：否决——解析复杂、跨平台路径不一，收益仅限少数终端。
- 引入 termion/crossterm：禁止（见 02 白名单）。
- `so → \x1b[7m`（反显，贴近 xterm 的 standout）：备选；若用户要求与 `tput smso` 一致，可经新 ADR 切换。

## 影响

- 04 的 `-t` 行引用本 ADR；
- 新增专项测试：`TERM=xterm-256color` 下 `-t` 输出逐字节断言；`TERM` 未设时退出码 2 与错误文案；`-t` 与默认/`-p`/`-k` 模式互斥行为；
- 默认输出模式不受影响。
