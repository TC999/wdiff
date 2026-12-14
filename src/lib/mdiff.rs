//! mdiff 的输入模型与校验和（P3.1）。
//!
//! 对应 upstream/wdiff-1.2.3/src/mdiff.c 的 struct item、new_item 与
//! study_input。校验和按字节计算：
//!
//!   checksum = (checksum << 5) + (checksum >> 25) + byte
//!
//! 中间值按 unsigned 32 位截断，最终存入 item 的 30 位字段
//! （BITS_PER_WORD - BITS_PER_TYPE）。与 C 的 bitfield 语义一致。

/// item 类型，对应 C 的 enum type。
pub mod input;
pub mod output;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// -0 调试输出开关；由 CLI 设置，库测试默认关闭。
static DEBUGGING: AtomicBool = AtomicBool::new(false);

/// 打开或关闭 -0 调试输出（写 stderr）。
pub fn set_debugging(enabled: bool) {
    DEBUGGING.store(enabled, Ordering::Relaxed);
}

pub(crate) fn debugging() -> bool {
    DEBUGGING.load(Ordering::Relaxed)
}

/// 调试用的输入快照（nick_name 与区间），供 reference_string 使用。
#[derive(Clone)]
pub(crate) struct DebugInput {
    pub file_name: String,
    pub first_item: usize,
    pub item_limit: usize,
    pub nick_name: Vec<u8>,
}

pub(crate) static DEBUG_INPUTS: Mutex<Vec<DebugInput>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    /// 有意义的可计数项。
    Normal,
    /// 仅含分隔符的项。
    Delims,
    /// 空白项（按 ignore_blank_lines 归为空白时）。
    White,
    /// 文件边界。
    Sentinel,
}

/// 一个比较项，对应 C 的 struct item（2 位类型 + 30 位校验和）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub ty: ItemType,
    pub checksum: u32,
}

impl Item {
    pub fn new(ty: ItemType, checksum: u32) -> Self {
        Self {
            ty,
            checksum: checksum & 0x3fff_ffff,
        }
    }

    pub fn sentinel() -> Self {
        Self {
            ty: ItemType::Sentinel,
            checksum: 0,
        }
    }
}

/// study_input 的选项子集（P3.1 已实现的部分）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StudyOptions {
    pub word_mode: bool,
    pub ignore_all_space: bool,
    pub ignore_space_change: bool,
    pub ignore_case: bool,
    pub ignore_blank_lines: bool,
    pub ignore_delimiters: bool,
}

/// 校验和迭代一步；对应 ADJUST_CHECKSUM 宏。
pub fn adjust_checksum(checksum: u32, byte: u8) -> u32 {
    checksum
        .wrapping_shl(5)
        .wrapping_add(checksum >> (32 - 2 - 5))
        .wrapping_add(u32::from(byte))
}

/// ASCII `isspace`（C locale）：空格与 \t、\n、\v、\f、\r。
///
/// 不能直接用 `u8::is_ascii_whitespace`：它不含 \v（0x0b），会让词拆分
/// 与 C 版在含竖制表符的行上产生不同结果。
fn is_space(byte: u8) -> bool {
    matches!(byte, 0x20 | 0x09 | 0x0a | 0x0b | 0x0c | 0x0d)
}

/// 判断一行是否匹配任一忽略正则（行首匹配，对应 C 的 re_match）。
pub(crate) fn line_matches_ignored(ignore: &[regex::bytes::Regex], line: &[u8]) -> bool {
    ignore.iter().any(|pattern| {
        pattern
            .find(line)
            .is_some_and(|matched| matched.start() == 0)
    })
}

/// 读取一个文件的全部 item；调用方负责添加 sentinel。
///
/// 行模式：每行一个 item；词模式：每行按 ASCII 空白拆词，每个词一个 item。
pub fn study_bytes(content: &[u8], options: &StudyOptions) -> Vec<Item> {
    study_bytes_counted(content, options, &[]).0
}

/// 与 study_bytes 相同，但忽略匹配任一正则的行（对应 C 的 -I）。
///
/// 行模式下被忽略的行记为 WHITE item；词模式下直接跳过。
pub fn study_bytes_with_patterns(
    content: &[u8],
    options: &StudyOptions,
    ignore: &[regex::bytes::Regex],
) -> Vec<Item> {
    study_bytes_counted(content, options, ignore).0
}

/// 读取 item 并同时返回有效 item 计数（不含被忽略的行，对应 C 的 item_count）。
pub(crate) fn study_bytes_counted(
    content: &[u8],
    options: &StudyOptions,
    ignore: &[regex::bytes::Regex],
) -> (Vec<Item>, usize) {
    let mut items = Vec::new();
    let mut count = 0usize;
    for line in content.split_inclusive(|byte| *byte == b'\n') {
        if line_matches_ignored(ignore, line) {
            if !options.word_mode {
                items.push(Item::new(ItemType::White, 0));
            }
            continue;
        }
        if options.word_mode {
            let mut cursor = 0usize;
            while cursor < line.len() {
                while cursor < line.len() && is_space(line[cursor]) {
                    cursor += 1;
                }
                if cursor < line.len() {
                    let mut checksum = 0u32;
                    while cursor < line.len() && !is_space(line[cursor]) {
                        checksum = adjust_checksum(checksum, line[cursor]);
                        cursor += 1;
                    }
                    items.push(Item::new(ItemType::Normal, checksum));
                    count += 1;
                }
            }
        } else {
            let (checksum, has_alnums, has_delims) = line_checksum(line, options);
            let ty = if has_alnums {
                ItemType::Normal
            } else if has_delims {
                if options.ignore_delimiters {
                    ItemType::Delims
                } else {
                    ItemType::Normal
                }
            } else if options.ignore_blank_lines {
                ItemType::White
            } else if options.ignore_delimiters {
                ItemType::Delims
            } else {
                ItemType::Normal
            };
            items.push(Item::new(ty, checksum));
            count += 1;
        }
    }
    (items, count)
}

