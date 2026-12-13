# 03 — i18n：Fluent `.ftl` + 手写加载器 + 外置文件

## 0. 决策（取代 gettext）

| 维度 | 决策 |
|---|---|
| 消息格式 | **Fluent `.ftl`**（替代 `po/*.po` 的 gettext 格式） |
| 加载逻辑 | **手写最小解析器/加载器**，不引入任何 Fluent 生态 crate |
| 存放位置 | **翻译文件外置**（安装目录/项目 `locales/`），运行时从磁盘加载 |
| 英文兜底 | 英文原文保留为代码内常量（等价原 gettext `msgid`），无翻译文件时行为与 C 版一致 |
| 禁止 | 禁止 `include_str!`/`include_dir!`/`rust-embed`/`build.rs` 把 `.ftl` 打进二进制 |

设计目标：保持与 gettext 相同的"英文为源、翻译可替换、缺翻译回退英文"语义，同时满足"外置 + 零第三方解析器"的约束。

## 1. 文件组织

- 每个语言一个文件：`locales/<lang>/wdiff.ftl`；单文件覆盖全部四个程序的消息（镜像上游单一 `po/wdiff.pot` 域）。
- `<lang>` 命名沿用上游 po 文件名：`zh_CN`、`zh_TW`、`pt_BR`、`fr`、`de`、`es` 等；带 `@` 的变体（如 `en@boldquot`）不迁移。
- 最低交付集合：`en`（测试/覆盖用）、`zh_CN`、`fr`；其余语言按 po 分批迁移。
- `locales/` 属于重写项目的分发资产，**不在本只读仓库内**。

## 2. 加载器必须支持的 `.ftl` 最小语法

1. **注释**：`#` 开头的整行忽略。
2. **消息**：`key = value`；`key` 允许 `[A-Za-z0-9_.-]+`（含点号，与 §4.1 的命名一致）；值可同行或缩进续行；同行值只去掉 `=` 后的一个分隔空格，其余前导空白属于消息值；未闭合的 `{`（如多行 select）允许顶格续行，包括顶格的结束 `}`（见 [ADR 0004](decisions/0004-p0-baseline-acceptance.md)）。
3. **变量插值**：`{$name}`；参数为字符串或整数；替换为文本。
4. **选择/复数**：`{ $count ->\n  [one] 单数分支\n *[other] 复数分支\n}`。
   - 至少支持 `[one]` 与 `*[other]`；可识别 `[zero]/[few]/[many]` 但可回退 `other`。
   - 中文、日文等无复数区分的语言只写 `*[other]`。
5. **转义**：`\\`、`\{`、`\}`、`\"`。

**不支持（遇到时整条消息回退英文并 stderr 警告一次，不得 panic）：**

- term（`-term`）、attribute（`.attr`）、消息引用、内联函数、多行选择嵌套。
- 具体取舍见 [ADR 0001](decisions/0001-ftl-syntax-subset.md)；扩展支持范围须走新 ADR。

## 3. 加载器规范（MUST）

### 3.1 API（Rust 示意，位于 `src/lib/i18n`）

```rust
pub struct Catalog { /* lang -> key -> template */ }

impl Catalog {
    /// 启动时调用一次；失败时静默回退英文（仅 stderr 警告一次）。
    pub fn load(program: &str) -> Catalog;
    /// 单数/普通消息：先查当前语言，逐级回退，最后英文常量。
    pub fn t(&self, key: &str, args: &[(&str, Arg)]) -> String;
    /// 复数消息：template 内用 {$count -> ...} 选择分支。
    pub fn tn(&self, key: &str, count: u64, args: &[(&str, Arg)]) -> String;
}
```

### 3.2 语言解析顺序（与 gettext 对齐）

1. `LANGUAGE`（冒号分隔的列表，逐项尝试）；
2. `LC_ALL`；
3. `LC_MESSAGES`；
4. `LANG`；
5. `C`/`POSIX` → 不翻译；
6. 均未设置 → 不翻译（英文）。

规范化：`zh_CN.UTF-8@mod` → 去 charset/modifier → `zh_CN`；回退链 `zh_CN` → `zh` → 英文。

### 3.3 文件查找顺序（MUST 文档化并测试）

