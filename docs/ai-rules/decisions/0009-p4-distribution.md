# 0009 P4 分发与安装布局

- 状态：Accepted
- 日期：2026-12-14
- 关联：03-i18n-ftl.md、05-workflow-and-style.md、ADR-0001、ADR-0008

## 背景

P4 要求 locales 分发、安装路径、手册与打包验证，验收判据是"安装后以 LOCALEDIR/WDIFF_LOCALEDIR 两种方式运行通过"。此前项目只有 `locales/` 夹具与运行时查找逻辑，没有安装脚本，也没有验证安装后的目录布局。

## 决策

1. **安装布局**（与 gettext 的 LOCALEDIR 一致）：
   - `<prefix>/bin/{wdiff,wdiff2,unify,mdiff}`，权限 0755；
   - `<prefix>/share/locale/<lang>/wdiff.ftl`，权限 0644。
2. **安装脚本** `tools/install.sh`：`PREFIX`（默认 `/usr/local`）、`DESTDIR`、`PROFILE`（默认 `release`）；不依赖安装期构建，缺失二进制时提示先构建。
3. **编译期 LOCALEDIR**：构建时环境变量 `WDIFF_LOCALEDIR` 经 `option_env!` 固化，不引入 build.rs。
4. **查找顺序**沿用 03 §3.3：运行时 `WDIFF_LOCALEDIR` > 可执行文件旁 `locale/` > 编译期 `LOCALEDIR` > 英文常量。
5. **测试**：`tests/install.rs` 覆盖安装布局、`DESTDIR` 与运行时覆盖；编译期路径以独立 `CARGO_TARGET_DIR` 手工验证（步骤见下）。
6. 手册页与 tar/deb 打包不在本 ADR，留待 P4 后续。

## 备选方案

- 依赖 `cargo install` 自定义数据目录：Cargo 不支持随二进制安装数据文件，否决。
- 用 build.rs 生成路径：无必要且增加构建复杂度，`option_env!` 已足够。

## 影响

- 安装后两种加载方式均已验证：
  - 运行时覆盖：`WDIFF_LOCALEDIR=<prefix>/share/locale LANGUAGE=zh_CN mdiff --help` 输出中文；
  - 编译期路径：`CARGO_TARGET_DIR=<tmp> WDIFF_LOCALEDIR=<tmp>/usr/share/locale cargo build --release --bin mdiff`，安装后不带环境变量运行，中文帮助正常；`LC_ALL=C` 时回退英文。
- `fr` 的 mdiff 键已从 upstream `po/fr.po` 提取（usage 与错误）并补充统计翻译；`tests/mdiff_locales.rs` 覆盖中文、法文与英文回退。
- 下一步：手册页（man）、打包（tar 归档）与安装后 smoke 测试。
