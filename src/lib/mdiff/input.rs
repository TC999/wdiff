//! mdiff 的输入读取与 study 汇总（P3.4 前置）。
//!
//! 对应 upstream/wdiff-1.2.3/src/mdiff.c 的 new_input（874–912）、
//! swallow_input（803–872）与 study_all_inputs（1187–1255）：
//! 读取文件或标准输入、检查目录、分配 nick_name，并把各文件的 item
//! 连成一个序列（文件之间与首尾各有一个 sentinel）。

use std::fs;
use std::io;

use super::output::InputBuffer;
use super::{study_bytes_counted, Item, StudyOptions};

/// 一个输入文件的名称与内容。
#[derive(Debug)]
pub struct InputSource {
    pub file_name: String,
    pub data: Vec<u8>,
}

/// 打开输入时的错误；对应 C 版 error() 的三种情况。
#[derive(Debug)]
pub enum InputError {
    /// 标准输入只能使用一次。
    OnlyOneStdin,
    /// 不支持目录。
    DirectoryNotSupported,
    /// stat/open/read 失败。
    Io {
        file_name: String,
        source: io::Error,
    },
}

/// 读取一个命令行输入；name 为空或 "-" 表示标准输入。
///
/// stdin_data 是调用方预先读入的标准输入内容；stdin_used 记录标准输入
/// 是否已被使用，用于拒绝第二个 "-"。
pub fn read_input(
    name: &str,
    stdin_data: &[u8],
    stdin_used: &mut bool,
) -> Result<InputSource, InputError> {
    if name.is_empty() || name == "-" {
        if *stdin_used {
            return Err(InputError::OnlyOneStdin);
        }
        *stdin_used = true;
        return Ok(InputSource {
            file_name: "<stdin>".to_string(),
            data: stdin_data.to_vec(),
        });
    }

    let metadata = fs::metadata(name).map_err(|source| InputError::Io {
        file_name: name.to_string(),
        source,
    })?;
    if metadata.is_dir() {
        return Err(InputError::DirectoryNotSupported);
    }
    let data = fs::read(name).map_err(|source| InputError::Io {
        file_name: name.to_string(),
        source,
    })?;
    Ok(InputSource {
        file_name: name.to_string(),
        data,
    })
}

/// 各输入文件的 nick_name；对应 C 的 study_all_inputs 开头。
///
/// 两个文件沿用 diff 的 -/+；更多文件使用小写字母序列（a、b、...，超过
/// 26 个时扩展为 aa、ab 等）。
pub fn nick_names(count: usize) -> Vec<Vec<u8>> {
    if count == 2 {
        return vec![b"-".to_vec(), b"+".to_vec()];
    }
    let mut name_length = 1usize;
    let mut file_limit = 26usize;
    while count > file_limit {
        name_length += 1;
        file_limit *= 26;
    }
    (0..count)
        .map(|value| {
            let mut buffer = vec![0u8; name_length];
            let mut value = value;
            for index in (0..name_length).rev() {
                buffer[index] = b'a' + (value % 26) as u8;
                value /= 26;
            }
            buffer
        })
        .collect()
}

/// study 之后的输入集合：全局 item 序列与各输入的游标。
pub struct StudiedInputs {
    pub items: Vec<Item>,
    pub inputs: Vec<InputBuffer>,
}

/// 计算全部输入的 item 并分配区间；对应 C 的 study_all_inputs。
pub fn study_all_inputs(sources: Vec<InputSource>, options: &StudyOptions) -> StudiedInputs {
    study_all_inputs_with_patterns(sources, options, &[])
}

