//! 强调输出与终端模式。
//!
//! 对应 upstream/wdiff-1.2.3/src/wdiff.c 的 initialize_strings、
//! start_of_delete、end_of_delete、start_of_insert、end_of_insert，
//! 以及 copy_word 中的 overstrike 字符输出。
//!
//! 终端模式按 ADR-0003 映射为固定 ANSI 序列（不查询 termcap）：
//! us -> ESC[4m，ue -> ESC[24m，so -> ESC[1m，se -> ESC[22m。
//! 默认标记与用户 -w/-x/-y/-z 的叠加规则保持 C 版顺序：
//! 开始序列先终端后用户，结束序列先用户后终端。

use std::io::{self, Write};

/// 终端删除强调开始（termcap us）。
pub const TERM_DELETE_START: &[u8] = b"\x1b[4m";
/// 终端删除强调结束（termcap ue）。
pub const TERM_DELETE_END: &[u8] = b"\x1b[24m";
/// 终端插入强调开始（termcap so）。
pub const TERM_INSERT_START: &[u8] = b"\x1b[1m";
/// 终端插入强调结束（termcap se）。
pub const TERM_INSERT_END: &[u8] = b"\x1b[22m";

/// 字符属于哪一侧，对应 C 的 copy_mode。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyMode {
    Normal,
    Deleted,
    Inserted,
}

/// 强调配置与输出。
#[derive(Clone, Debug)]
pub struct Emphasis {
    /// -p / -l：用字符叠印表示强调。
    pub overstrike: bool,
    /// -l：less 模式（叠印空白时也重复字符）。
    pub overstrike_for_less: bool,
    /// -t / -K：使用终端序列。
    pub terminal: bool,
    /// -1：不显示左侧（删除）词。
    pub inhibit_left: bool,
    /// -2：不显示右侧（插入）词。
    pub inhibit_right: bool,
    /// -3：不显示公共词。
    pub inhibit_common: bool,
    pub user_delete_start: Option<String>,
    pub user_delete_end: Option<String>,
    pub user_insert_start: Option<String>,
    pub user_insert_end: Option<String>,
}

impl Default for Emphasis {
    fn default() -> Self {
        Self::new()
    }
}

impl Emphasis {
    pub fn new() -> Self {
        Self {
            overstrike: false,
            overstrike_for_less: false,
            terminal: false,
            inhibit_left: false,
            inhibit_right: false,
            inhibit_common: false,
            user_delete_start: None,
            user_delete_end: None,
            user_insert_start: None,
            user_insert_end: None,
        }
    }

    /// 对应 initialize_strings 的默认标记逻辑。
    ///
    /// 未用 -p/-l 且终端序列与用户序列都为空时，才补上 [- -] {+ +}。
    pub fn apply_defaults(&mut self) {
        if self.overstrike {
            return;
        }
        if !self.terminal {
            if self.user_delete_start.is_none() {
                self.user_delete_start = Some("[-".to_string());
            }
            if self.user_delete_end.is_none() {
                self.user_delete_end = Some("-]".to_string());
            }
            if self.user_insert_start.is_none() {
                self.user_insert_start = Some("{+".to_string());
            }
            if self.user_insert_end.is_none() {
                self.user_insert_end = Some("+}".to_string());
            }
        }
    }

    /// C 版四个 start/end 函数开头的统一抑制判断。
    fn suppressed(&self) -> bool {
        self.inhibit_common && (self.inhibit_right || self.inhibit_left)
    }

    pub fn start_delete<W: Write>(&self, out: &mut W) -> io::Result<()> {
        if self.suppressed() {
            return Ok(());
        }
        if self.terminal {
            out.write_all(TERM_DELETE_START)?;
        }
        if let Some(text) = &self.user_delete_start {
            out.write_all(text.as_bytes())?;
        }
        Ok(())
    }

    pub fn end_delete<W: Write>(&self, out: &mut W) -> io::Result<()> {
        if self.suppressed() {
            return Ok(());
        }
        if let Some(text) = &self.user_delete_end {
            out.write_all(text.as_bytes())?;
        }
        if self.terminal {
            out.write_all(TERM_DELETE_END)?;
        }
        Ok(())
    }

    pub fn start_insert<W: Write>(&self, out: &mut W) -> io::Result<()> {
        if self.suppressed() {
            return Ok(());
        }
        if self.terminal {
            out.write_all(TERM_INSERT_START)?;
        }
        if let Some(text) = &self.user_insert_start {
            out.write_all(text.as_bytes())?;
        }
        Ok(())
    }

    pub fn end_insert<W: Write>(&self, out: &mut W) -> io::Result<()> {
        if self.suppressed() {
            return Ok(());
        }
        if let Some(text) = &self.user_insert_end {
            out.write_all(text.as_bytes())?;
        }
        if self.terminal {
            out.write_all(TERM_INSERT_END)?;
        }
        Ok(())
    }

