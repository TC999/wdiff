# 02 — 技术栈与依赖白名单

## 1. 基础约定

- **语言**：Rust stable，edition 2021，建议 MSRV ≥ 1.75（以 `Cargo.toml` 锁定为准）。
- **平台**：优先 Linux/macOS（原项目 Unix 语义）；Windows 为兼容目标，平台差异须在 ADR 登记。
- **并发模型**：单线程，无 async runtime；并发仅为子进程（diff、pager）。
- **依赖原则**：非必要不使用外部 crates；std 能覆盖的一律手写；手写代码必须可审计、有测试。

## 2. 组件映射（C → Rust）

| 上游机制 | 上游位置 | Rust 方案 | 备注 |
|---|---|---|---|
| getopt_long 选项解析 | `src/wdiff.c`、`src/mdiff.c`、`src/unify.c`、`src/wdiff2.c` | 手写 `common/cli`：短选项、长选项、唯一前缀缩写、`--` 终止 | 必须复刻 getopt_long 的前缀缩写与错误文案 |
| fork/exec/pipe（diff、pager） | `src/pipes.c`、`launch_*_program` | `std::process::Command` + 管道；stderr 直通 | 不经 shell；PATH 查找与 exec 失败语义一致 |
| 临时文件 mkstemp + unlink | `create_template_filename`、`create_temporary_side` | `std::env::temp_dir()` + 随机唯一名 + 0600 + RAII Drop | 不可 seek 输入先转存临时文件 |
| termcap `-t` | `initialize_strings`、`start_of_*` | ANSI 转义序列（映射见 `04-parity-and-testing.md`，ADR 定案） | 不引 termcap/termion/crossterm；`TERM` 未设时报错语义保留 |
| gettext `_()`/`ngettext()` | 全部源码 | 手写 `common/i18n` + 外置 `.ftl` | 见 `03-i18n-ftl.md` |
| GNU regex（`mdiff` 正则选项） | `src/mdiff.c` | `regex` crate（**唯一豁免**，见 [ADR 0002](decisions/0002-regex-crate-waiver.md)） | 仅 `mdiff` 使用；语法差异与版本锁定见 ADR |
| gnulib `lib/`（xalloc/error/mbchar/float/…） | `lib/` | `std` | 不移植 `lib/` |
| `qsort` + 比较器 | `src/mdiff.c` | `Vec::sort_by` | 比较语义须逐项对照（含位域字段） |
| 信号 `setjmp/longjmp` | `src/wdiff.c` | `std::signal` + 中断标志 + RAII 清理 | 不得用 panic 模拟跨调用 longjmp |
| overstrike / less 输出 | `src/wdiff.c`、`src/mdiff.c` | 回退字节序列（`\b`） | 输出走字节流 |

## 3. 依赖白名单

**允许：**
- `std`（全部模块）；
- `regex`（唯一外部 crate，仅 `mdiff` 的正则相关选项；版本精确锁定并写入 ADR）。

**禁止（示例，非穷尽）：**
- Fluent 生态：`fluent`、`fluent-bundle`、`fluent-syntax`、`unic-langid`；
- i18n 替代：`gettext-rs`、`tr`、`fluent-templates`；
- CLI：`clap`、`structopt`、`argparse`、`pico-args`；
- 错误/工具：`anyhow`、`thiserror`、`log`、`env_logger`；
- 文件/终端：`tempfile`、`tempdir`、`termion`、`crossterm`、`console`、`is-terminal`；
- 平台/嵌入：`libc`（如必须调用平台原语，须 ADR）、`include_dir`、`rust-embed`、`build.rs` 资源内嵌；
- 序列化：`serde` 系（本项目无持久化格式需求）。

## 4. 新依赖审批流程（MUST）

1. 写 ADR：`docs/ai-rules/decisions/NNNN-<slug>.md`，内容包含：动机、std/手写替代不可行的理由、许可证、版本锁定策略、测试影响。
2. 取得**用户书面批准**（会话消息或 PR 评论），批准文本需可追溯。
3. 在 `Cargo.toml` 中以 `=` 精确锁定版本，并在 ADR 中登记。
4. 出现无 ADR/无批准的依赖即视为违规，必须从 diff 中回退。

## 5. 构建与产物

- `cargo build --release` 产出四个二进制：`wdiff`、`mdiff`、`unify`、`wdiff2`。
- 特性保持最小；`regex` 依赖的门控方式（feature 或独立 crate）在 ADR 中说明。
- 不引入 `build.rs` 做资源内嵌或代码生成；确需时 ADR + 用户批准。
- 不引入 proc-macro 依赖（本项目无使用场景）。