fn line_checksum(line: &[u8], options: &StudyOptions) -> (u32, bool, bool) {
    let mut checksum = 0u32;
    let mut has_alnums = false;
    let mut has_delims = false;
    let mut cursor = 0usize;
    while cursor < line.len() {
        let byte = line[cursor];
        if is_space(byte) {
            if !options.ignore_all_space {
                if options.ignore_space_change {
                    checksum = adjust_checksum(checksum, b' ');
                    while cursor + 1 < line.len() && is_space(line[cursor + 1]) {
                        cursor += 1;
                    }
                } else {
                    checksum = adjust_checksum(checksum, byte);
                }
            }
        } else if byte.is_ascii_alphabetic() {
            has_alnums = true;
            if options.ignore_case && byte.is_ascii_lowercase() {
                checksum = adjust_checksum(checksum, byte.to_ascii_uppercase());
            } else {
                checksum = adjust_checksum(checksum, byte);
            }
        } else if byte.is_ascii_digit() {
            has_alnums = true;
            checksum = adjust_checksum(checksum, byte);
        } else {
            has_delims = true;
            checksum = adjust_checksum(checksum, byte);
        }
        cursor += 1;
    }
    (checksum, has_alnums, has_delims)
}

/// 前移一个 item，并跳过连续的 WHITE；对应 C 的 FORWARD_ITEM。
fn forward_item(items: &[Item], mut index: usize) -> usize {
    index += 1;
    while index < items.len() && items[index].ty == ItemType::White {
        index += 1;
    }
    index
}

/// 从两个起点出发，统计相同的 NORMAL item 数；对应 C 的 identical_size。
///
/// 允许 tolerance 个不匹配（但只有已匹配过至少一个 NORMAL 后才容忍）。
pub fn identical_size(items: &[Item], index1: usize, index2: usize, tolerance: i32) -> i32 {
    let mut index1 = index1;
    let mut index2 = index2;
    let mut normal_count = 0;
    let mut mismatch_count = 0;
    loop {
        if index1 >= items.len() || index2 >= items.len() {
            break;
        }
        let item1 = items[index1];
        let item2 = items[index2];
        if item1.checksum == item2.checksum {
            if item1.ty == ItemType::Normal {
                normal_count += 1;
            }
        } else if normal_count > 0 && mismatch_count < tolerance {
            if item1.ty == ItemType::Normal && item2.ty == ItemType::Normal {
                normal_count += 1;
            }
            mismatch_count += 1;
        } else {
            break;
        }
        index1 = forward_item(items, index1);
        index2 = forward_item(items, index2);
        if index1 >= items.len()
            || index2 >= items.len()
            || items[index1].ty == ItemType::Sentinel
            || items[index2].ty == ItemType::Sentinel
        {
            break;
        }
    }
    normal_count
}

/// 统计 [start, finish) 内的 NORMAL item 数；达到 maximum 时返回 -1。
pub fn item_distance(items: &[Item], start: usize, finish: usize, maximum: i32) -> i32 {
    let mut counter = 0;
    for item in items.iter().take(finish.min(items.len())).skip(start) {
        if item.ty == ItemType::Normal {
            counter += 1;
            if counter == maximum {
                return -1;
            }
        }
    }
    counter
}

/// 比较两个 item 索引所代表的 checksum run；对应 compare_for_checksum_runs。
///
/// 先比较当前 checksum，再沿 FORWARD_ITEM 前进直到出现差异；哨兵排在
/// 所有校验和之后，并以索引差稳定排序。
pub fn compare_checksum_runs(items: &[Item], first: usize, second: usize) -> std::cmp::Ordering {
    let mut index1 = first;
    let mut index2 = second;
    loop {
        if index1 >= items.len() || index2 >= items.len() {
            break;
        }
        let difference = i64::from(items[index1].checksum) - i64::from(items[index2].checksum);
        if difference != 0 {
            return difference.cmp(&0);
        }
        index1 = forward_item(items, index1);
        index2 = forward_item(items, index2);
        let sentinel1 = index1 >= items.len() || items[index1].ty == ItemType::Sentinel;
        let sentinel2 = index2 >= items.len() || items[index2].ty == ItemType::Sentinel;
        if sentinel1 {
            if sentinel2 {
                return first.cmp(&second);
            }
            return std::cmp::Ordering::Greater;
        }
        if sentinel2 {
            return std::cmp::Ordering::Less;
        }
    }
    first.cmp(&second)
}

/// 一个簇：成员区间与公共 item 数；对应 C 的 struct cluster。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cluster {
    pub first_member: usize,
    pub item_count: i32,
}

/// 一个簇成员：所属簇与起始 item；对应 C 的 struct member。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub cluster: usize,
    pub first_item: usize,
}

/// 聚类结果（cluster_array + member_array）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clustering {
    pub clusters: Vec<Cluster>,
    pub members: Vec<Member>,
}

