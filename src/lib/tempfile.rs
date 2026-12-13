//! 临时文件：对应上游 create_template_filename / mkstemp 的语义。
//!
//! - 目录选择顺序与 C 一致：TMPDIR（必须是目录）、/tmp。
//! - 文件名为 wdiff.XXXXXX 形式的唯一名；Unix 下权限 0600。
//! - TempPath 在 Drop 时删除文件；AnonymousFile 创建后立即 unlink，
//!   只保留打开的文件描述符（与 split_diff 的做法一致）。

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 选择临时目录；对应 create_template_filename 的探测顺序。
pub fn temp_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("TMPDIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }
    let fallback = PathBuf::from("/tmp");
    if fallback.is_dir() {
        return Some(fallback);
    }
    None
}

fn seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    nanos ^ pid.rotate_left(17) ^ counter.rotate_left(31) ^ 0x9e37_79b9_7f4a_7c15
}

fn random_suffix() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut state = seed();
    if state == 0 {
        state = 1;
    }
    let mut suffix = String::with_capacity(6);
    for _ in 0..6 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        suffix.push(ALPHABET[(state % ALPHABET.len() as u64) as usize] as char);
    }
    suffix
}

fn open_exclusive(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// 有名字的临时文件；Drop 时删除。
pub struct TempPath {
    path: PathBuf,
}

impl TempPath {
    /// 创建一个唯一命名的临时文件。
    pub fn create() -> io::Result<(TempPath, File)> {
        let directory = temp_dir().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no suitable temporary directory exists",
            )
        })?;
        for _ in 0..1000 {
            let path = directory.join(format!("wdiff.{}", random_suffix()));
            match open_exclusive(&path) {
                Ok(file) => return Ok((TempPath { path }, file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create a unique temporary file",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// 创建后立即 unlink 的临时文件；保留打开的文件描述符。
pub struct AnonymousFile {
    file: File,
    #[cfg(not(unix))]
    path: Option<PathBuf>,
}

impl AnonymousFile {
    pub fn create() -> io::Result<Self> {
        let (temp, file) = TempPath::create()?;
        let path = temp.path().to_path_buf();
        match fs::remove_file(&path) {
            Ok(()) => Ok(Self {
                file,
                #[cfg(not(unix))]
                path: None,
            }),
            Err(error) => {
                // 非 Unix 平台常见：打开中的文件不能删除；保留路径由 Drop 清理。
                #[cfg(unix)]
                {
                    Err(error)
                }
                #[cfg(not(unix))]
                {
                    let _ = error;
                    Ok(Self {
                        file,
                        path: Some(path),
                    })
                }
            }
        }
    }

    pub fn file_mut(&mut self) -> &mut File {
        &mut self.file
    }
}

#[cfg(not(unix))]
impl Drop for AnonymousFile {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    #[test]
    fn named_temp_is_unique_and_removed_on_drop() {
        let (first, mut first_file) = TempPath::create().expect("create first");
        let (second, _second_file) = TempPath::create().expect("create second");
        assert_ne!(first.path(), second.path());
        first_file.write_all(b"hello").expect("write");
        first_file.seek(SeekFrom::Start(0)).expect("seek");
        let mut text = String::new();
        first_file.read_to_string(&mut text).expect("read");
        assert_eq!(text, "hello");
        let path = first.path().to_path_buf();
        drop(first);
        assert!(!path.exists());
    }

    #[test]
    fn anonymous_file_supports_read_write_seek() {
        let mut anonymous = AnonymousFile::create().expect("create");
        anonymous.file_mut().write_all(b"data").expect("write");
        anonymous.file_mut().seek(SeekFrom::Start(0)).expect("seek");
        let mut text = String::new();
        anonymous
            .file_mut()
            .read_to_string(&mut text)
            .expect("read");
        assert_eq!(text, "data");
    }
}
