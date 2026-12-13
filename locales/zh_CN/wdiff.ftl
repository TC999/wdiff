# Chinese (Simplified) catalog for the wdiff rewrite.
# P0 seed: statistics messages only.

wdiff.stats.words = { $count ->
   *[other] {$file}：{$count} 个词
}

wdiff.stats.common = {$count} {$percent}% 相同
wdiff.stats.deleted = {$count} {$percent}% 删除
wdiff.stats.inserted = {$count} {$percent}% 插入
wdiff.stats.changed = {$count} {$percent}% 更改

# P3: mdiff
mdiff.usage.title1 = mdiff - 研究多个文件并搜索相似的序列，然后
mdiff.usage.title2 = 产出的可能是详细的差异与相似性列表。
mdiff.usage.usage = 用法：{$program} [选项]... [文件]...
mdiff.usage.operation = 操作模式：
mdiff.usage.help =   -h                     （忽略）
mdiff.usage.verbose =   -v, --verbose          在标准错误上报告少量统计
mdiff.usage.help-option =       --help             显示此帮助并退出
mdiff.usage.version-option =       --version          显示程序版本并退出
mdiff.usage.formatting = 格式化输出：
mdiff.usage.initial-tab =   -T, --initial-tab       用 TAB 代替初始空格
mdiff.usage.paginate =   -l, --paginate          通过 `pr' 分页输出
mdiff.usage.string =   -S, --string[=STRING]   记录另一个用户字符串 STRING
mdiff.usage.show-links =   -V, --show-links        在注释中给出文件与行引用
mdiff.usage.expand-tabs =   -t, --expand-tabs       将输出中的 TAB 展开为空格
mdiff.usage.debugging-header = 调试：
mdiff.usage.debugging =   -0, --debugging   输出大量正在发生的细节
mdiff.usage.word-header = 词模式选项：
mdiff.usage.no-deleted =   -1, --no-deleted           禁止输出删除的词
mdiff.usage.no-inserted =   -2, --no-inserted          禁止输出插入的词
mdiff.usage.no-common =   -3, --no-common            禁止输出共同的词
mdiff.usage.auto-pager =   -A, --auto-pager           自动调用分页器
mdiff.usage.less-mode =   -k, --less-mode            面向 "less" 的打印机模式变体
mdiff.usage.avoid-wraps =   -m, --avoid-wraps          不让字段跨换行延伸
mdiff.usage.printer =   -o, --printer              按打印机方式叠印
mdiff.usage.terminal =   -z, --terminal             按终端显示方式使用 termcap
mdiff.usage.item-regexp =   -O, --item-regexp=REGEXP   按 REGEXP 定义比较项
mdiff.usage.word-mode =   -W, --word-mode            比较词而不是行
mdiff.usage.stdin = 没有 FILE 时，或 FILE 为 - 时，读取标准输入。
mdiff.usage.bugs = 报告缺陷至 <wdiff-bugs@gnu.org>。

mdiff.stats.reading = { $count ->
   *[other] 正在读取 {$file}，{$count} 项
}
mdiff.stats.file-count = { $count ->
   *[other] {$count} 个文件
}
mdiff.stats.item-count = { $count ->
   *[other] {$count} 项
}
mdiff.stats.cluster-count = { $count ->
   *[other] {$count} 个簇
}
mdiff.stats.member-count = { $count ->
   *[other] {$count} 个成员
}
mdiff.stats.overlap-count = { $count ->
   *[other] {$count} 个重叠
}
mdiff.stats.read-summary = 读取汇总：{$files}，{$items}
mdiff.stats.work-summary = 工作汇总：{$clusters}，{$members}
mdiff.stats.work-summary-overlaps = 工作汇总：{$clusters}，{$members}，{$overlaps}

mdiff.error.try-help = 请尝试 `{$program} --help' 以获取更多信息。
mdiff.error.only-one-stdin = 只能有一个文件是标准输入
mdiff.error.directories = 不支持目录
mdiff.error.word-two-files = 词合并目前只支持两个文件
mdiff.error.two-inputs-options = 选项 -123RSYZ 仅在两个输入时有意义
mdiff.option-unimplemented = 忽略选项 {$option}（未实现）