1. `$WDIFF_LOCALEDIR/<lang>/wdiff.ftl`（环境变量覆盖；测试/CI 用）；
2. 可执行文件同目录 `locale/<lang>/wdiff.ftl`（便携/Windows 安装场景）；
3. 编译期 `LOCALEDIR/<lang>/wdiff.ftl`（Unix：`$prefix/share/locale`，与原 gettext 安装路径一致）；
4. 内置英文常量。

### 3.5 安装布局与分发

- `tools/install.sh` 按 `PREFIX`（默认 `/usr/local`）、`DESTDIR`、`PROFILE`（默认 `release`）安装：
  - `<prefix>/bin/{wdiff,wdiff2,unify,mdiff}`（0755）；
  - `<prefix>/share/locale/<lang>/wdiff.ftl`（0644，与 gettext `LOCALEDIR` 一致）。
- 编译期 `LOCALEDIR` 由构建时的 `WDIFF_LOCALEDIR` 指定（`option_env!`），运行时同名变量优先覆盖。
- 验收：`tests/install.rs` 覆盖安装布局与运行时覆盖；编译期路径按 ADR-0009 的手工步骤验证。

### 3.4 错误与回退

- 文件不存在、语法错误、key 缺失：**stderr 警告一次**（`--verbose` 下打印细节），随后回退英文。
- i18n 失败**不得**导致程序退出、不得改变输出位置（stdout/stderr）、不得改变退出码。
- 同一进程内警告去重（按文件/key）。

## 4. 消息 key 与迁移

### 4.1 key 命名

- 规则：`<prog>.<area>.<slug>`，全小写 kebab-case。
  - `prog ∈ {common, wdiff, mdiff, unify, wdiff2}`
  - `area ∈ {usage, error, stats, label, prompt, ...}`
- 示例：`wdiff.error.no-suitable-temp-dir`、`wdiff.stats.common`、`mdiff.usage.title`、`unify.error.malformed`。
- 一个 key 只对应一条文案；不同文案不得复用同一个 key。

### 4.2 迁移流程（在重写项目 `tools/` 中执行，不写入本只读仓库）

1. 从 `po/wdiff.pot` 提取全部 `msgid`，并对照 `src/*.c` 中 `_()`/`ngettext()` 调用点，确认无遗漏；
2. 为每个 `msgid` 分配稳定 key（建 key 映射表并保存于 ADR/工具输出），生成 `locales/<lang>/wdiff.ftl`；
3. 程序实现后逐条与英文原文对照，并通过 golden 对拍确保文案逐字一致（含标点、空格、换行）；
4. `ngettext(singular, plural, n)` → 单个 key 的 `{ $count -> [one] … *[other] … }`；中文/日文只保留 `*[other]`。

### 4.3 占位符

- C 的 `%s`/`%d`/`%c`/`%.0f` → 类型化 `{$name}`。
- 数字格式须与 C 的 `printf` 对齐：整数按十进制输出；浮点格式（如 `%.0f%%` 的百分比）由调用侧预格式化为字符串后作为参数传入，加载器不做浮点格式化（见 [ADR 0001](decisions/0001-ftl-syntax-subset.md)）。
- 参数顺序无关；禁止在翻译中改变参数语义或增删参数。

## 5. 测试规范

- `locales/` 至少提供 `en`、`zh_CN`、`fr` 测试夹具；测试以 `WDIFF_LOCALEDIR=locales` 运行。
- 必测用例：语言链逐级回退、缺 key 警告一次、`[one]/[other]` 选择、变量插值、语法错误回退英文、`C`/`POSIX` 不翻译、文件查找顺序（环境变量优先于安装目录）。
- 不得依赖系统已安装语言包；所有语言文件来自项目内 `locales/`。

## 6. 禁止事项（重复强调）

- 禁止 `fluent-bundle`/`fluent-syntax`/`unic-langid` 等任何 Fluent 生态 crate。
- 禁止 `include_str!`/`include_dir!`/`rust-embed`/`build.rs` 内嵌 `.ftl`。
- 禁止把翻译文本硬编码进 `src/` 的非兜底位置。
- 禁止运行时执行翻译模板中的任意代码（模板只做变量替换与分支选择）。