fn backward_item(items: &[Item], mut index: usize) -> usize {
    while index > 0 {
        index -= 1;
        if items[index].ty != ItemType::White {
            break;
        }
    }
    index
}

/// 聚类：对应 C 的 prepare_clusters。
///
/// minimum_size 为 -J 的值；tolerance 为 --tolerance。
pub fn prepare_clusters(items: &[Item], minimum_size: i32, tolerance: i32) -> Clustering {
    if debugging() {
        debug_write("Sorting");
    }
    let mut indirect: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.ty, ItemType::Normal | ItemType::Delims))
        .map(|(index, _)| index)
        .collect();
    indirect.sort_by(|first, second| compare_checksum_runs(items, *first, *second));

    if debugging() {
        debug_write(", clustering");
    }

    let mut result = Clustering::default();
    let mut at = 0usize;
    while at + 1 < indirect.len() {
        let mut sizes: Vec<i32> = Vec::new();
        let mut offset = 0usize;
        while at + offset + 1 < indirect.len() {
            let size = identical_size(
                items,
                indirect[at + offset],
                indirect[at + offset + 1],
                tolerance,
            );
            if size < minimum_size {
                break;
            }
            sizes.push(size);
            offset += 1;
        }
        if sizes.is_empty() {
            at += 1;
            continue;
        }

        let mut previous_size = 0i32;
        loop {
            let mut cluster_size = 0i32;
            for size in &sizes {
                if (previous_size == 0 || *size < previous_size) && *size > cluster_size {
                    cluster_size = *size;
                }
            }
            if cluster_size == 0 {
                break;
            }
            previous_size = cluster_size;

            let mut start = 0usize;
            loop {
                while start < sizes.len() && sizes[start] < cluster_size {
                    start += 1;
                }
                if start == sizes.len() {
                    break;
                }
                let mut end = start;
                while end < sizes.len() && sizes[end] >= cluster_size {
                    end += 1;
                }

                let member_set: Vec<usize> = indirect[at + start..=at + end].to_vec();
                let mut sorters = member_set.len();
                if sorters >= 1 {
                    let mut subset = false;
                    let previous = backward_item(items, member_set[0]);
                    if items[previous].ty != ItemType::Sentinel {
                        let checksum = items[previous].checksum;
                        let mut all_same = true;
                        for member in &member_set[1..] {
                            let prev = backward_item(items, *member);
                            if items[prev].ty == ItemType::Sentinel
                                || items[prev].checksum != checksum
                            {
                                all_same = false;
                                break;
                            }
                        }
                        subset = all_same;
                    }
                    if !subset {
                        let mut sorted = member_set.clone();
                        sorted.sort_unstable();
                        let mut kept: Vec<usize> = Vec::new();
                        for current in sorted {
                            if kept.is_empty() {
                                kept.push(current);
                                continue;
                            }
                            let previous_member = *kept.last().unwrap();
                            let distance =
                                item_distance(items, previous_member, current, cluster_size);
                            if distance < 0 {
                                kept.push(current);
                            } else {
                                for index in 0..sizes.len() {
                                    if indirect[at + index] == previous_member
                                        || indirect[at + index] == current
                                    {
                                        sizes[index] = distance;
                                        break;
                                    }
                                }
                            }
                        }
                        sorters = kept.len();
                        if sorters >= 2 {
                            result.clusters.push(Cluster {
                                first_member: result.members.len(),
                                item_count: cluster_size,
                            });
                            let cluster_number = result.clusters.len() - 1;
                            for member in kept {
                                result.members.push(Member {
                                    cluster: cluster_number,
                                    first_item: member,
                                });
                            }
                        }
                    }
                }
                start = end;
            }
        }
        at += sizes.len() + 1;
    }
    if debugging() {
        debug_write(", done\n");
        dump_all_clusters(items, &result);
    }
    result
}

/// 成员实际覆盖的 item 数（含尾随 DELIMS，不含 WHITE）；对应 real_member_size。
pub fn real_member_size(items: &[Item], clustering: &Clustering, member_index: usize) -> usize {
    let member = clustering.members[member_index];
    let count = clustering.clusters[member.cluster].item_count;
    let mut item = member.first_item;
    let mut number = count;
    while number > 0 {
        match items[item].ty {
            ItemType::Normal => {
                number -= 1;
                item += 1;
            }
            ItemType::Delims | ItemType::White => {
                item += 1;
            }
            ItemType::Sentinel => panic!("sentinel inside cluster member"),
        }
    }
    let mut last_item = item;
    loop {
        match items[item].ty {
            ItemType::Normal | ItemType::Sentinel => {
                return last_item - member.first_item;
            }
            ItemType::Delims => {
                last_item = item;
                item += 1;
            }
            ItemType::White => {
                item += 1;
            }
        }
    }
}

fn compare_member_start(
    clustering: &Clustering,
    first: usize,
    second: usize,
) -> std::cmp::Ordering {
    let member1 = clustering.members[first];
    let member2 = clustering.members[second];
    member1.first_item.cmp(&member2.first_item).then_with(|| {
        clustering.clusters[member2.cluster]
            .item_count
            .cmp(&clustering.clusters[member1.cluster].item_count)
    })
}

