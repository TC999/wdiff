# AGENTS.md — AI 代理行为规范（wdiff 上游参考库 / Rust 重写项目）

> 本文件是本套规范的入口。AI 代理（含子代理与自动化流水线）在进入本目录工作前，必须完整阅读本文件与 `docs/ai-rules/` 下的全部细则，并遵守其中所有 MUST 条目。
> 规范版本：v1 · 初版 · 适用于 "GNU wdiff 1.2.3 → Rust 重写" 项目。

## 0. 本仓库是什么

本目录是 **GNU wdiff 1.2.3 的上游 C 源码**（autotools 构建系统 + 内嵌 gnulib 子集 `lib/`）：

- `src/wdiff.c` — 词级 diff 前端管线（词拆分 → 调用 diff → 解析指令 → 重排输出）
- `src/mdiff.c` — 多文件差异聚类引擎（实验程序）
- `src/unify.c` — unified/context diff 互转
- `src/wdiff2.c` — mdiff 的 trampolin 入口
- `tests/wdiff.at`、`tests/cluster.at` — 行为验收的 golden 基线
- `po/wdiff.pot` 与 `po/<lang>.po` — 翻译来源（迁移为外置 `.ftl` 的输入）

它将以**只读参考基线**的形式出现在重写项目中，建议位置：

```
<rewrite-root>/upstream/wdiff-1.2.3/    ← 本目录
```

重写项目的目录约定、代码落点与测试布局见 `docs/ai-rules/01-scope-and-layout.md`。

## 1. 绝对边界（违反即失败）

1. **只读**：除本文件 `AGENTS.md` 与 `docs/ai-rules/**` 外，本目录内任何文件都不得修改、删除、重命名或重新生成。
   - 禁止修改（示例不穷尽）：`src/`、`lib/`、`tests/`、`po/`、`doc/`、`man/`、`configure.ac`、`Makefile.am`、`configure`、`aclocal.m4`。
   - 禁止在本目录根或 `src/` 下新增实现代码、构建脚本或生成物。
2. **不重写历史**：禁止 `git reset`、`git checkout -- .`、改写 tag/分支。上游文件是行为事实来源。
3. **代码写在哪里**：Rust 实现、`Cargo.toml`、`locales/`、测试 golden 一律写在重写项目根，**不得写入本子目录**。
4. **权威顺序**：行为以上游 C 源码与 `tests/*.at` 为准。本规范若与源码冲突，先以源码为准修正规范（并补 ADR），不得以"规范"为由改变行为。

## 2. 硬性技术约束（不可协商）

1. **依赖白名单**：仅 `std`；**唯一允许的外部 crate 是 `regex`**（仅 `mdiff` 的正则相关选项需要）。所有其他 crate 禁止引入，包括但不限于 fluent 系、gettext 系、clap/structopt、anyhow/thiserror、tempfile、termion/crossterm、libc、include_dir/rust-embed。审批与 ADR 流程见 `docs/ai-rules/02-tech-stack.md`。
2. **i18n**：由 gettext 迁移为 **Fluent `.ftl` + 手写最小加载器 + 翻译文件外置**。
   - 禁止任何 Fluent crate（`fluent-bundle`、`fluent-syntax` 等）；
   - 禁止把 `.ftl` 内嵌进二进制（不得使用 `include_str!`、`include_dir!`、`rust-embed`、`build.rs` 资源打包）；
   - 英文原文以代码常量兜底（等价原 msgid），翻译文件运行时从磁盘加载；
   - 完整方案见 `docs/ai-rules/03-i18n-ftl.md`。
3. **行为等价**：CLI 选项集与语义、退出码（0/1/2）、stdout/stderr 文本、临时文件语义、信号与分页器行为，必须与上游**逐字节等价**。范围与验收见 `docs/ai-rules/04-parity-and-testing.md`。
4. **字节语义**：词分割、行分割、校验和一律按**字节**（`u8`/ASCII 空白）处理，不得改用 Unicode `char::is_whitespace`，以保证与 C 版逐字节一致、校验和一致。
5. **每步验证**：任何提交前必须通过 `cargo build --release`、`cargo test`、golden 对拍与 `cargo fmt --check`；验收清单见 `04-parity-and-testing.md`。

## 3. 工作流程（摘要）

- 阶段顺序固定：**P0 基线脚手架 → P1 `unify` → P2 `wdiff` + `wdiff2` → P3 `mdiff` → P4 分发收尾**；不得跳阶段、不得同会话并行推进两个程序。
- 一次会话一个原子目标（一个函数/一个选项/一条测试/一份文档）；动手前先读对应 C 源码与 `tests/*.at` 用例。
- 重大决策、依赖豁免、与上游的必要偏差，必须写 ADR（`docs/ai-rules/decisions/NNNN-*.md`）并在同一提交中更新相关规范。
- 完整阶段定义、提交规范、代码风格见 `docs/ai-rules/05-workflow-and-style.md`。

## 4. 文档维护

- 本套文档是本目录唯一可写的区域；修订文档不得夹带代码改动。
- 文档中不得出现绝对路径、盘符或个人目录；一律使用相对本目录的路径。
- 不得留下无负责人的"TODO/待定"；未决事项必须进入 ADR 并标注状态。
