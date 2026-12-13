# 架构决策记录（ADR）

本目录存放重写项目的架构决策记录。任何影响**依赖、行为等价、i18n、平台差异、测试基线**的决策，都必须以 ADR 形式落盘后再实施。

## 命名

`NNNN-<slug>.md`，`NNNN` 从 `0001` 起递增（四位数字），`<slug>` 用英文 kebab-case，例如：

- `0001-ftl-syntax-subset.md`
- `0002-regex-crate-waiver.md`
- `0003-termcap-to-ansi-mapping.md`

## 状态机

`Proposed → Accepted → Superseded`。被取代的 ADR 保留原文，并在顶部注明被哪一篇取代；不得删除历史 ADR。

## 模板

```markdown
# NNNN <标题>

- 状态：Proposed | Accepted | Superseded
- 日期：YYYY-MM-DD
- 关联：<上游文件/测试用例/其他 ADR>（可选）

## 背景
为什么需要这个决策；涉及哪个程序、哪个行为。

## 决策
具体做法；可执行的约束条款。

## 备选方案
考虑过但未采用的做法及原因。

## 影响
测试影响、依赖影响、行为偏差、迁移步骤。
```

## 与规范的关系

- ADR 是对 `AGENTS.md` / `docs/ai-rules/*.md` 中约束的**具体化或豁免**，不得静默放松 MUST 条款。
- 依赖豁免必须同时具备：ADR 状态 Accepted + 用户书面批准 + `Cargo.toml` 精确锁版本。
- 与上游行为偏差必须同时具备：ADR 状态 Accepted + 用户书面批准 + 测试显式断言。