/// 成员的间接顺序：按 first_item 升序，同起点时较长的成员优先。
pub fn prepare_indirects(items: &[Item], clustering: &Clustering) -> Vec<usize> {
    if debugging() {
        debug_write("Sorting members");
    }
    let mut order: Vec<usize> = (0..clustering.members.len()).collect();
    order.sort_by(|first, second| compare_member_start(clustering, *first, *second));
    if debugging() {
        debug_write(", done\n");
        debug_write("\x0c\n");
        for counter in 0..order.len() {
            let member_index = order[counter];
            let member = clustering.members[member_index];
            dump_reference(member.first_item);
            dump_member(clustering, member_index);
            if counter + 1 < order.len() {
                let next = clustering.members[order[counter + 1]];
                if next.first_item
                    < member.first_item + real_member_size(items, clustering, member_index)
                {
                    dump_reference(member.first_item);
                    debug_write("Overlapping with next member\n");
                }
            }
        }
    }
    order
}

/// 一个输入文件在 item 序列中的区间：`[first_item, item_limit)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputRange {
    pub first_item: usize,
    pub item_limit: usize,
}

/// 一个 merging：对应 C 的 struct merging。
///
/// `group_flag` 标记 merging 组的起点；`cross_flag` 标记因交叉匹配而被
/// 单独列出的成员。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merging {
    pub group_flag: bool,
    pub cross_flag: bool,
    pub input_number: usize,
    pub member_number: usize,
}

/// prepare_mergings 的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mergings {
    pub mergings: Vec<Merging>,
    /// 去掉重叠成员后的间接成员顺序（对应 C 压缩后的 indirect_array）。
    pub indirects: Vec<usize>,
    /// 被丢弃的重叠成员数（对应 C 的 members - indirects）。
    pub overlaps: usize,
}

/// 某簇在 member_array 中的成员区间终点。
fn cluster_member_limit(clustering: &Clustering, cluster: usize) -> usize {
    clustering
        .clusters
        .get(cluster + 1)
        .map_or(clustering.members.len(), |next| next.first_member)
}

/// 检查成员在 input 之外的文件中是否仍然活跃；对应 C 的 active_elsewhere。
///
/// 只要同一簇的任一成员不完全落在 input 区间内，就视为在其他文件中活跃。
pub fn active_elsewhere(
    items: &[Item],
    clustering: &Clustering,
    member_index: usize,
    input: InputRange,
) -> bool {
    let member = clustering.members[member_index];
    let first = clustering.clusters[member.cluster].first_member;
    let limit = cluster_member_limit(clustering, member.cluster);
    (first..limit).any(|index| {
        let other = clustering.members[index];
        other.first_item < input.first_item
            || other.first_item + real_member_size(items, clustering, index) > input.item_limit
    })
}

