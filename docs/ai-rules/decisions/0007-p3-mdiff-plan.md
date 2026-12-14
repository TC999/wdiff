# 0007 P3 mdiff 实施计划

- 状态：Accepted
- 日期：2026-12-13
- 关联：AGENTS.md 阶段顺序、02-tech-stack.md、ADR-0002、ADR-0003、ADR-0006

## 背景

P3 的目标是移植 mdiff：读入多个文件、计算词或行的校验和、把相同校验和聚成簇、合并相邻簇、按多种格式输出差异与相似性，并让 wdiff2 的端到端调用真正工作。

侦察结论：

- upstream/wdiff-1.2.3/src/mdiff.c 共 4420 行；主要函数包括 alloc_and_compile_regex、item_type、new_item、new_sentinel、identical_size、item_distance、swallow_input、new_input、open_input、close_input、input_line、cluster 相关函数、merge 相关函数，以及 relist_annotated_files、relist_merged_lines、relist_merged_words、usage、main。
- 选项串为 "0123ABC::D:F:GHI:J:KL:NO:PQ:RS:TU::VWX:Y:Z:abc::dehijklmnopqrs:tu::vw:xyz"；长选项表在 128–186 行，约 60 项，包含 optional_argument（-c、-u、-S、-Z、-a）与 flag 型长选项（--help/--version）。
- usage 在 3759–4005 行；其中大量段落被 /*** ... ***/ 注释，实际输出的段落为：标题与 Usage、Operation modes、Formatting output、Debugging（DEBUGGING=1）、Word mode options，最后是 "With no FILE..." 与 Report bugs。
- 上游 tests/cluster.at 没有实际用例（末尾为 "Tests not ready" 与 exit 77）。因此 P3 判据中的 cluster.at 全绿等价于"无实际检查"；mdiff 的行为基线必须用本地构建的 C 版 oracle 自建 golden。
- 仓库外的临时 out-of-tree 构建已能产出 mdiff（正则使用系统 POSIX regex，termcap 缺失由 ADR-0003 的 ANSI 映射替代 -z）。
- mdiff 的退出码为 0/1/2（EXIT_SUCCESS/EXIT_DIFFERENCE/EXIT_ERROR）；多个选项在 C 中本身就是 UNIMPLEMENTED（打印 "ignoring option ... (not implemented)" 后继续），移植时须逐项保留。

## 决策

P3 分五步实施，每步独立提交、独立验收，不跳步：

1. **P3.1 输入层与校验和**
   - 实现 ITEM/WORD/INPUT 的数据模型、open_input/close_input/input_line、swallow_input、校验和计算。
   - 校验和按字节：checksum = (checksum << 5) + (checksum >> 27) + byte；位宽与掩码以 C 源码为准。
   - 验收：单元测试覆盖校验和、空文件、目录/缺失文件错误、单文件与 stdin；与 oracle 的 -v 统计输出对拍（若 -v 可独立观察）。

2. **P3.2 聚类**
   - 实现 identical_size、item_distance、簇的建立与合并，处理 -J 最小尺寸、-j 分隔符、-O/-I 正则、-i/-b/-w 空白与大小写选项。
   - 验收：构造多文件小样例，与 oracle 的聚类结果对拍（通过 relist 输出或 -0 调试输出）。

3. **P3.3 输出与强调**
   - 实现 relist_annotated_files、relist_merged_lines、relist_merged_words 及三种输出形态（默认 annotation、行模式、词模式 -W），-1/-2/-3、-A/-k/-m/-o/-z、-T/-V/-t/-l。
   - 验收：与 oracle 对拍 stdout/stderr/退出码；词模式与 wdiff 的强调逻辑复用 emphasis 模块。

4. **P3.4 高级选项**
   - -L 标签、-S 字符串、-G relist-files、-R/-s/-J 等；确认 C 中 UNIMPLEMENTED 的选项逐字保留其提示。
   - regex 使用 ADR-0002 的 regex crate；语法差异在 ADR-0002 边界内，测试显式断言。

5. **P3.5 验收与 wdiff2 端到端**
   - 新增 tests/mdiff_*.rs 与自建 golden；cluster.at 无实际用例，在 ADR 中记录。
   - wdiff2 的集成测试从假 mdiff 切换为真实 mdiff 端到端；保留参数转发测试。
   - 记录 P3 验收 ADR（0008），更新 README 索引。

### P3.2b 聚类主体：已确认的算法轮廓

下一轮实现 prepare_clusters / prepare_indirects / prepare_mergings 时按以下边界逐行核对 C 源码：