/// 与 study_all_inputs 相同，但把 -I 的忽略正则传给 study 与各输入游标。
pub fn study_all_inputs_with_patterns(
    sources: Vec<InputSource>,
    options: &StudyOptions,
    ignore: &[regex::bytes::Regex],
) -> StudiedInputs {
    let names = nick_names(sources.len());
    let mut items = vec![Item::sentinel()];
    let mut inputs = Vec::with_capacity(sources.len());
    for (index, source) in sources.into_iter().enumerate() {
        let first_item = items.len();
        let (file_items, reported) = study_bytes_counted(&source.data, options, ignore);
        items.extend(file_items);
        let item_limit = items.len();
        items.push(Item::sentinel());
        let mut buffer = InputBuffer::new(source.data, first_item);
        buffer.item_limit = item_limit;
        buffer.reported_items = reported;
        buffer.file_name = source.file_name;
        buffer.nick_name = names[index].clone();
        buffer.ignore = ignore.to_vec();
        inputs.push(buffer);
    }
    if super::debugging() {
        let snapshot: Vec<super::DebugInput> = inputs
            .iter()
            .map(|input| super::DebugInput {
                file_name: input.file_name.clone(),
                first_item: input.first_item,
                item_limit: input.item_limit,
                nick_name: input.nick_name.clone(),
            })
            .collect();
        *super::DEBUG_INPUTS.lock().expect("debug inputs") = snapshot;
    }

    StudiedInputs { items, inputs }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mdiff::ItemType;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "wdiff-mdiff-input-{}-{}.txt",
            std::process::id(),
            tag
        ))
    }

    #[test]
    fn nick_names_match_upstream_convention() {
        assert_eq!(nick_names(2), vec![b"-".to_vec(), b"+".to_vec()]);
        assert_eq!(
            nick_names(3),
            vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()]
        );
        assert_eq!(nick_names(1), vec![b"a".to_vec()]);
        let many = nick_names(28);
        assert_eq!(many[0], b"aa".to_vec());
        assert_eq!(many[25], b"az".to_vec());
        assert_eq!(many[26], b"ba".to_vec());
    }

    #[test]
    fn study_all_inputs_places_sentinels_and_ranges() {
        let sources = vec![
            InputSource {
                file_name: "one.txt".to_string(),
                data: b"a\n".to_vec(),
            },
            InputSource {
                file_name: "two.txt".to_string(),
                data: b"b\nc\n".to_vec(),
            },
        ];
        let studied = study_all_inputs(sources, &StudyOptions::default());
        assert_eq!(studied.items.len(), 6);
        assert_eq!(studied.items[0].ty, ItemType::Sentinel);
        assert_eq!(studied.items[2].ty, ItemType::Sentinel);
        assert_eq!(studied.items[5].ty, ItemType::Sentinel);
        assert_eq!(studied.inputs[0].first_item, 1);
        assert_eq!(studied.inputs[0].item_limit, 2);
        assert_eq!(studied.inputs[1].first_item, 3);
        assert_eq!(studied.inputs[1].item_limit, 5);
        assert_eq!(studied.inputs[0].file_name, "one.txt");
        assert_eq!(studied.inputs[1].nick_name, b"+".to_vec());
    }

    #[test]
    fn read_input_accepts_regular_files_and_stdin() {
        let path = temp_path("regular");
        std::fs::write(&path, b"hello\n").unwrap();
        let mut stdin_used = false;
        let source = read_input(path.to_str().unwrap(), b"", &mut stdin_used).unwrap();
        assert_eq!(source.data, b"hello\n");
        assert!(!stdin_used);
        std::fs::remove_file(&path).ok();

        let source = read_input("-", b"stdin data", &mut stdin_used).unwrap();
        assert_eq!(source.file_name, "<stdin>");
        assert_eq!(source.data, b"stdin data");
        assert!(stdin_used);
    }

    #[test]
    fn read_input_rejects_second_stdin() {
        let mut stdin_used = false;
        read_input("", b"", &mut stdin_used).unwrap();
        assert!(matches!(
            read_input("-", b"", &mut stdin_used),
            Err(InputError::OnlyOneStdin)
        ));
    }

    #[test]
    fn read_input_rejects_directories() {
        let mut stdin_used = false;
        let directory = std::env::temp_dir();
        assert!(matches!(
            read_input(directory.to_str().unwrap(), b"", &mut stdin_used),
            Err(InputError::DirectoryNotSupported)
        ));
    }

    #[test]
    fn read_input_reports_missing_files() {
        let path = temp_path("missing");
        std::fs::remove_file(&path).ok();
        let mut stdin_used = false;
        match read_input(path.to_str().unwrap(), b"", &mut stdin_used) {
            Err(InputError::Io { file_name, source }) => {
                assert_eq!(file_name, path.to_str().unwrap());
                assert_eq!(source.kind(), io::ErrorKind::NotFound);
            }
            other => panic!("unexpected result: {:?}", other),
        }
    }
}
