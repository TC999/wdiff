# Chinese (Simplified) catalog for the wdiff rewrite.
# P0 seed: statistics messages only.

wdiff.stats.words = { $count ->
   *[other] {$file}：{$count} 个词
}

wdiff.stats.common = {$count} {$percent}% 相同
wdiff.stats.deleted = {$count} {$percent}% 删除
wdiff.stats.inserted = {$count} {$percent}% 插入
wdiff.stats.changed = {$count} {$percent}% 更改