1. **排序**：indirect_item_array 收集所有 NORMAL/DELIMS 的 item 索引，用 compare_for_checksum_runs 排序（已实现该比较器）。
2. **公共大小**：以每个 cluster_set 起点，用 identical_size 逐对计算相邻成员的公共长度，写入 size_array；小于 minimum_size（-J）的成员截断该 set。
3. **按长度分层**：对每个 set，从当前最大 cluster_size 向下递减，把"相邻且公共长度 >= cluster_size"的成员归为一个 cluster；用 item_distance 检测成员是否为另一成员的子集，若是则缩短 size_array 中的长度并重新分组。
4. **成员顺序**：用 sorter_array + compare_for_positions 对同簇成员排序，再通过 new_cluster/new_member 写入 cluster_array/member_array。
5. **indirects**：prepare_indirects 为每个 member 建立跨文件的间接索引（member_array 的间接排列），供合并与输出遍历。
6. **mergings**：prepare_mergings 按 group/cross 合并成员，处理重叠（active_elsewhere）与相同起点，生成 merging_array，供 relist_* 输出。
7. 上述每步都受 debugging（-0）输出约束；实现后用 oracle 的 -0 cluster/member/merging 明细逐项对拍。

### P3.2 实施结果

- 已实现（按提交顺序）：compare_checksum_runs、identical_size、item_distance、prepare_clusters、real_member_size、prepare_indirects、active_elsewhere、prepare_mergings。
- prepare_mergings 返回 Mergings { mergings, indirects, overlaps }：去重叠后的间接成员顺序、merging 序列（group/cross/input/member）与重叠计数；对应 C 的 merging_array 与压缩后的 indirect_array。输入文件以 InputRange（first_item/item_limit）表示，对应 C 的 struct input 中与合并相关的字段。
- 对拍：以 out-of-tree 构建的 C 版 mdiff 的 -0 merging 明细（"<组号>" 与 "[成员]X/-/+" 行）为基线；另用临时工具（打印 Rust 侧 merging 序列的临时二进制与随机样例驱动脚本，均不提交）对 800 个随机行/词模式样例逐项比较 member_number、cross_flag、input_number、group_flag，全部一致。随机样例中出现 155 个 cross 与 182 个重叠，覆盖这两条路径。
- 单元测试新增 4 个（3 个 oracle 转录样例——普通组、交叉成员、重叠裁剪——加 active_elsewhere），当前单元测试 94 个。

### P3.3 进展（输出基础设施）

- 新增 `src/lib/mdiff/output.rs`：Emphasis、MarginMode、InputEmphasis、OutputOptions、OutputState、output_characters（overstrike、TAB 展开、强调栈与列计数）、initialize_strings、start_of_emphasis/end_of_emphasis、make_margin，以及 InputBuffer（memory_copy 读取路径）与 skip/copy_* 系列。对应 mdiff.c 2321–2660、2661–2716、2812–3062。
- 终端强调按 ADR-0003 使用固定 ANSI 序列；find_termcap 为假时使用 `[-`/`-]` 与 `{+`/`+}`，overstrike 为真时不设置用户字符串。termcap 模式下输出 ANSI，与 C 版（依赖终端数据库）不逐字节对拍，由单元测试显式断言。
- 修正 mdiff 的 ASCII 空白判断：`is_space` 改用 C `isspace` 的六个字符（含竖制表符 0x0b），此前使用 `u8::is_ascii_whitespace` 缺少 0x0b。已用 oracle 的 `-0 -W` 验证含竖制表符的行拆成 2 个 item。
- 尚未实现：launch_output_program/complete_output_program（pager，依赖 pipe 模块）、input_character_helper 中的 ignore_regexps（-O/-I，待 P3.4 引入 regex）、以及 relist_* 本身。
- 测试：output 模块 14 个单元测试，单元测试总数 109。
- relist_merged_words 已实现：按 merging 组输出差异与成员描述，处理 listing_allowed（-1/-2/-3）、分隔线、末尾剩余内容与 -v 统计；对应 mdiff.c 3537–3754。
- 对拍：用 out-of-tree C 版 mdiff（-W 加随机的 -1/-2/-3/-v 组合）对 950 个随机两文件样例逐字节比较 stdout 与退出码；除 Filler 边距的未初始化字节外全部一致。
- 新增已登记偏差（均源于 C 版未定义行为或断言，等待用户书面确认）：
  1. Filler 边距：nick_name 长度为 1 时 C 的 make_margin 输出未初始化的栈字节（每次运行不同）；Rust 输出空串。
  2. 文件末尾无换行：C 的 copy_word_item 在 cursor == limit 时仍读取 limit 之外的内存，可能输出 NUL/垃圾；Rust 在行尾停止。C 的 copy_whitespace 断言在此时 abort；Rust release 构建安全返回，debug 构建保留 debug_assert。