/// 生成 merging 序列；对应 C 的 prepare_mergings。
///
/// `indirect` 是 prepare_indirects 的结果，`inputs` 按命令行文件顺序给出
/// 每个文件在 item 序列中的区间。返回的 mergings 与 C 的 merging_array
/// 逐项对应；重叠成员被丢弃，其数量记入 `overlaps`。
pub fn prepare_mergings(
    items: &[Item],
    clustering: &Clustering,
    indirect: &[usize],
    inputs: &[InputRange],
) -> Mergings {
    let members = &clustering.members;
    let mut invalid = vec![false; members.len()];
    let mut indirects: Vec<usize> = Vec::with_capacity(indirect.len());

    // 去掉重叠成员：只保留不覆盖下一个成员起点的成员。
    if !indirect.is_empty() {
        for counter in 0..indirect.len() - 1 {
            let index = indirect[counter];
            let end = members[index].first_item + real_member_size(items, clustering, index);
            if end <= members[indirect[counter + 1]].first_item {
                indirects.push(index);
            } else {
                invalid[index] = true;
            }
        }
        indirects.push(indirect[indirect.len() - 1]);
    }
    let overlaps = indirect.len() - indirects.len();

    struct InputScan {
        item: usize,
        item_limit: usize,
        cursor: usize,
        cursor_limit: usize,
    }

    // 按输入文件切分 indirect 序列，并初始化扫描游标。
    let mut scans: Vec<InputScan> = Vec::with_capacity(inputs.len());
    let mut cursor = 0usize;
    for input in inputs {
        scans.push(InputScan {
            item: input.first_item,
            item_limit: input.item_limit,
            cursor,
            cursor_limit: cursor,
        });
        while cursor < indirects.len() && members[indirects[cursor]].first_item < input.item_limit {
            cursor += 1;
        }
        scans.last_mut().unwrap().cursor_limit = cursor;
    }

    let mut mergings: Vec<Merging> = Vec::with_capacity(indirects.len());

    loop {
        if debugging() {
            debug_write("\nCHOOSING NEXT CLUSTER\n");
            for scan in &scans {
                let reference = debug_reference_string(scan.item);
                if scan.cursor < scan.cursor_limit {
                    debug_write(&format!("{}:\t", reference));
                    dump_member(clustering, indirects[scan.cursor]);
                } else {
                    debug_write(&format!("{}:\tNone\n", reference));
                }
            }
            debug_write("\n");
        }

        // 在所有输入的当前候选簇中选出到达成本最低的一个。
        let mut best_cluster: Option<usize> = None;
        let mut best_cost = 0usize;
        for input0 in 0..scans.len() {
            if scans[input0].cursor >= scans[input0].cursor_limit {
                continue;
            }
            let cluster = members[indirects[scans[input0].cursor]].cluster;

            if debugging() {
                debug_write(&format!(
                    "{}:\t",
                    debug_reference_string(scans[input0].item)
                ));
                dump_cluster(items, clustering, cluster);
            }

            // 同一簇只评估一次。
            let mut evaluated = false;
            for input in 0..input0 {
                if scans[input].cursor < scans[input].cursor_limit
                    && members[indirects[scans[input].cursor]].cluster == cluster
                {
                    evaluated = true;
                    break;
                }
            }
            if evaluated {
                continue;
            }

            // 成本是需要列出的差异 item 总数：每个文件只计第一个尚未列出的成员。
            let mut cost = 0usize;
            let mut input = 0usize;
            let mut member = clustering.clusters[cluster].first_member;
            let member_limit = cluster_member_limit(clustering, cluster);
            while member < member_limit {
                if invalid[member] {
                    member += 1;
                    continue;
                }
                while members[member].first_item >= scans[input].item_limit {
                    input += 1;
                }
                if members[member].first_item < scans[input].item {
                    member += 1;
                    continue;
                }
                let delta = members[member].first_item - scans[input].item;
                cost += delta;
                if debugging() {
                    debug_write(&format!(
                        "    Cost += {}  [{}..{})\n",
                        delta,
                        debug_reference_string(scans[input].item),
                        debug_reference_string(members[member].first_item)
                    ));
                }
                member += 1;
                while member < member_limit && members[member].first_item < scans[input].item_limit
                {
                    member += 1;
                }
            }

            if debugging() {
                match best_cluster {
                    Some(best) => debug_write(&format!(
                        "  {{{}}}={} <-> {{{}}}={}\n",
                        best, best_cost, cluster, cost
                    )),
                    None => debug_write(&format!("  {{{}}}={}\n", cluster, cost)),
                }
            }
            if best_cluster.is_none() || cost < best_cost {
                best_cluster = Some(cluster);
                best_cost = cost;
            }
        }

        let Some(best_cluster) = best_cluster else {
            break;
        };

        if debugging() {
            debug_write("\nCHOICE\t");
            dump_cluster(items, clustering, best_cluster);
            debug_write("\n");
        }

        // 保存选中的 merging，同时把各输入游标推进到簇成员之后。
        let mut input = 0usize;
        let mut group_flag = true;
        let mut member = clustering.clusters[best_cluster].first_member;
        let member_limit = cluster_member_limit(clustering, best_cluster);
        while member < member_limit {
            if invalid[member] {
                member += 1;
                continue;
            }
            if debugging() {
                debug_write("v");
                dump_member(clustering, member);
            }
            while members[member].first_item >= scans[input].item_limit {
                input += 1;
            }
            if members[member].first_item < scans[input].item {
                member += 1;
                continue;
            }

            // 先把这个文件中排在前面的成员作为交叉 merging 列出。
            assert!(scans[input].cursor < scans[input].cursor_limit);
            while indirects[scans[input].cursor] != member {
                mergings.push(Merging {
                    group_flag,
                    cross_flag: true,
                    input_number: input,
                    member_number: indirects[scans[input].cursor],
                });
                group_flag = false;
                scans[input].cursor += 1;
            }

            mergings.push(Merging {
                group_flag,
                cross_flag: false,
                input_number: input,
                member_number: member,
            });
            group_flag = false;
            scans[input].item =
                members[member].first_item + real_member_size(items, clustering, member);
            scans[input].cursor += 1;

            member += 1;
            while member < member_limit && members[member].first_item < scans[input].item_limit {
                member += 1;
            }
        }
    }

    debug_assert_eq!(mergings.len(), indirects.len());

    if debugging() {
        dump_all_mergings(items, clustering, &mergings);
    }

    Mergings {
        mergings,
        indirects,
        overlaps,
    }
}

// ---------------- -0 调试输出（对应 C 的 DEBUGGING 分支） ----------------

fn debug_write(text: &str) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(text.as_bytes());
}

static DEBUG_LAST_WIDTH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn dump_reference(number: usize) {
    let inputs = DEBUG_INPUTS.lock().expect("debug inputs");
    let mut index = 0usize;
    while index + 1 < inputs.len() && number > inputs[index].item_limit {
        index += 1;
    }
    if index >= inputs.len() {
        debug_write(&format!("?{number}: "));
        return;
    }
    let input = &inputs[index];
    let num = number - input.first_item + 1;
    let width = input.file_name.len() + num.to_string().len();
    let last = DEBUG_LAST_WIDTH.load(Ordering::Relaxed);
    let padding = last.saturating_sub(width);
    DEBUG_LAST_WIDTH.store(width.max(last), Ordering::Relaxed);
    debug_write(&format!(
        "{}:{}: {}",
        input.file_name,
        num,
        " ".repeat(padding)
    ));
}

fn debug_reference_string(number: usize) -> String {
    let inputs = DEBUG_INPUTS.lock().expect("debug inputs");
    let mut index = 0usize;
    while index + 1 < inputs.len() && number > inputs[index].item_limit {
        index += 1;
    }
    if index >= inputs.len() {
        return format!("?{number}");
    }
    let input = &inputs[index];
    let nick = String::from_utf8_lossy(&input.nick_name);
    if number == input.item_limit {
        format!("{nick}.EOF")
    } else {
        format!("{}{}", nick, number - input.first_item + 1)
    }
}

fn item_type_name(item: &Item) -> &'static str {
    match item.ty {
        ItemType::Normal => "",
        ItemType::Delims => "delim",
        ItemType::White => "white",
        ItemType::Sentinel => "SENTIN",
    }
}

