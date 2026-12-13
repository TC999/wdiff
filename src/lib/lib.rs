//! GNU wdiff 的 Rust 重写：四个程序共享的实现库。
//!
//! 布局对应 `docs/ai-rules/01-scope-and-layout.md`：
//! `cli`（getopt_long 兼容解析）、`i18n`（手写 .ftl 加载器）、
//! `pipe`（diff/pager 子进程）、`emphasis`（强调与终端模式）、
//! `stats`（词数统计）。上游 C 源码位于 `upstream/wdiff-1.2.3/`，
//! 仅作只读参考，运行时不得依赖该路径。

pub mod cli;
pub mod emphasis;
pub mod i18n;
pub mod mdiff;
pub mod pipe;
pub mod stats;
pub mod tempfile;

/// 上游包名，对应 C 源码中的 `PACKAGE`。
pub const PACKAGE: &str = "wdiff";

/// 上游版本号，对应 C 源码中的 `VERSION`（`upstream/wdiff-1.2.3/.tarball-version`）。
pub const UPSTREAM_VERSION: &str = "1.2.3";
