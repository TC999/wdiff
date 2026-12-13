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
}