pub(crate) fn dump_all_items(items: &[Item]) {
    debug_write("\x0c\n");
    for (index, item) in items.iter().enumerate() {
        debug_write(&format!(
            "({})\t{}\t{:08x}\n",
            index,
            item_type_name(item),
            item.checksum
        ));
    }
}

/// study 阶段的调试 dump（items 与 inputs），由 CLI 在 verbose 之后调用。
pub fn debug_dump_study(items: &[Item], inputs: &[output::InputBuffer]) {
    dump_all_items(items);
    dump_all_inputs(inputs);
}

pub(crate) fn dump_all_inputs(inputs: &[output::InputBuffer]) {
    debug_write("\x0c\n");
    for input in inputs {
        debug_write(&format!(
            "{}1,{}\t{:7}\t{}\n",
            String::from_utf8_lossy(&input.nick_name),
            input.item_limit - input.first_item,
            input.first_item,
            input.file_name
        ));
    }
}

fn dump_cluster(items: &[Item], clustering: &Clustering, cluster: usize) {
    let first = clustering.clusters[cluster].first_member;
    let limit = cluster_member_limit(clustering, cluster);
    let count = clustering.clusters[cluster].item_count;
    let mut text = format!("{{{}}},{}", cluster, count);
    for counter in first..limit {
        let member = clustering.members[counter];
        text.push(if counter == first { '\t' } else { ' ' });
        text.push_str(&format!(
            "[{}] {},{}",
            counter,
            debug_reference_string(member.first_item),
            real_member_size(items, clustering, counter)
        ));
    }
    text.push('\n');
    debug_write(&text);
}

fn dump_all_clusters(items: &[Item], clustering: &Clustering) {
    debug_write("\x0c\n");
    for cluster in 0..clustering.clusters.len() {
        dump_cluster(items, clustering, cluster);
    }
}

fn dump_member(clustering: &Clustering, member: usize) {
    let entry = clustering.members[member];
    let cluster = entry.cluster;
    debug_write(&format!(
        " [{}]\t{{{}}}\t{},{}+\n",
        member,
        cluster,
        debug_reference_string(entry.first_item),
        clustering.clusters[cluster].item_count
    ));
}

