# 0005 P1 unify 移植验收

- 状态：Accepted
- 日期：2026-12-13
- 关联：docs/ai-rules/05-workflow-and-style.md 阶段表、04-parity-and-testing.md、ADR-0004

## 背景

P1 的目标是把 `unify` 从 C 移植到 Rust，并打通 golden 对拍链路。上游 `tests/` 只有 `wdiff.at` 与 `cluster.at`，没有 unify 的 `AT_CHECK`；因此先在仓库外的临时目录 out-of-tree 构建上游 unify 作为 oracle，对拍通过后再把 oracle 输出固化为 golden。

## 决策

### 1. 实现

- src/bin/unify.rs 逐状态移植 `FIND_NEXT / PARSE_UNIDIFF / UNI_LINES / PARSE_CDIFF / PARSE_OLD / CHECK_OLD / OLD_LINES / PARSE_NEW / NEW_LINES`。
- C 的链表（`root/head/hold`）用 `Vec<Line>` 加 `Option<usize>` 索引模拟，保留"在 hold 后插入"与跨 hunk 复用上下文行的语义。
- 行读取模拟 `fgets(buffer, 2048)`：每块最多 2047 字节或到换行，超长行分块与 C 一致。
- 选项集、长选项 `flag`（`--help/--version`）、`--`、操作数与非选项重排复用 P0 的 `cli` 模块。
- 退出码：成功 0；usage 与运行错误使用 C 的 `EXIT_FAILURE = 1`（注意 wdiff 的 `EXIT_ERROR` 是 2，两者不可混用）。
- 错误文案逐字复刻（含反引号与行号），经 i18n 模板输出。
- usage 拆为逐行 key（`unify.usage.*`），与 C 的逐条 `fputs` msgid 粒度一致；错误为 `unify.error.*`。

### 2. i18n 修正（P0 遗留）

- 删除"找不到任何翻译目录"的 stderr 警告：gettext 在无翻译文件时静默回退英文；P0 的警告会污染所有程序 stderr。03 §3.4 的"文件不存在"按 gettext 语义解释为"文件存在但不可读/解析失败"才警告。
- 同行值只去掉 `=` 后的一个分隔空格，其余前导空白属于消息值；C 的 msgid 可能以空格开头（统计消息、usage 选项行）。该规则已写入 03 §2.2。
- `locales/en` 补全 unify 的 usage 与错误消息；`zh_CN/fr` 的 unify 文案在 P4 按 po 统一迁移。

### 3. 测试基线

- oracle：在仓库外的临时目录 out-of-tree 构建（`configure` + `make -C src unify`），不提交产物，上游目录保持只读。
- golden：14 个用例、42 个文件（stdout/stderr/退出码），覆盖 unidiff↔cdiff、`-p/-U/-u/-c/-o/-=`、`-e/-s`、多文件/缺文件/未知选项/`--help/--version`、stdin、2048 字节分块长行、非 UTF-8 字节、真实 `diff -u/-U1/-c` 输出。
- 生成时把 argv[0] 归一化为 `unify`；测试运行后做同样归一化，逐字节比较。
- 另加英文目录一致性测试：`WDIFF_LOCALEDIR=locales LANGUAGE=en` 的 `--help` 与 `LC_ALL=C` 兜底完全一致。

## 备选方案

- 手工推导 golden：否决。状态机的边缘行为（跨 hunk 行号修正、旧式 cdiff、分块长行）很难凭阅读保证。
- 让测试依赖 oracle 构建：否决。CI 不应依赖 C 工具链；golden 固化后测试只依赖仓库内容。

## 影响

- P1 判据满足：`tests/unify.rs` 全绿。
- 集成测试增加 2 个（golden 对拍、英文目录一致性）；单元测试仍为 72。
- 无已知行为偏差；`-t` 等未涉及的路径不属于 unify。
- 下一步 P2：`wdiff` + `wdiff2`。

验收（2026-12-13）：`cargo build --release`、`cargo test`（72 单元 + 3 集成）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 全部通过。