    /// 输出一个词内字节；对应 copy_word 中 overstrike 分支。
    pub fn write_word_byte<W: Write>(
        &self,
        out: &mut W,
        mode: CopyMode,
        byte: u8,
    ) -> io::Result<()> {
        if !self.overstrike {
            return out.write_all(&[byte]);
        }
        match mode {
            CopyMode::Normal => out.write_all(&[byte]),
            CopyMode::Deleted => {
                out.write_all(b"_")?;
                // C 版避免给下划线自身加下划线。
                if byte != b'_' {
                    out.write_all(&[b'\x08', byte])?;
                }
                Ok(())
            }
            CopyMode::Inserted => out.write_all(&[byte, b'\x08', byte]),
        }
    }

    /// 输出一个非换行空白字节；less 模式下叠印，否则原样。
    ///
    /// 换行处的中断/恢复由管线（P2）负责，不在此处理。
    pub fn write_whitespace_byte<W: Write>(
        &self,
        out: &mut W,
        mode: CopyMode,
        byte: u8,
    ) -> io::Result<()> {
        if mode != CopyMode::Normal && self.overstrike_for_less {
            out.write_all(&[byte, b'\x08', byte])
        } else {
            out.write_all(&[byte])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(
        emphasis: &Emphasis,
        action: impl Fn(&Emphasis, &mut Vec<u8>) -> io::Result<()>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        action(emphasis, &mut out).expect("write");
        out
    }

    #[test]
    fn defaults_are_bracket_markers() {
        let mut emphasis = Emphasis::new();
        emphasis.apply_defaults();
        assert_eq!(render(&emphasis, |e, out| e.start_delete(out)), b"[-");
        assert_eq!(render(&emphasis, |e, out| e.end_delete(out)), b"-]");
        assert_eq!(render(&emphasis, |e, out| e.start_insert(out)), b"{+");
        assert_eq!(render(&emphasis, |e, out| e.end_insert(out)), b"+}");
    }

    #[test]
    fn overstrike_suppresses_default_markers() {
        let mut emphasis = Emphasis::new();
        emphasis.overstrike = true;
        emphasis.apply_defaults();
        assert_eq!(emphasis.user_delete_start, None);
        assert_eq!(render(&emphasis, |e, out| e.start_delete(out)), b"");
    }

    #[test]
    fn terminal_markers_use_ansi_mapping() {
        let mut emphasis = Emphasis::new();
        emphasis.terminal = true;
        emphasis.apply_defaults();
        assert_eq!(emphasis.user_delete_start, None);
        assert_eq!(render(&emphasis, |e, out| e.start_delete(out)), b"\x1b[4m");
        assert_eq!(render(&emphasis, |e, out| e.end_delete(out)), b"\x1b[24m");
        assert_eq!(render(&emphasis, |e, out| e.start_insert(out)), b"\x1b[1m");
        assert_eq!(render(&emphasis, |e, out| e.end_insert(out)), b"\x1b[22m");
    }

    #[test]
    fn terminal_then_user_start_and_reverse_for_end() {
        let mut emphasis = Emphasis::new();
        emphasis.terminal = true;
        emphasis.user_delete_start = Some("[".to_string());
        emphasis.user_delete_end = Some("]".to_string());
        assert_eq!(render(&emphasis, |e, out| e.start_delete(out)), b"\x1b[4m[");
        assert_eq!(render(&emphasis, |e, out| e.end_delete(out)), b"]\x1b[24m");
    }

    #[test]
    fn inhibit_logic_matches_upstream() {
        let mut emphasis = Emphasis::new();
        emphasis.apply_defaults();
        emphasis.inhibit_common = true;
        emphasis.inhibit_left = true;
        assert!(render(&emphasis, |e, out| e.start_delete(out)).is_empty());
        assert!(render(&emphasis, |e, out| e.start_insert(out)).is_empty());
        emphasis.inhibit_left = false;
        assert_eq!(render(&emphasis, |e, out| e.start_delete(out)), b"[-");
    }

    #[test]
    fn overstrike_deleted_byte() {
        let mut emphasis = Emphasis::new();
        emphasis.overstrike = true;
        assert_eq!(
            render(&emphasis, |e, out| e.write_word_byte(
                out,
                CopyMode::Deleted,
                b'a'
            )),
            b"_\x08a"
        );
        // 下划线自身不再叠印。
        assert_eq!(
            render(&emphasis, |e, out| e.write_word_byte(
                out,
                CopyMode::Deleted,
                b'_'
            )),
            b"_"
        );
    }

    #[test]
    fn overstrike_inserted_byte() {
        let mut emphasis = Emphasis::new();
        emphasis.overstrike = true;
        assert_eq!(
            render(&emphasis, |e, out| e.write_word_byte(
                out,
                CopyMode::Inserted,
                b'a'
            )),
            b"a\x08a"
        );
    }

    #[test]
    fn overstrike_less_whitespace() {
        let mut emphasis = Emphasis::new();
        emphasis.overstrike_for_less = true;
        assert_eq!(
            render(&emphasis, |e, out| e.write_whitespace_byte(
                out,
                CopyMode::Deleted,
                b' '
            )),
            b" \x08 "
        );
        assert_eq!(
            render(&emphasis, |e, out| e.write_whitespace_byte(
                out,
                CopyMode::Normal,
                b' '
            )),
            b" "
        );
    }
}
