# 05 — 工作流程、代码风格与文档维护

## 1. 分阶段计划（MUST 顺序）

| 阶段 | 内容 | 完成判据 |
|---|---|---|
| P0 | Cargo 骨架；`common/`（cli、i18n、pipe、emphasis、stats）；测试工具与 golden 提取 | `cargo test` 可运行；无程序功能 |
| P1 | `unify`（状态机最简单，先打通流程与验收链路） | `tests/it/unify_*` 全绿 |
| P2 | `wdiff` + `wdiff2`（管线、diff 子进程、输出） | `tests/it/wdiff_*`、`wdiff2_*` 全绿 |
| P3 | `mdiff`（校验和、聚类、合并、输出） | `tests/it/mdiff_*` 与 `cluster.at` 全绿 |
| P4 | locales 分发、安装路径、手册、打包验证 | 安装后以 `LOCALEDIR`/`WDIFF_LOCALEDIR` 两种方式运行通过 |

规则：

- 不得跳阶段；不得在同一会话同时推进两个程序。
- P1 前必须完成 P0 测试夹具；P3 前 P2 测试必须全绿。
- 每阶段结束在 ADR 中记录验收结果（日期、用例数、已知偏差）。

## 2. 任务粒度与执行

- 一次会话一个原子目标：一个函数、一个选项、一条测试或一份文档；不夹带顺手重构。
- 动手前：读对应 C 源码 + 对应 `*.at` 用例 + 本规范；先明确验收输出，再写实现。
- 不猜测行为：疑问回源码；必要时本地构建 C 版（`./configure && make`，仅临时使用，不提交产物）做对拍。

## 3. 提交规范

- 提交信息：`<prog>: <what>`，示例：`wdiff: port word splitting pipeline`、`i18n: hand-written ftl loader`、`docs: add ADR-0003 regex waiver`。
- 一次提交一个逻辑单元；不提交生成物、临时文件、`target/`、本地配置。
- 不修改上游文件；不改写 git 历史。

## 4. 代码风格

- `cargo fmt` 默认风格；共享模块按 `src/lib/{cli, i18n, pipe, emphasis, stats}` 划分。
- 错误处理：`Result<T, AppError>` + 统一映射退出码 2；用户输入错误输出到 stderr（格式与 C 版一致）。
- 禁止用 `unwrap()/expect()` 处理用户输入与 I/O；内部不变式用 `debug_assert!` 或显式错误。
- 输出使用字节流（`stdout().lock()` + `Write`），不得用 `println!` 以免换行转换；Windows 下保持一致。
- 临时文件：RAII 封装 + Drop 清理 + 权限 0600。
- 子进程：统一 `common/pipe`；读写完成后 `wait()` 回收；stderr 直通（pager 除外）。
- `unsafe`：禁止。平台差异经 `cfg(unix)/cfg(windows)` 封装在 `common/`，不散落。
- 注释：公共函数写 `///`；与 C 函数对应关系注明（如 `// 对应 src/wdiff.c:decode_directive_line`）。

## 5. 文档与 ADR

- ADR 目录：`docs/ai-rules/decisions/`；命名 `NNNN-<slug>.md`；模板：

  ```markdown
  # NNNN <标题>
  - 状态：Proposed | Accepted | Superseded
  - 日期：YYYY-MM-DD

  ## 背景
  ## 决策
  ## 备选方案
  ## 影响（测试 / 依赖 / 行为偏差）
  ```

- 必须写 ADR 的情形：新增依赖、`.ftl` 子集取舍、termcap→ANSI 映射、平台差异、与上游的行为偏差、阶段验收记录。
- 本规范自身修订：修改后检查与其他细则的一致性，更新 `README` 索引与日期。

## 6. 禁止事项（汇总）

- 禁止修改本子目录的上游文件与测试。
- 禁止白名单外依赖；禁止把翻译/资源内嵌进二进制。
- 禁止用 Unicode 空白语义替代字节语义。
- 禁止静默行为偏差、静默跳过测试、注释掉失败用例、伪造通过。
- 禁止在文档中写绝对路径。
- 禁止未经 ADR 的"优化"改变输出或退出码。
