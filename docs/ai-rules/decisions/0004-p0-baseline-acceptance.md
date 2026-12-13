# 0004 P0 基线脚手架验收与 i18n 语法澄清

- 状态：Accepted
- 日期：2026-12-13
- 关联：AGENTS.md、docs/ai-rules/01-scope-and-layout.md、02-tech-stack.md、03-i18n-ftl.md、04-parity-and-testing.md、05-workflow-and-style.md

## 背景

P0 的完成判据（05 阶段表）是：Cargo 骨架；`common/`（cli、i18n、pipe、emphasis、stats）；测试工具与 golden 提取；`cargo test` 可运行；无程序功能。

本 ADR 记录 P0 的实际交付、实现取舍、对既有规范的澄清，以及阶段验收结果。

## 决策

### 1. 交付内容

- **Cargo 骨架**：一个 lib（`src/lib/lib.rs`）加四个 bin（`src/bin/{wdiff,mdiff,unify,wdiff2}.rs`）。bin 目前只向 stderr 打印占位提示并以退出码 2 结束，P1 起逐个替换为真实实现。
- **common 模块**：
  - `cli`：手写 getopt_long 兼容解析器。覆盖短选项聚合、短/长选项的必需与可选参数、长选项唯一前缀缩写、精确匹配优先、`flag` 型长选项、`--` 终止、非选项重排、POSIXLY_CORRECT；错误以结构化 `OptError` 返回，并附 glibc 风格的英文文案生成。`Parser` 实现 `Iterator`。
  - `i18n`：手写 .ftl 子集解析器与渲染器、语言链解析、外置文件查找（`$WDIFF_LOCALEDIR`、可执行文件旁 `locale/`、编译期 LOCALEDIR）、警告去重、英文常量回退；不引入任何 Fluent crate，不内嵌资源。
  - `emphasis`：默认 `[- -]` / `{+ +}` 标记、ADR-0003 的 ANSI 映射、用户自定义序列的叠加顺序、`-1/-2/-3` 抑制逻辑、overstrike（含下划线特例）与 less 模式空白叠印。
  - `stats`：对应 `print_statistics` 的六类计数与统计块渲染；百分比由调用侧按 C 的 `%.0f` 预格式化。
  - `pipe`：对应 `readpipe` / `writepipe` 的子进程与管道封装，stderr 直通，显式 `wait` 回收。
- **locales 种子夹具**：`locales/en/wdiff.ftl`、`locales/zh_CN/wdiff.ftl`、`locales/fr/wdiff.ftl`，当前只含 P0 已落地的统计消息；P1–P4 按 `po/wdiff.pot` 分批补齐。
- **测试工具**：`tools/extract-golden.py` 从 `upstream/wdiff-1.2.3/tests/*.at` 提取 `AT_DATA` 与 `AT_CHECK` 到 `tests/fixtures/` 与 `tests/golden/`，展开 Autotest quadrigraph。产物按 `AT_SETUP` 分组。
- **测试**：72 个单元测试、1 个集成测试（project locales 加载与语言回退），以及提取后的 golden 基线文件。

### 2. 规范澄清（解决内部冲突）

1. **key 字符集**：03 §2.2 与 ADR-0001 写作 `[A-Za-z0-9_-]+`，但 03 §4.1 的 key 命名示例含点号（如 `wdiff.error.no-suitable-temp-dir`）。以 §4.1 为准，加载器接受 `[A-Za-z0-9_.-]+`；03 与 ADR-0001 同步补充说明。
2. **多行 select 的顶格闭合**：.ftl 中，未闭合的 `{` 允许后续行顶格续写（含结束的 `}`）。加载器以未转义花括号深度判断，避免顶格 `}` 被当作新消息而截断模板。03 §2.2 的"缩进续行"规则据此补充一行。
3. **英文兜底模板**：英文常量使用与翻译相同的模板语法（`{$name}` / `{ $count -> ... }`），而不是 C 的 printf 原文。文案逐字等价，只是占位符形式按 ADR-0001 类型化；任何调用点都必须保证英文模板可解析。
4. **统计消息的前导空格**：C 的 msgid 以两个空格开头，但 Fluent 会去掉值首空白。统计渲染代码统一写出这两个空格，翻译文件不携带它们，避免翻译侧丢失或重复缩进。
5. **golden 提取工具的实现语言**：使用 Python 3，仅开发期运行；不参与 Cargo 构建、不被运行时依赖，也不读取 upstream/ 以外的输入。它不属于 02 的 Rust 依赖白名单范畴。

### 3. 明确不做（留待后续阶段）

- bin 不实现参数解析、不输出上游文案、不写文件（P1 起）。
- 不安装 locales、不生成安装路径（P4）。
- 不支持 getopt 的前导 `-`（RETURN_IN_ORDER）模式；上游四个程序均未使用。
- 不查询 termcap/terminfo 数据库；`-t` 固定映射见 ADR-0003。

## 备选方案

- **英文兜底继续使用 printf 风格**：否决。会引入两套模板语法与两套参数模型，且无法在不引入格式化库的前提下安全实现。
- **让 `Parser` 的 `next` 改名而不实现 `Iterator`**：可行但调用点不自然；实现 `Iterator` 后语义清晰，也消除了 clippy 的命名歧义警告。
- **在统计消息中保留前导空格并由翻译文件维护**：否决。Fluent 语义会 trim 值首空白，需要额外转义机制，收益低于在渲染处固定输出。

## 影响

- 03 §2.2 的 key 规则与续行规则已按第 2 节同步修订；ADR-0001 末尾增加补充注记。
- 04 §2 补充 golden 提取工具与目录说明。
- P1 以 `unify` 为第一个真实程序，复用 `cli`、`i18n`、`emphasis`、`stats`。
- 验收结果（2026-12-13）：`cargo build --release`、`cargo test`（72 单元 + 1 集成 + 0 doc）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 全部通过；尚无程序功能，因此无行为偏差可对照。
