# 04 — 行为等价与测试验收

## 1. 等价范围（MUST）

### 1.1 CLI 与退出码

- 四个程序的短/长选项、唯一前缀缩写、`--` 语义、参数校验与报错文本，逐项对照源码中的 `longopts`/`long_options` 与 `usage()`。
- 选项以源码为准（示例：`wdiff` 的 `-a/-1/-2/-3/-i/-l/-n/-p/-s/-t/-k/-d/-w/-x/-y/-z`；`mdiff` 的 `-1/-2/-3/-A/-G/-J/-W/-v` 及长选项；`unify` 的 `-c/-o/-e/-s`；`wdiff2` 透传 + `-W`），**不得增删选项，不得改变选项语义**。
- 退出码：
  - `0`：成功且无差异（`wdiff` 四类计数全零；`unify` 成功）；
  - `1`：检出差异（`wdiff` 的 `count_isolated_left/right`、`count_changed_left/right` 任一非零；`mdiff` 检出差异）；
  - `2`：使用错误或运行错误。

### 1.2 输出文本

- stdout/stderr 逐字节一致：强调标记（`[- … -]`、`{+ … +}`）、分隔线、统计行、usage 与 `--help` 全文、错误消息。
- 标准输入显示名 `<stdin>` 一致。

### 1.3 数据流语义

- `-d`（从 unified diff 拆分两侧）与 `split_diff` 行为一致；
- 不可 seek 输入（stdin、进程替换）先转存临时文件；
- `\r` 与 `\n` 均视为行界；
- 词分割按字节 ASCII `isspace`（空格、`\t`、`\n`、`\v`、`\f`、`\r`），**不得**扩到 Unicode 空白语义；
- 校验和按字节计算，与 C 版位运算法则一致（`checksum = (checksum << 5) + (checksum >> 25) + byte`；中间值为 32 位 unsigned，最终存入 item 的 30 位字段；`BITS_PER_TYPE = 2`，见 [ADR 0007](decisions/0007-p3-mdiff-plan.md) 的规范修正）。

### 1.4 强调/终端模式

| 模式 | 上游行为 | 重写要求 |
|---|---|---|
| 默认 | `[- … -]` / `{+ … +}` | 逐字节一致 |
| `-p` overstrike | `字\b字`、`_\b字` | 逐字节一致 |
| `-k`/`-l` less 模式 | `\b` 序列 | 逐字节一致 |
| `-t` termcap | `us/ue/so/se` 终端能力 | 以 ANSI 等价：`us→\x1b[4m`、`ue→\x1b[24m`、`so→\x1b[1m`、`se→\x1b[22m`（映射见 [ADR 0003](decisions/0003-termcap-to-ansi-mapping.md)）；测试按该映射逐字节断言 |
| `-n` avoid-wraps | 换行处理 | 与 C 版一致 |

### 1.5 信号、分页器、环境

- 信号：SIGINT/SIGPIPE/SIGTERM → 清理临时文件与子进程 → 退出码 2（对照 `src/wdiff.c` 的 `signal_handler`/`longjmp` 收尾逻辑）。
- 分页器：`-a` auto-pager、`-l` pr 分页模式；`PAGER`/`WDIFF_PAGER` 优先于编译期默认；less 默认参数 `-X -R`。
- 环境变量：`LANG/LC_ALL/LC_MESSAGES/LANGUAGE`（i18n）、`TMPDIR`、`TERM`、`PAGER`。

## 2. 测试基线

- 主基线：`tests/wdiff.at` 的全部 `AT_CHECK`（含期望 stdout/stderr/退出码）。
- 聚类基线：`tests/cluster.at`。
- 转换方式：重写项目 `tests/it/*.rs`，每条 `AT_CHECK` 一个测试函数：
  - 用 `std::process::Command` 调用 release 二进制；
  - `env_clear()` 后显式设置所需变量；`TMPDIR` 指向测试临时目录；
  - golden 期望文本直接取自 `.at`，放在 `tests/golden/`；
  - 依赖 shell 的步骤（管道、重定向、`test -f`）在测试中显式建模，不得跳过。
- `AT_CHECK` 中依赖平台的部分（如 `less` 可用性、终端能力）须显式标注并单独跑 `-t` 专项用例。
- 提取工具：`tools/extract-golden.py`（开发期 Python 脚本，不参与 Cargo 构建）把 `AT_DATA`/`AT_CHECK` 展开为 `tests/fixtures/` 与 `tests/golden/`；产物按 `AT_SETUP` 分组并随仓库提交。

## 3. 验收清单（每次提交前 MUST）

1. `cargo build --release` 成功，无新增 warning（建议 `RUSTFLAGS="-D warnings"`）。
2. `cargo test` 全绿（含 golden 与 i18n 夹具）。
3. `cargo fmt --check` 通过。
4. `cargo clippy --all-targets -- -D warnings` 通过（SHOULD；阶段验收时必须）。
5. 行为改动 → 对应程序的**全部** golden 逐字节通过（diff 为零）。
6. CLI/错误文案改动 → `--help` 与错误消息对照通过。
7. i18n 改动 → `WDIFF_LOCALEDIR=locales` 下中英两语言用例通过。
8. 新增/变更决策 → ADR 已提交且状态正确。

## 4. 与上游的允许偏差

- 任何偏差必须同时满足：ADR 状态 Accepted、用户书面批准、测试显式断言该偏差（不得静默）。
- 默认原则：**先等价实现，再谈优化**；性能优化不得改变输出与退出码。
