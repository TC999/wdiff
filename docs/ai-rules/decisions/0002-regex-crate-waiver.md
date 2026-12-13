# 0002 regex crate 豁免

- 状态：Accepted
- 日期：2026-12-13
- 关联：AGENTS.md §2.1、docs/ai-rules/02-tech-stack.md

## 背景

`mdiff` 的正则相关选项依赖完整 GNU regex 实现（上游 `lib/regex.c`、`lib/regexec.c`、`lib/regex_internal.c`，数千行）。在"非必要不使用外部 crates"的约束下，手写完整 POSIX/GNU 正则引擎的成本与风险都过高；而正则只被 `mdiff` 的可选路径使用。

## 决策

1. 仅 `mdiff` 允许链接 `regex` crate；`wdiff`、`unify`、`wdiff2` 不链接。
2. 版本以 `Cargo.toml` 精确锁定（`=x.y.z`）；实际锁定值在 P0 阶段回填"版本记录"；不得使用浮动范围。
3. 匹配使用 `regex::bytes::Regex`（字节模式），保证非 UTF-8 输入与 C 版字节语义一致。
4. `regex` 的传递依赖（regex-automata、regex-syntax、aho-corasick、memchr）随本豁免一并允许，版本由 `Cargo.lock` 锁定；**禁止直接调用这些传递依赖的 API**。
5. 语法兼容边界：
   - 支持：字面量、`.`、`*`、`+`、`?`、`[...]`、`(...)`、`|`、`^`、`$`、`{n,m}`、`\` 转义、POSIX 字符类；
   - 不支持（Rust regex 能力边界）：反向引用 `\1`、环视 `(?=)`/`(?!)`、条件表达式、原子组；
   - 用户输入含不支持特性时：报错到 stderr 并以退出码 2 退出，**不得静默降级**。
6. GNU regex 与 Rust regex 的语法差异（如 `\w` 定义、Unicode 类、RE_SYNTAX 选项）在 P3 阶段建立对照清单与测试，以"同输入同输出"为验收标准；无法对齐处显式报错。

## 版本记录

- 锁定版本：待 P0 回填（`regex = "=..."`）
- 许可证：MIT / Apache-2.0 双许可，可在本项目（GPL-3.0-or-later）中链接使用；分发时保留其版权声明。

## 备选方案

- 移植 `lib/regex.c`：否决——数千行、平台假设多、维护成本高。
- 自写简化正则：仅当证实 `mdiff` 正则选项实际使用面极窄时可行；当前按上游选项面保留完整语义，故不采用；若后续证实使用面极窄，可走新 ADR 降级。
- 禁止正则选项：否决——会破坏与上游 CLI 的等价性。

## 影响

- `Cargo.toml` 使用可选依赖/feature，仅在构建 `mdiff` 时编译；
- 04 的验收必须包含正则选项的差异测试（对照 C 版行为）；
- 任何把 `regex` 用到 `mdiff` 之外的行为都需新 ADR。