- output 模块测试 18 个；单元测试总数 113。
- relist_merged_lines（-C/-U）已实现：包含 get_reference、explain_group 与逐组输出；对应 mdiff.c 1983–2010 与 3428–3526。C 版接收 unified/crossed 参数但未使用，-C 与 -U 输出相同，Rust 不保留未使用参数。
- 对拍：行模式 400 个随机样例（两文件与三文件，-C 与 -U 随机）与 oracle 逐字节比较；除 Filler 边距的未初始化字节外一致。
- output 模块测试 21 个；单元测试总数 116。
- relist_annotated_files（-G）已实现：@@@ 文件头与 \f 分隔、active 数组与列位置、成员开始/结束标记（.-、.->、`-、`->，词模式为 [A 链接）、跨文件并发成员与 active_elsewhere 的 BOLD 状态；对应 mdiff.c 3065–3425。分页器分支（paginate）留给后续 pager 支持。
- 注意 -G 的 minimum_size 默认值不同：行模式 5、词模式 10（mdiff.c 4332），由调用方传入。
- 对拍：600 个随机样例（行/词模式、两/三文件、-V/-T 随机）与 oracle 逐字节一致（该模式不触发 Filler 未初始化字节）。
- output 模块测试 24 个；单元测试总数 119。
- 输入层已实现（src/lib/mdiff/input.rs）：read_input（文件/stdin、目录检查、重复 stdin 拒绝、与 C 的 error 情况对应）、nick_names（两文件 -/+，多文件字母序列）、study_all_inputs（全局 item 序列、sentinel 与区间、InputBuffer）。对应 mdiff.c 803–912 与 1187–1255。
- 与 C 的差异：Rust 总是把文件读入内存（C 仅对 stdin 或内存允许时这样做），输出不可观察。
- input 模块测试 6 个；单元测试总数 125。
- CLI 已接入（src/bin/mdiff.rs）：完整 OPTION_STRING 与长选项表、usage/--version、UNIMPLEMENTED 提示、-1/-2/-3/-Q/-R/-Y/-Z、-J/-t/--tolerance 数值、-k/-o/-z/-K 终端选项、find_termcap 与 minimum_size 默认、词模式两文件检查、输入读取与错误、study/聚类/合并/输出接线、-v 的 Reading/Read summary/Work summary。
- 端到端对拍：420 个随机命令行样例（随机模式与选项组合、两/三文件、-v/-T/-V/-J/-i/-w/-b/-j）与 oracle 比较 stdout/stderr/退出码，除 Filler 未初始化字节外一致；错误路径（缺失文件、目录、重复 stdin、-W 单文件、无效选项、缺参数）一致。
- 照搬的上游缺陷：long --show-links 映射到短选项 'R'（实际设置 insert_stop，不启用链接）；long --word-mode 要求参数。
- 后续轮次已补齐：-0 调试明细（items/inputs/clusters/members/mergings 与 CHOOSING/Cost/CHOICE）、-l/-A 的 pager（含 -G 每文件 pr -h）、-I/-O 正则；-S 等 UNIMPLEMENTED 选项按 C 保留提示。
- 集成测试 tests/mdiff.rs 9 个。
- pager 已实现：Output 枚举（stdout/stderr/WriterPipe），-l 通过 pr -f 分页，-A 在 stdout 为终端时启动 WDIFF_PAGER/PAGER 并按 C 设置 LESS，结束时关闭管道并 wait。对应 mdiff.c 的 launch_output_program/complete_output_program（2718–2810）。
- pager 与 -G 组合已按 C 为每个文件启动 pr（带 -h 文件名）；-0 的调试明细已实现并通过 oracle 对拍。
- -l 输出与 oracle 逐字节一致（pr 页头含同一时间戳）。
- CLI 随机对拍累计 570 轮通过。
- 下一步：实现 -0 调试输出，或进入 P3.5（wdiff2 切换真实 mdiff、mdiff golden 与验收 ADR）。

## 规范修正

- 04 §1.3 原写校验和为 checksum >> 27；mdiff.c 的 ADJUST_CHECKSUM 在 BITS_PER_TYPE=2 时为 checksum >> 25，且 struct item 的 checksum 字段为 30 位（unsigned 32 位减去 2 位类型）。已按源码修正 04，并用 oracle 的 -0 输出验证（"hello world\n" 的 checksum 为 11b40694，"hello there\n" 为 0b3d9eb4）。

## 备选方案

- 一次性移植全部 4420 行：否决。状态机、聚类与输出耦合紧，单轮无法可靠对拍，且容易引入静默偏差。
- 跳过聚类直接按输入顺序输出：否决。会改变 mdiff 的核心语义与输出顺序。

## 影响

- Cargo.toml 将在 P3.2 引入 regex（精确锁定版本，按 ADR-0002），这是白名单内唯一外部 crate。
- 信号处理沿用 ADR-0006 的偏差（无 libc）：SIGPIPE 以 BrokenPipe 退出 2，SIGINT/SIGTERM 用默认行为；该偏差仍待用户书面确认。
- P3 完成前，wdiff2 的端到端输出仍使用假 mdiff 测试；P3.5 切换。
