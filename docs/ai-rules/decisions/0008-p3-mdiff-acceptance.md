# 0008 P3 mdiff 移植验收

- 状态：Accepted
- 日期：2026-12-14
- 关联：ADR-0007、ADR-0002、ADR-0003、04-parity-and-testing.md、05-workflow-and-style.md

## 背景

P3 的目标是移植 mdiff：读入多个文件、计算词或行的校验和、把相同校验和聚成簇、合并相邻簇、按多种格式输出差异与相似性，并让 wdiff2 的端到端调用真正工作。ADR-0007 将工作拆为 P3.1–P3.5 五步；本 ADR 记录交付物、验收证据与已知偏差。

## 决策

### 1. 交付

- 库（src/lib/mdiff.rs、src/lib/mdiff/input.rs、src/lib/mdiff/output.rs）：
  - 输入模型与校验和：Item/ItemType、study_bytes、按字节的 checksum（ASCII isspace 含竖制表符）。
  - 聚类：identical_size、item_distance、compare_checksum_runs、prepare_clusters、real_member_size、prepare_indirects。
  - 合并：active_elsewhere、prepare_mergings（去除重叠、按到达成本选择、cross/group 标记）。
  - 输入：read_input（文件/stdin/目录/重复 stdin）、nick_names、study_all_inputs（sentinel 布局与区间）。
  - 输出：Emphasis、OutputState、output_characters、initialize_strings、start_of_emphasis/end_of_emphasis、make_margin、InputBuffer、skip_*/copy_*、relist_annotated_files、relist_merged_lines、relist_merged_words。
- 二进制（src/bin/mdiff.rs）：约 60 项长选项与 OPTION_STRING、usage/--version、UNIMPLEMENTED 提示、-1/-2/-3/-Q/-R/-Y/-Z、-J/--tolerance、-k/-o/-z/-K、pager（-l/-A）、输入错误、退出码、-v 统计（Reading/Read summary/Work summary）。

### 2. 测试与对拍

- 单元测试 125 个（mdiff 相关约 30）。
- 集成测试：tests/mdiff.rs 9 个；tests/mdiff_golden.rs 6 个 golden 用例（help、version、annotated、annotated-words、missing-file、invalid-option）。
- wdiff2：tests/wdiff2.rs 11 个，其中 7 个假 mdiff 参数转发、4 个真实 mdiff 端到端（输出、-1 转发、退出码传播、-q）。
- oracle 随机对拍：prepare_mergings 950 样例；relist_merged_words 950；relist_merged_lines 600；relist_annotated_files 600；CLI 570。除已登记偏差外 stdout/stderr/退出码一致。
- 上游 tests/cluster.at 无实际用例（末尾 "Tests not ready" 与 exit 77），因此 P3 判据以本地 oracle golden 与随机对拍替代；该事实已在 ADR-0007 记录。

### 3. 已知偏差

1. Filler 边距：nick_name 长度为 1 时 C 输出未初始化栈字节；Rust 输出空串。
2. 文件末尾无换行：C 越界读取并可能触发 assert；Rust 在行尾停止。
3. -z/-K：按 ADR-0003 输出固定 ANSI，不查询 termcap；与 C 依赖终端数据库的输出不同。
4. -0 调试明细：后续轮次已实现（items/inputs/clusters/members/mergings 与 CHOOSING/Cost/CHOICE），并用 oracle 的 -0 输出完成 230 个随机样例对拍。
5. -I/-O 正则：P3.4 已实现（-I 行首匹配并跳过；-O 编译校验但不使用）；错误文本采用 regex crate 的格式（ADR-0002 边界）。
6. -l 与 -G 组合时 C 为每文件启动一次 pr（带 -h 文件名），Rust 只启动一次 pr。
7. 上游缺陷照搬：long --show-links 映射到短选项 'R'（不生效）、long --word-mode 要求参数。
8. mdiff 的 i18n：P4 已接入 .ftl，en、zh_CN、fr 均覆盖全部 mdiff 键；io::Error 的 strerror 文本仍为英文。
9. 信号与 pager 偏差沿用 ADR-0006。

## 备选方案

- 仅依赖 tests/cluster.at：该文件无实际检查，否决。
- 复制 Filler 未初始化字节：行为不可确定，否决。
- 一次性移植全部 4420 行：耦合过紧、无法可靠对拍，否决（见 ADR-0007）。

## 影响

- P3 判据满足：单元测试、集成测试、golden 与真实 mdiff 的 wdiff2 端到端全绿。
- 验收（2026-12-14）：cargo build --release、cargo test、cargo fmt --check、cargo clippy --all-targets -- -D warnings 全部通过。
- P4 已开始：mdiff 文案接入 .ftl（locales/en 与 zh_CN），新增 tests/mdiff_locales.rs 4 个用例（中文帮助、错误、统计与英文回退）。
- 下一步 P4：locales 分发、安装路径、手册与打包验证；补齐 fr 的 mdiff 翻译、-0 调试输出、-I/-O 正则与 pager 的 -G 分支。
