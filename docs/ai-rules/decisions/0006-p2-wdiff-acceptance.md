# 0006 P2 wdiff 与 wdiff2 移植验收

- 状态：Accepted
- 日期：2026-12-13
- 关联：docs/ai-rules/05-workflow-and-style.md 阶段表、04-parity-and-testing.md、ADR-0003、ADR-0005

## 背景

P2 的目标是移植 wdiff 前端管线（词拆分、diff 子进程、指令解码、输出重排）与 wdiff2 trampolin，并让上游 wdiff.at 的全部 AT_CHECK 变为可运行的集成测试。

## 决策

### 1. 交付

- src/lib/tempfile.rs：对应 create_template_filename / mkstemp 语义。TMPDIR（必须是目录）优先，否则 /tmp；文件名 wdiff.XXXXXX；Unix 权限 0600；TempPath 在 Drop 时删除，AnonymousFile 创建后立即 unlink。随机名来自时间、pid 与原子计数器，不引入 rand。
- src/bin/wdiff.rs：
  - 选项集、长选项、getopt_long 行为复用 cli；
  - 词拆分：每词一行写入命名临时文件，作为 diff 的操作数；stdin 先转存匿名临时文件；
  - diff 子进程复用 pipe 模块；exec 失败文案为 "failed to execute diff: <err>"；退出码 0/1 视为正常，其他退出码直接 exit 2，子进程被信号杀死时打印 "input program killed by signal N"；
  - normal diff 指令解码（a/d/c、四个数字、错误恢复）与 reformat_diff_output 的 resync/copy/skip/分隔线逻辑逐条移植；
  - 强调：默认标记、用户 -w/-x/-y/-z、-p overstrike、-l less 空白叠印（删除侧 \_ 叠印、插入侧自叠印）、-t 使用 ADR-0003 的 ANSI 映射；抑制逻辑与 copy_mode 生命周期与 C 一致；
  - pager：-a 且 stdout 是终端时取 WDIFF_PAGER/PAGER，LESS 默认 "-X -R"，写管道并在结束时 wait；
  - 统计：复用 stats 模块；退出码 1 由四类计数判定。
- src/bin/wdiff2.rs：参数簇合并（-W123）、选项映射（-K 映射 t、-t 映射 z、-w/-x/-y/-z 映射 -Y/-Z/-Q/-R）、Launching 消息、execvp 语义的 exec，缺少/多余文件参数与未知选项的文案。
- locales/en 增加 wdiff 与 wdiff2 的 usage/错误文案，并有测试保证载荷与英文兜底逐字节一致。
- 测试：tests/wdiff.rs（7 项：AT 输出格式 10 个检查、-d、坏 diff、缺 diff、非 tty pager、-t ANSI/TERM、英文目录一致性）；tests/wdiff2.rs（7 项：参数转发、簇、带参选项、全映射、quiet、help/version、缺参、英文目录一致性）。

### 2. 对拍方法

- 仓库外临时目录 out-of-tree 构建上游 wdiff/wdiff2 作为 oracle（不提交产物，上游目录保持只读）。
- wdiff：17 个选项组合（默认、-1/-2/-3/-12/-13/-23/-123、-123s、-p、-l、-i、-n、-w/-x/-y/-z、-t 除外）以及 CLI、stdin 左右侧、缺文件/多文件/不存在文件、--、--help/--version/-C、bad diff 与 -d 均逐字节一致（stdout/stderr/退出码）。
- wdiff2：用测试 PATH 中的假 mdiff 捕获 argv，12 个用例（默认、簇、长选项、带参选项、-q、全映射、--help、--version、-C、缺参、多参、未知选项）与 oracle 一致。

### 3. 已知偏差与限制

1. **信号处理（无 libc，已获批准）**：Rust std 无法注册信号处理器。SIGPIPE 通过写错误 BrokenPipe 置 interrupted 并退出 2；SIGINT/SIGTERM 使用进程默认行为（退出码 130/143），C 版为清理后 exit 2。Unix 下临时文件已 unlink，不会泄漏。用户已于 2026-12-13 书面批准该偏差（会话消息："信号偏差就这样"），按 04 §4 记录在案。
2. **stdin 临时文件**：Rust 无法把 stdin 转为可 seek 的文件，因此总是复制到匿名临时文件；C 仅对不可 seek 输入复制。输出不可观察，仅临时文件数量不同。
3. **pager 正向路径**：依赖 screen/tty，未自动化；已覆盖 -a 在非终端下不启动 pager 的否定路径。上游对应用例本身带 AT_SKIP_IF。
4. **-t**：按 ADR-0003 固定 ANSI，不查询 termcap；本地 oracle 构建无 termcap，因此 -t 与 oracle 不逐字节对比，而由 tests/wdiff.rs 显式断言 ANSI 序列与 TERM 缺失错误。
5. **错误消息的 errno 文本**：std 的 io::Error 显示在末尾带 " (os error N)"，实现去掉该后缀，使 "No such file or directory" 与 strerror 一致；非英文 locale 的 strerror 文本可能不同（C 版依赖 glibc strerror）。

## 备选方案

- 引入 libc 注册信号处理器：违反 02 白名单，需用户批准；未采用。
- 用临时文件名代替匿名 unlink：会留下可见文件，且与 C 的 unlink 语义不同；未采用。
- 手工构造 wdiff golden 而不构建 oracle：容易漏掉状态机与溢出路径；未采用。

## 影响

- P2 判据满足：tests/wdiff.rs 与 tests/wdiff2.rs 全绿。
- 单元测试 74，集成测试 17（locales 1、unify 2、wdiff 7、wdiff2 7）。
- 下一步 P3：mdiff（校验和、聚类、合并、输出）。wdiff2 的端到端输出将在 P3 后由真实 mdiff 接管。

验收（2026-12-13）：cargo build --release、cargo test（74 单元 + 17 集成）、cargo fmt --check、cargo clippy --all-targets -- -D warnings 全部通过。
