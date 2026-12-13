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

fn is_space(byte: u8) -> bool {
    byte.is_ascii_whitespace()
}

/// 读取一个文件的全部 item；调用方负责添加 sentinel。
///
/// 行模式：每行一个 item；词模式：每行按 ASCII 空白拆词，每个词一个 item。
pub fn study_bytes(content: &[u8], options: &StudyOptions) -> Vec<Item> {
    let mut items = Vec::new();
    for line in content.split_inclusive(|byte| *byte == b'\n') {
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
        }
    }
    items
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
    let mut indirect: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.ty, ItemType::Normal | ItemType::Delims))
        .map(|(index, _)| index)
        .collect();
    indirect.sort_by(|first, second| compare_checksum_runs(items, *first, *second));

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
pub fn prepare_indirects(clustering: &Clustering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..clustering.members.len()).collect();
    order.sort_by(|first, second| compare_member_start(clustering, *first, *second));
    order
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
        assert_eq!(prepare_indirects(&clustering), vec![2, 1, 0]);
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
}