fn dump_all_mergings(items: &[Item], clustering: &Clustering, mergings: &[Merging]) {
    debug_write("\x0c\n");
    for (index, merging) in mergings.iter().enumerate() {
        if merging.group_flag {
            if index > 0 {
                debug_write("\n");
            }
            debug_write(&format!("<{}>", index));
        }
        let member = clustering.members[merging.member_number];
        debug_write(&format!(
            "\t[{}]{}{}",
            merging.member_number,
            if merging.cross_flag { "X" } else { " " },
            debug_reference_string(member.first_item)
        ));
        let _ = items;
    }
    debug_write("\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checksum(data: &[u8]) -> u32 {
        let mut value = 0u32;
        for byte in data {
            value = adjust_checksum(value, *byte);
        }
        value & 0x3fff_ffff
    }

    #[test]
    fn prepare_clusters_matches_oracle_shared_line() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 0x111),
            item(ItemType::Normal, 0x222),
            Item::sentinel(),
            Item::sentinel(),
            item(ItemType::Normal, 0x111),
            item(ItemType::Normal, 0x333),
            Item::sentinel(),
        ];
        let clustering = prepare_clusters(&items, 1, 0);
        assert_eq!(
            clustering.clusters,
            vec![Cluster {
                first_member: 0,
                item_count: 1
            }]
        );
        assert_eq!(
            clustering.members,
            vec![
                Member {
                    cluster: 0,
                    first_item: 1
                },
                Member {
                    cluster: 0,
                    first_item: 5
                }
            ]
        );
    }

    #[test]
    fn real_member_size_skips_leading_and_counts_trailing_delims() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::White, 0),
            item(ItemType::Normal, 2),
            item(ItemType::Delims, 3),
            item(ItemType::Normal, 4),
            Item::sentinel(),
        ];
        let clustering = Clustering {
            clusters: vec![Cluster {
                first_member: 0,
                item_count: 2,
            }],
            members: vec![Member {
                cluster: 0,
                first_item: 1,
            }],
        };
        assert_eq!(real_member_size(&items, &clustering, 0), 3);
    }

    #[test]
    fn indirects_order_by_start_then_longer_first() {
        let clustering = Clustering {
            clusters: vec![
                Cluster {
                    first_member: 0,
                    item_count: 2,
                },
                Cluster {
                    first_member: 1,
                    item_count: 1,
                },
                Cluster {
                    first_member: 2,
                    item_count: 3,
                },
            ],
            members: vec![
                Member {
                    cluster: 0,
                    first_item: 5,
                },
                Member {
                    cluster: 1,
                    first_item: 1,
                },
                Member {
                    cluster: 2,
                    first_item: 1,
                },
            ],
        };
        assert_eq!(prepare_indirects(&[], &clustering), vec![2, 1, 0]);
    }

    #[test]
    fn prepare_clusters_groups_identical_runs() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::Normal, 2),
            Item::sentinel(),
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::Normal, 2),
            Item::sentinel(),
        ];
        let clustering = prepare_clusters(&items, 1, 0);
        assert_eq!(clustering.clusters.len(), 1);
        let cluster = clustering.clusters[0];
        assert_eq!(cluster.item_count, 2);
        assert_eq!(cluster.first_member, 0);
        assert_eq!(clustering.members.len(), 2);
        assert_eq!(
            clustering
                .members
                .iter()
                .map(|m| m.first_item)
                .collect::<Vec<_>>(),
            vec![1, 5]
        );
    }

    #[test]
    fn checksum_runs_compare_by_checksum_then_sentinels() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 5),
            item(ItemType::Normal, 6),
            Item::sentinel(),
            Item::sentinel(),
            item(ItemType::Normal, 5),
            item(ItemType::Normal, 6),
            Item::sentinel(),
            Item::sentinel(),
            item(ItemType::Normal, 5),
            item(ItemType::Normal, 7),
            Item::sentinel(),
        ];
        assert_eq!(
            compare_checksum_runs(&items, 1, 5),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_checksum_runs(&items, 1, 9),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_checksum_runs(&items, 1, 1),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn study_ignores_matching_lines() {
        let ignore = [regex::bytes::Regex::new("^#").unwrap()];
        let words = StudyOptions {
            word_mode: true,
            ..StudyOptions::default()
        };
        let items = study_bytes_with_patterns(b"# c\nalpha\n", &words, &ignore);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].checksum, checksum(b"alpha"));

        let lines = study_bytes_with_patterns(b"# c\nalpha\n", &StudyOptions::default(), &ignore);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].ty, ItemType::White);
        assert_eq!(lines[1].ty, ItemType::Normal);
    }

    #[test]
    fn study_ignore_regex_anchors_at_line_start() {
        let ignore = [regex::bytes::Regex::new("^#").unwrap()];
        let items = study_bytes_with_patterns(b"x # y\n# z\n", &StudyOptions::default(), &ignore);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].ty, ItemType::Normal);
        assert_eq!(items[1].ty, ItemType::White);
    }

    #[test]
    fn checksum_matches_oracle_samples() {
        assert_eq!(checksum(b"hello world\n"), 0x11b4_0694);
        assert_eq!(checksum(b"hello there\n"), 0x0b3d_9eb4);
        assert_eq!(checksum(b"second line\n"), 0x377a_96f5);
    }

    #[test]
    fn line_mode_one_item_per_line() {
        let items = study_bytes(b"hello world\n", &StudyOptions::default());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].ty, ItemType::Normal);
        assert_eq!(items[0].checksum, 0x11b4_0694);
    }

    #[test]
    fn word_mode_splits_on_vertical_tab() {
        // C 的 isspace 在 C locale 中把 \v 也视为空白。
        let options = StudyOptions {
            word_mode: true,
            ..StudyOptions::default()
        };
        let items = study_bytes(b"a\x0bb\n", &options);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].checksum, 0x61);
        assert_eq!(items[1].checksum, 0x62);
    }

    #[test]
    fn empty_content_has_no_items() {
        assert!(study_bytes(b"", &StudyOptions::default()).is_empty());
    }

    #[test]
    fn word_mode_splits_on_ascii_space() {
        let options = StudyOptions {
            word_mode: true,
            ..StudyOptions::default()
        };
        let items = study_bytes(b"hello world\n", &options);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].ty, ItemType::Normal);
        assert_eq!(items[1].ty, ItemType::Normal);
        assert_eq!(items[1].checksum, checksum(b"world"));
    }

    #[test]
    fn blank_line_and_ignore_blank_lines() {
        let plain = study_bytes(b"\n", &StudyOptions::default());
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].ty, ItemType::Normal);
        let options = StudyOptions {
            ignore_blank_lines: true,
            ..StudyOptions::default()
        };
        let ignored = study_bytes(b"\n", &options);
        assert_eq!(ignored[0].ty, ItemType::White);
    }

    #[test]
    fn delimiter_only_line_uses_delims_when_requested() {
        let line = b"---\n";
        let normal = study_bytes(line, &StudyOptions::default());
        assert_eq!(normal[0].ty, ItemType::Normal);
        let options = StudyOptions {
            ignore_delimiters: true,
            ..StudyOptions::default()
        };
        let delims = study_bytes(b"---\n", &options);
        assert_eq!(delims[0].ty, ItemType::Delims);
    }

    #[test]
    fn ignore_all_space_and_case() {
        let options = StudyOptions {
            ignore_all_space: true,
            ..StudyOptions::default()
        };
        let spaced = study_bytes(b"a b\n", &options);
        let compact = study_bytes(b"ab\n", &options);
        assert_eq!(spaced[0].checksum, compact[0].checksum);

        let options = StudyOptions {
            ignore_case: true,
            ..StudyOptions::default()
        };
        let upper = study_bytes(b"Hello\n", &options);
        let lower = study_bytes(b"hello\n", &options);
        assert_eq!(upper[0].checksum, lower[0].checksum);
    }

    #[test]
    fn checksum_is_truncated_to_30_bits() {
        let item = Item::new(ItemType::Normal, 0xffff_ffff);
        assert_eq!(item.checksum, 0x3fff_ffff);
    }
    fn item(ty: ItemType, checksum: u32) -> Item {
        Item::new(ty, checksum)
    }

    #[test]
    fn identical_size_counts_normal_items_and_skips_white() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::White, 9),
            item(ItemType::Normal, 2),
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::White, 8),
            item(ItemType::Normal, 2),
            Item::sentinel(),
        ];
        assert_eq!(identical_size(&items, 1, 5, 0), 2);
        assert_eq!(identical_size(&items, 1, 1, 0), 2);
    }

    #[test]
    fn identical_size_respects_tolerance() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::Normal, 2),
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::Normal, 3),
            Item::sentinel(),
        ];
        assert_eq!(identical_size(&items, 1, 4, 0), 1);
        assert_eq!(identical_size(&items, 1, 4, 1), 2);
        assert_eq!(identical_size(&items, 1, 4, 2), 2);
    }

    #[test]
    fn item_distance_counts_and_limits() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            item(ItemType::White, 0),
            item(ItemType::Normal, 2),
            item(ItemType::Delims, 3),
            Item::sentinel(),
        ];
        assert_eq!(item_distance(&items, 0, 6, 10), 2);
        assert_eq!(item_distance(&items, 0, 6, 2), -1);
        assert_eq!(item_distance(&items, 1, 5, 10), 2);
    }

    fn study_inputs(files: &[&[u8]], options: &StudyOptions) -> (Vec<Item>, Vec<InputRange>) {
        let mut items = vec![Item::sentinel()];
        let mut inputs = Vec::new();
        for content in files {
            let first_item = items.len();
            items.extend(study_bytes(content, options));
            let item_limit = items.len();
            items.push(Item::sentinel());
            inputs.push(InputRange {
                first_item,
                item_limit,
            });
        }
        (items, inputs)
    }

    fn mergings_for(files: &[&[u8]], options: &StudyOptions) -> (Clustering, Mergings) {
        let (items, inputs) = study_inputs(files, options);
        let clustering = prepare_clusters(&items, 1, 0);
        let indirects = prepare_indirects(&items, &clustering);
        let mergings = prepare_mergings(&items, &clustering, &indirects, &inputs);
        (clustering, mergings)
    }

    #[test]
    fn prepare_mergings_matches_oracle_word_mode() {
        // oracle: mdiff -0 -W hello-world.txt hello-there.txt
        //   <0>	[0] -1	[1] +1
        //   <2>	[2] -3	[3] +3
        let options = StudyOptions {
            word_mode: true,
            ..StudyOptions::default()
        };
        let (clustering, result) = mergings_for(
            &[b"hello world\nsecond line\n", b"hello there\nsecond line\n"],
            &options,
        );
        assert_eq!(clustering.members.len(), 4);
        assert_eq!(result.overlaps, 0);
        assert_eq!(result.indirects, vec![0, 2, 1, 3]);
        assert_eq!(
            result.mergings,
            vec![
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 0,
                },
                Merging {
                    group_flag: false,
                    cross_flag: false,
                    input_number: 1,
                    member_number: 1,
                },
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 2,
                },
                Merging {
                    group_flag: false,
                    cross_flag: false,
                    input_number: 1,
                    member_number: 3,
                },
            ]
        );
    }

    #[test]
    fn prepare_mergings_marks_cross_member() {
        // oracle: mdiff -0 p-q.txt q-p.txt
        //   <0>	[0] -1	[3]X+1	[1] +2
        //   <3>	[2] -2
        let options = StudyOptions::default();
        let (_clustering, result) = mergings_for(&[b"p\nq\n", b"q\np\n"], &options);
        assert_eq!(
            result.mergings,
            vec![
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 0,
                },
                Merging {
                    group_flag: false,
                    cross_flag: true,
                    input_number: 1,
                    member_number: 3,
                },
                Merging {
                    group_flag: false,
                    cross_flag: false,
                    input_number: 1,
                    member_number: 1,
                },
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 2,
                },
            ]
        );
    }

    #[test]
    fn prepare_mergings_drops_overlapping_members() {
        // oracle: mdiff -0 -W aaa.txt aa.txt
        //   <0>	[2] -1	[5] +1
        //   <2>	[3] -2	[6] +2
        //   <4>	[4] -3
        let options = StudyOptions {
            word_mode: true,
            ..StudyOptions::default()
        };
        let (_clustering, result) = mergings_for(&[b"a a a\n", b"a a\n"], &options);
        assert_eq!(result.indirects, vec![2, 3, 4, 5, 6]);
        assert_eq!(result.overlaps, 2);
        assert_eq!(
            result.mergings,
            vec![
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 2,
                },
                Merging {
                    group_flag: false,
                    cross_flag: false,
                    input_number: 1,
                    member_number: 5,
                },
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 3,
                },
                Merging {
                    group_flag: false,
                    cross_flag: false,
                    input_number: 1,
                    member_number: 6,
                },
                Merging {
                    group_flag: true,
                    cross_flag: false,
                    input_number: 0,
                    member_number: 4,
                },
            ]
        );
    }

    #[test]
    fn active_elsewhere_checks_the_whole_cluster() {
        let items = vec![
            Item::sentinel(),
            item(ItemType::Normal, 1),
            Item::sentinel(),
            Item::sentinel(),
            item(ItemType::Normal, 1),
            Item::sentinel(),
        ];
        let clustering = Clustering {
            clusters: vec![Cluster {
                first_member: 0,
                item_count: 1,
            }],
            members: vec![
                Member {
                    cluster: 0,
                    first_item: 1,
                },
                Member {
                    cluster: 0,
                    first_item: 4,
                },
            ],
        };
        let left = InputRange {
            first_item: 1,
            item_limit: 2,
        };
        let right = InputRange {
            first_item: 4,
            item_limit: 5,
        };
        assert!(active_elsewhere(&items, &clustering, 0, left));
        assert!(active_elsewhere(&items, &clustering, 1, right));
    }
}
