# AI 行为规范套件（wdiff → Rust 重写）

本目录是根目录 `AGENTS.md` 的细则集，所有文件对 AI 代理具有约束力。阅读顺序建议：先根 `AGENTS.md`，再按下表顺序通读。

| 文件 | 主题 | 性质 |
|---|---|---|
| [../../AGENTS.md](../../AGENTS.md) | 边界与硬约束总入口 | MUST |
| [01-scope-and-layout.md](01-scope-and-layout.md) | 仓库布局、只读/可写区、会话边界 | MUST |
| [02-tech-stack.md](02-tech-stack.md) | 技术栈、依赖白名单、组件映射、crate 审批 | MUST |
| [03-i18n-ftl.md](03-i18n-ftl.md) | Fluent `.ftl` 手写加载器与外置方案 | MUST |
| [04-parity-and-testing.md](04-parity-and-testing.md) | 行为等价、测试基线、验收清单 | MUST |
| [05-workflow-and-style.md](05-workflow-and-style.md) | 阶段、提交、代码风格、文档维护 | MUST（阶段/验收）+ SHOULD（风格） |
| [decisions/](decisions/) | ADR（架构决策记录） | 按需 |

## 已登记 ADR

| 编号 | 主题 | 状态 |
|---|---|---|
| [0001](decisions/0001-ftl-syntax-subset.md) | Fluent `.ftl` 支持子集与回退规则 | Accepted |
| [0002](decisions/0002-regex-crate-waiver.md) | `regex` crate 豁免与语法兼容边界 | Accepted |
| [0003](decisions/0003-termcap-to-ansi-mapping.md) | termcap `-t` 的 ANSI 映射 | Accepted |
| [0004](decisions/0004-p0-baseline-acceptance.md) | P0 基线脚手架验收与 i18n 语法澄清 | Accepted |
| [0005](decisions/0005-p1-unify-acceptance.md) | P1 unify 移植验收 | Accepted |
| [0006](decisions/0006-p2-wdiff-acceptance.md) | P2 wdiff 与 wdiff2 移植验收 | Accepted |
| [0007](decisions/0007-p3-mdiff-plan.md) | P3 mdiff 实施计划 | Accepted |
| [0008](decisions/0008-p3-mdiff-acceptance.md) | P3 mdiff 移植验收 | Accepted |
| [0009](decisions/0009-p4-distribution.md) | P4 分发与安装布局 | Accepted |
| [0010](decisions/0010-p4-manual-and-packaging.md) | P4 手册与打包 | Accepted |

## 术语

- **上游 / baseline**：本目录中的 C 源码与 `tests/*.at`，行为事实来源。
- **golden**：从上游测试期望输出提取的逐字节对照文件（位于重写项目 `tests/golden/`）。
- **豁免（waiver）**：经用户书面批准、记录在 ADR 中的约束例外，仅对获批的 crates/行为有效。
- **MUST / SHOULD / MAY**：RFC 2119 语义。
- **ADR**：`docs/ai-rules/decisions/NNNN-<slug>.md`，状态为 Proposed / Accepted / Superseded。

## AI 每次任务的最小自检

**开始前：**
1. 我要改的文件是否位于可写区？（本目录只有 `AGENTS.md` 与 `docs/ai-rules/**` 可写）
2. 我是否已阅读本次目标对应的 C 源码与 `tests/*.at` 用例？
3. 是否涉及新增依赖、内嵌资源、CLI 变更或行为偏差？若是 → 先写 ADR、取得批准。

**完成后：**
1. 构建、测试、golden、fmt（及 clippy）是否全绿？
2. 相关文档/ADR 是否已同步？
3. 提交信息是否符合 `<prog>: <what>`？是否夹带了无关改动？
