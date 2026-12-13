# 0010 P4 手册与打包

- 状态：Accepted
- 日期：2026-12-14
- 关联：05-workflow-and-style.md、04-parity-and-testing.md、ADR-0009

## 背景

P4 要求手册与打包验证。上游 `man/*.1` 由 help2man 从 C 版程序生成（wdiff、wdiff2、unify、mdiff 各一份），项目此前没有任何 man 页面，也没有发行归档。

## 决策

1. **手册**：把上游 `man/{wdiff,wdiff2,unify,mdiff}.1` 原样复制到本项目的 `man/`。内容与只读参考一致，来源在上游目录中记录；许可证同为 GPL-3.0-or-later。
2. **安装**：`tools/install.sh` 增加 `<prefix>/share/man/man1/*.1`（0644）；`tests/install.rs` 断言四份 man 页面存在。
3. **打包**：新增 `tools/package.sh`，生成 `<DIST>/wdiff-<version>.tar.gz`，内容为
   - `bin/{wdiff,wdiff2,unify,mdiff}`（0755）；
   - `share/man/man1/*.1`；
   - `share/locale/<lang>/wdiff.ftl`；
   - `LICENSE`。
4. **验证**：新增 `tests/package.rs`，构建归档、`tar -xzf` 解包，检查布局并运行解包后的 `mdiff --version` 与 `WDIFF_LOCALEDIR` 中文帮助。

## 备选方案

- 用 help2man 在打包时重新生成 man：依赖外部工具与运行时输出，否决。
- 只提供 tar 而不验证：无法满足“打包验证”，否决。

## 影响

- P4 的手册与分发判据补齐：安装脚本、tar 归档与解包运行均有测试覆盖。
- 剩余 P4 可选项：从 `po/` 提取其他语言的 mdiff 翻译、`-0` 调试输出、`-I/-O` 正则、pager 的 `-G` 分支。
