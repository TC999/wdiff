# 01 — 范围、仓库布局与只读边界

## 1. 本仓库的角色

本目录（未来位于 `<rewrite-root>/upstream/wdiff-1.2.3/`）是**只读参考基线**：

| 内容 | 位置 | 用途 |
|---|---|---|
| 前端管线 | `src/wdiff.c`、`src/pipes.c` | 词拆分、diff 子进程、指令解码、输出重排 |
| 聚类引擎 | `src/mdiff.c` | 校验和、聚类、合并、强调输出 |
| 格式转换 | `src/unify.c` | unified ↔ context diff |
| trampolin | `src/wdiff2.c` | 参数收集后 exec mdiff |
| 行为基线 | `tests/wdiff.at`、`tests/cluster.at`、`tests/testsuite.at` | 验收用例 |
| 构建事实 | `configure.ac`、`src/Makefile.am`、`Makefile.am` | 二进制、链接与安装路径语义 |
| 翻译事实 | `po/wdiff.pot`、`po/<lang>.po` | ftl 迁移输入 |

阅读源码时优先按"行为问题"检索：函数签名、`longopts`/`long_options`、`usage()`、`AT_CHECK`。

## 2. 重写项目推荐布局

```
<rewrite-root>/
├── Cargo.toml
├── src/
│   ├── bin/wdiff.rs
│   ├── bin/mdiff.rs
│   ├── bin/unify.rs
│   ├── bin/wdiff2.rs
│   └── lib/                # 共享：cli 解析、i18n 加载器、强调输出、子进程、统计
├── locales/                # 外置 .ftl：locales/<lang>/wdiff.ftl
├── tests/                  # 集成测试 + golden + 夹具（不依赖上游目录内容）
├── docs/                   # 重写项目文档
└── upstream/wdiff-1.2.3/   # 本仓库（只读）
```

实现代码不得在运行时依赖 `upstream/` 路径；上游目录只在开发与测试对照时被引用。

## 3. 可写 / 只读清单

| 区域 | 权限 |
|---|---|
| 本目录 `AGENTS.md` | **可写**（仅维护规范本身） |
| 本目录 `docs/ai-rules/**`（含 `decisions/`） | **可写** |
| 本目录其余全部（`src/`、`lib/`、`tests/`、`po/`、`doc/`、`man/`、`configure.ac` 等） | **只读** |
| `<rewrite-root>/src/**`、`tests/**`、`locales/**`、`Cargo.toml`、`docs/**` | 可写（实现区） |

## 4. 会话边界

- **规范撰写/修订会话**：只允许产生 Markdown 文档；不得生成 `.rs`、`.toml`、脚本或二进制文件。
- **实现会话**：不得顺带修改本目录的上游文件；发现上游文件存在问题或有可疑行为时，只记录 ADR 或向用户报告，不得"顺手修掉"。
- **混合会话**：文档修订与代码实现必须拆成不同提交，不得混在同一 diff 中。

## 5. 路径与可移植性

- 本仓库内的引用一律使用相对路径（如 `src/wdiff.c`、`tests/wdiff.at`），不得写入绝对路径、盘符或个人目录。
- 本仓库被复制为子目录后，文档中的相对路径仍应相对本目录生效。
- 重写项目引用本目录时使用项目根相对路径（如 `upstream/wdiff-1.2.3/src/wdiff.c`），不得使用 `../` 跨出项目根。

## 6. 上游文件读取异常的处理

- 行为疑问以 C 源码为准；若源码不可读（编码/换行损坏、文件缺失），在 ADR 中记录并标注不确定性，**不得臆测语义**。
- 无法确认的行为，优先构造最小输入并对照 `tests/*.at` 或本地构建的 C 版验证（若环境允许 `./configure && make`，仅限临时构建，不提交产物）。
