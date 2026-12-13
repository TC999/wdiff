//! mdiff 的输出基础设施：强调、边距与逐行/逐词复制。
//!
//! 对应 upstream/wdiff-1.2.3/src/mdiff.c 的以下部分：
//! enum emphasis、set_emphasis、push_emphasis/pop_emphasis、
//! output_characters（2321–2660）、initialize_strings（2336）、
//! start_of_emphasis/end_of_emphasis（2661–2716），以及
//! make_margin 与 skip_*/copy_*（2812–3062）。
//!
//! 终端强调按 ADR-0003 映射为固定 ANSI 序列，不查询 termcap；
//! find_termcap 为假时输出用户字符串（[-/-] 与 {+/+}）。

use std::io::{self, Write};

use crate::emphasis::{TERM_DELETE_END, TERM_DELETE_START, TERM_INSERT_END, TERM_INSERT_START};

use super::{is_space, real_member_size, Clustering, Item};

/// 强调状态；对应 C 的 enum emphasis。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Emphasis {
    /// 无强调。
    #[default]
    Straight,
    /// 下划线（删除/前几个输入文件）。
    Underlined,
    /// 加粗（插入/最后一个输入文件）。
    Bold,
}

/// 左边距形态；对应 C 的 enum margin_mode。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginMode {
    /// 不输出边距。
    Empty,
    /// 输出 nick_name 加当前 item 序号（-V）。
    Location,
    /// 输出与 nick_name 等宽的竖线。
    Filler,
    /// 输出文件名短名。
    File,
}

/// 一个输入的强调字符串；对应 C 的 input->term_start/term_stop 与
/// input->user_start/user_stop。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputEmphasis {
    pub term_start: Option<Vec<u8>>,
    pub term_stop: Option<Vec<u8>>,
    pub user_start: Option<Vec<u8>>,
    pub user_stop: Option<Vec<u8>>,
}

/// 输出层使用的选项子集；对应 C 中的同名全局变量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputOptions {
    pub overstrike: bool,
    pub overstrike_for_less: bool,
    pub expand_tabs: bool,
    pub initial_tab: bool,
    pub word_mode: bool,
    pub avoid_wraps: bool,
    pub find_termcap: bool,
}

/// 输出状态：输出目标、选项、当前强调与列计数。
///
/// C 版使用全局 output_file/current_emphasis/column，这里集中到一个
/// 结构体，便于测试与后续把 stdout/pager 作为 Writer 注入。
pub struct OutputState<W: Write> {
    pub out: W,
    pub overstrike: bool,
    pub overstrike_for_less: bool,
    pub expand_tabs: bool,
    pub initial_tab: bool,
    pub word_mode: bool,
    pub avoid_wraps: bool,
    pub find_termcap: bool,
    current_emphasis: Emphasis,
    emphasis_stack: Vec<Emphasis>,
    column: usize,
}

/// 强调栈容量；对应 C 的 EMPHASIS_STACK_LENGTH。
const EMPHASIS_STACK_LENGTH: usize = 1;

impl<W: Write> OutputState<W> {
    pub fn new(out: W, options: OutputOptions) -> Self {
        Self {
            out,
            overstrike: options.overstrike,
            overstrike_for_less: options.overstrike_for_less,
            expand_tabs: options.expand_tabs,
            initial_tab: options.initial_tab,
            word_mode: options.word_mode,
            avoid_wraps: options.avoid_wraps,
            find_termcap: options.find_termcap,
            current_emphasis: Emphasis::Straight,
            emphasis_stack: Vec::new(),
            column: 0,
        }
    }

    /// 当前强调；对应 C 的 current_emphasis。
    pub fn current_emphasis(&self) -> Emphasis {
        self.current_emphasis
    }

    /// 输出一段字符，受当前强调与 overstrike/TAB 展开影响。
    /// 对应 C 的 output_characters。
    pub fn output_characters(&mut self, string: &[u8], expand: bool) -> io::Result<()> {
        if self.overstrike || expand {
            for &byte in string {
                match byte {
                    b'\n' | b'\r' | 0x0b | 0x0c => {
                        self.out.write_all(&[byte])?;
                        self.column = 0;
                    }
                    b'\x08' => {
                        self.out.write_all(b"\x08")?;
                        if self.column > 0 {
                            self.column -= 1;
                        }
                    }
                    b'\t' => {
                        if expand {
                            loop {
                                self.strike_tab()?;
                                self.column += 1;
                                if self.column % 8 == 0 {
                                    break;
                                }
                            }
                        } else {
                            self.out.write_all(b"\t")?;
                        }
                    }
                    b' ' => {
                        self.strike_space()?;
                        self.column += 1;
                    }
                    b'_' if self.overstrike_for_less
                        && self.current_emphasis == Emphasis::Underlined =>
                    {
                        // 在 less 中再次叠加下划线会显示为加粗。
                        self.out.write_all(b"_")?;
                        self.column += 1;
                    }
                    other => {
                        self.strike_character(other)?;
                        self.column += 1;
                    }
                }
            }
        } else {
            self.out.write_all(string)?;
        }
        Ok(())
    }

    /// 输出一个展开的 TAB；对应 C 的 case '\t' 展开分支。
    fn strike_tab(&mut self) -> io::Result<()> {
        if !self.overstrike {
            self.out.write_all(b" ")?;
            return Ok(());
        }
        match self.current_emphasis {
            Emphasis::Straight => self.out.write_all(b" ")?,
            Emphasis::Underlined => {
                self.out.write_all(b"_")?;
                if self.overstrike_for_less {
                    self.out.write_all(b"\x08 ")?;
                }
            }
            Emphasis::Bold => {
                // 保留 C 版行为：加粗时输出原字符（TAB）。
                self.out.write_all(b"\t")?;
                if self.overstrike_for_less {
                    self.out.write_all(b"\x08 ")?;
                }
            }
        }
        Ok(())
    }

    /// 输出一个空格；对应 C 的 case ' '。
    fn strike_space(&mut self) -> io::Result<()> {
        if !self.overstrike {
            self.out.write_all(b" ")?;
            return Ok(());
        }
        match self.current_emphasis {
            Emphasis::Straight => self.out.write_all(b" ")?,
            Emphasis::Underlined => {
                self.out.write_all(b"_")?;
                if self.overstrike_for_less {
                    self.out.write_all(b"\x08 ")?;
                }
            }
            Emphasis::Bold => {
                self.out.write_all(b" ")?;
                if self.overstrike_for_less {
                    self.out.write_all(b"\x08 ")?;
                }
            }
        }
        Ok(())
    }

    /// 输出一个普通字符；对应 C 的 default 分支。
    fn strike_character(&mut self, byte: u8) -> io::Result<()> {
        if !self.overstrike {
            self.out.write_all(&[byte])?;
            return Ok(());
        }
        match self.current_emphasis {
            Emphasis::Straight => self.out.write_all(&[byte])?,
            Emphasis::Underlined => {
                self.out.write_all(b"_")?;
                self.out.write_all(b"\x08")?;
                self.out.write_all(&[byte])?;
            }
            Emphasis::Bold => {
                self.out.write_all(&[byte])?;
                self.out.write_all(b"\x08")?;
                self.out.write_all(&[byte])?;
            }
        }
        Ok(())
    }

    /// 切换当前强调；对应 C 的 set_emphasis。
    fn set_emphasis(&mut self, emphasis: Emphasis) -> io::Result<()> {
        if self.find_termcap {
            match (self.current_emphasis, emphasis) {
                (Emphasis::Straight, Emphasis::Underlined) => {
                    self.out.write_all(TERM_DELETE_START)?
                }
                (Emphasis::Straight, Emphasis::Bold) => self.out.write_all(TERM_INSERT_START)?,
                (Emphasis::Underlined, Emphasis::Straight) => {
                    self.out.write_all(TERM_DELETE_END)?
                }
                (Emphasis::Underlined, Emphasis::Bold) => {
                    self.out.write_all(TERM_DELETE_END)?;
                    self.out.write_all(TERM_INSERT_START)?;
                }
                (Emphasis::Bold, Emphasis::Straight) => self.out.write_all(TERM_INSERT_END)?,
                (Emphasis::Bold, Emphasis::Underlined) => {
                    self.out.write_all(TERM_INSERT_END)?;
                    self.out.write_all(TERM_DELETE_START)?;
                }
                _ => {}
            }
        }
        self.current_emphasis = emphasis;
        Ok(())
    }

    /// 压入当前强调并切换；对应 C 的 push_emphasis。
    pub fn push_emphasis(&mut self, emphasis: Emphasis) -> io::Result<()> {
        debug_assert!(self.emphasis_stack.len() < EMPHASIS_STACK_LENGTH);
        self.emphasis_stack.push(self.current_emphasis);
        self.set_emphasis(emphasis)
    }

    /// 恢复上一强调；对应 C 的 pop_emphasis。
    pub fn pop_emphasis(&mut self) -> io::Result<()> {
        debug_assert!(!self.emphasis_stack.is_empty());
        if let Some(previous) = self.emphasis_stack.pop() {
            self.set_emphasis(previous)?;
        }
        Ok(())
    }

    /// 开始强调并输出前缀；对应 C 的 start_of_emphasis。
    pub fn start_of_emphasis(
        &mut self,
        input: &InputEmphasis,
        emphasis: Emphasis,
    ) -> io::Result<()> {
        debug_assert_eq!(self.current_emphasis, Emphasis::Straight);
        if let Some(term) = &input.term_start {
            self.out.write_all(term)?;
        }
        if let Some(user) = &input.user_start {
            self.out.write_all(user)?;
        }
        self.current_emphasis = emphasis;
        Ok(())
    }

    /// 结束强调并输出后缀；对应 C 的 end_of_emphasis。
    pub fn end_of_emphasis(&mut self, input: &InputEmphasis) -> io::Result<()> {
        debug_assert_ne!(self.current_emphasis, Emphasis::Straight);
        if let Some(user) = &input.user_stop {
            self.out.write_all(user)?;
        }
        if let Some(term) = &input.term_stop {
            self.out.write_all(term)?;
        }
        self.current_emphasis = Emphasis::Straight;
        Ok(())
    }

    /// 输出边距；对应 C 的 make_margin。
    pub fn make_margin(&mut self, input: &MarginInput<'_>, margin: MarginMode) -> io::Result<()> {
        let buffer: Vec<u8> = match margin {
            MarginMode::Empty => return Ok(()),
            MarginMode::Location => {
                let mut buffer = input.nick_name.to_vec();
                buffer
                    .extend_from_slice((input.item - input.first_item + 1).to_string().as_bytes());
                buffer
            }
            MarginMode::Filler => vec![b'|'; input.nick_name.len().saturating_sub(1)],
            MarginMode::File => input.nick_name.to_vec(),
        };
        if self.word_mode {
            self.push_emphasis(Emphasis::Underlined)?;
            self.output_characters(&buffer, false)?;
            self.pop_emphasis()?;
            self.out
                .write_all(if self.initial_tab { b"\t" } else { b" " })?;
        } else {
            self.push_emphasis(Emphasis::Straight)?;
            self.output_characters(&buffer, false)?;
            self.out
                .write_all(if self.initial_tab { b"\t" } else { b" " })?;
            self.pop_emphasis()?;
        }
        Ok(())
    }
}

/// make_margin 需要的输入字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarginInput<'a> {
    pub nick_name: &'a [u8],
    pub item: usize,
    pub first_item: usize,
}

/// 为各输入设置默认强调字符串；对应 C 的 initialize_strings。
///
/// 除最后一个输入外使用下划线（[- 与 -]），最后一个输入使用加粗
/// （{+ 与 +}）。find_termcap 为真时改用 ADR-0003 的 ANSI 序列，
/// 此时不设置用户字符串；overstrike 为真时也不设置用户字符串。
pub fn initialize_strings(inputs: &mut [InputEmphasis], overstrike: bool, find_termcap: bool) {
    let (underline_start, underline_stop, bold_start, bold_stop) = if find_termcap {
        (
            Some(TERM_DELETE_START.to_vec()),
            Some(TERM_DELETE_END.to_vec()),
            Some(TERM_INSERT_START.to_vec()),
            Some(TERM_INSERT_END.to_vec()),
        )
    } else {
        (None, None, None, None)
    };
    let Some((last, others)) = inputs.split_last_mut() else {
        return;
    };
    for input in others {
        input.term_start = underline_start.clone();
        input.term_stop = underline_stop.clone();
        if !overstrike {
            if input.term_start.is_none() && input.user_start.is_none() {
                input.user_start = Some(b"[-".to_vec());
            }
            if input.term_stop.is_none() && input.user_stop.is_none() {
                input.user_stop = Some(b"-]".to_vec());
            }
        }
    }
    last.term_start = bold_start;
    last.term_stop = bold_stop;
    if !overstrike {
        if last.term_start.is_none() && last.user_start.is_none() {
            last.user_start = Some(b"{+".to_vec());
        }
        if last.term_stop.is_none() && last.user_stop.is_none() {
            last.user_stop = Some(b"+}".to_vec());
        }
    }
}

/// 内存中的输入文件与读取游标；对应 C 的 memory_copy 读取路径。
///
/// C 的 struct input 同时承载文件名、stat、输出字符串等；这里只保留
/// skip/copy 与边距所需的字段，其余由调用方持有。
pub struct InputBuffer {
    data: Vec<u8>,
    line_start: usize,
    line_limit: usize,
    cursor: Option<usize>,
    pub item: usize,
    pub first_item: usize,
    pub nick_name: Vec<u8>,
    pub emphasis: InputEmphasis,
}

impl InputBuffer {
    pub fn new(data: Vec<u8>, first_item: usize) -> Self {
        Self {
            data,
            line_start: 0,
            line_limit: 0,
            cursor: None,
            item: first_item,
            first_item,
            nick_name: Vec::new(),
            emphasis: InputEmphasis::default(),
        }
    }

    /// 当前行（含行尾换行）；对应 C 的 input->line 到 input->limit。
    pub fn line(&self) -> &[u8] {
        &self.data[self.line_start..self.line_limit]
    }

    /// 当前行的绝对游标。
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// 读取下一行；对应 C 的 input_line。
    pub fn input_line(&mut self) {
        let start = self.line_limit;
        let mut end = start;
        while end < self.data.len() && self.data[end] != b'\n' {
            end += 1;
        }
        if end < self.data.len() {
            end += 1;
            self.cursor = Some(start);
        } else if end == start {
            self.cursor = None;
        } else {
            self.cursor = Some(start);
        }
        self.line_start = start;
        self.line_limit = end;
    }

    /// 读取下一行（没有忽略正则时的 input_character_helper）。
    fn input_character_helper(&mut self) {
        self.input_line();
    }

    /// 前进一个字符，行尾时读取下一行；对应 C 的 input_character。
    pub fn input_character(&mut self) {
        if let Some(cursor) = self.cursor {
            self.cursor = Some(cursor + 1);
            if self.cursor == Some(self.line_limit) {
                self.input_character_helper();
            }
        }
    }

    fn margin_input(&self) -> MarginInput<'_> {
        MarginInput {
            nick_name: &self.nick_name,
            item: self.item,
            first_item: self.first_item,
        }
    }

    /// 跳过一行；对应 C 的 skip_line_item。
    pub fn skip_line_item(&mut self) {
        self.input_line();
        debug_assert!(self.cursor.is_some());
        self.item += 1;
    }

    /// 复制一行；对应 C 的 copy_line_item。
    pub fn copy_line_item<W: Write>(
        &mut self,
        out: &mut OutputState<W>,
        margin: MarginMode,
    ) -> io::Result<()> {
        self.input_line();
        debug_assert!(self.cursor.is_some());
        out.make_margin(&self.margin_input(), margin)?;
        let expand = out.expand_tabs;
        let line = self.line().to_vec();
        out.output_characters(&line, expand)?;
        self.item += 1;
        Ok(())
    }

    /// 跳过空白；对应 C 的 skip_whitespace。
    pub fn skip_whitespace(&mut self) {
        while let Some(cursor) = self.cursor {
            if !is_space(self.data[cursor]) {
                break;
            }
            self.input_character();
        }
    }

    /// 复制空白，跨行时恢复强调并重画边距；对应 C 的 copy_whitespace。
    pub fn copy_whitespace<W: Write>(
        &mut self,
        out: &mut OutputState<W>,
        margin: MarginMode,
    ) -> io::Result<()> {
        debug_assert!(self.cursor.is_some());
        let mut string = self.cursor;
        let expand = out.expand_tabs;
        while let Some(cursor) = self.cursor {
            if !is_space(self.data[cursor]) {
                break;
            }
            self.cursor = Some(cursor + 1);
            if self.cursor == Some(self.line_limit) {
                if self.data[cursor] == b'\n' {
                    out.output_characters(&self.data[string.unwrap_or(cursor)..cursor], expand)?;
                    if out.avoid_wraps {
                        if let Some(stop) = &self.emphasis.user_stop {
                            out.out.write_all(stop)?;
                        }
                    }
                    if let Some(stop) = &self.emphasis.term_stop {
                        out.out.write_all(stop)?;
                    }
                    out.output_characters(&self.data[cursor..=cursor], expand)?;
                    out.make_margin(&self.margin_input(), margin)?;
                    if let Some(start) = &self.emphasis.term_start {
                        out.out.write_all(start)?;
                    }
                    if out.avoid_wraps {
                        if let Some(start) = &self.emphasis.user_start {
                            out.out.write_all(start)?;
                        }
                    }
                } else {
                    out.output_characters(&self.data[string.unwrap_or(cursor)..cursor], expand)?;
                }
                self.input_character_helper();
                string = self.cursor;
            }
        }
        if let (Some(cursor), Some(start)) = (self.cursor, string) {
            if cursor > start {
                out.output_characters(&self.data[start..cursor], expand)?;
            }
        }
        Ok(())
    }

    /// 跳过非空白词；对应 C 的 skip_word_item。
    pub fn skip_word_item(&mut self) {
        debug_assert!(self
            .cursor
            .map(|cursor| !is_space(self.data[cursor]))
            .unwrap_or(false));
        while let Some(cursor) = self.cursor {
            if is_space(self.data[cursor]) {
                break;
            }
            self.input_character();
        }
        self.item += 1;
    }

    /// 复制非空白词；对应 C 的 copy_word_item。
    pub fn copy_word_item<W: Write>(&mut self, out: &mut OutputState<W>) -> io::Result<()> {
        let Some(mut cursor) = self.cursor else {
            return Ok(());
        };
        debug_assert!(!is_space(self.data[cursor]));
        let start = cursor;
        while cursor < self.line_limit && !is_space(self.data[cursor]) {
            cursor += 1;
        }
        self.cursor = Some(cursor);
        let expand = out.expand_tabs;
        out.output_characters(&self.data[start..cursor], expand)?;
        if self.cursor == Some(self.line_limit) {
            self.input_character_helper();
        }
        self.item += 1;
        Ok(())
    }

    /// 跳过直到 item；对应 C 的 skip_until。
    pub fn skip_until<W: Write>(&mut self, out: &OutputState<W>, item: usize) -> io::Result<()> {
        debug_assert!(self.item <= item);
        if out.word_mode {
            while self.item < item {
                self.skip_whitespace();
                self.skip_word_item();
            }
        } else {
            while self.item < item {
                self.skip_line_item();
            }
        }
        Ok(())
    }

    /// 复制直到 item；对应 C 的 copy_until。
    pub fn copy_until<W: Write>(
        &mut self,
        out: &mut OutputState<W>,
        item: usize,
        margin: MarginMode,
    ) -> io::Result<()> {
        debug_assert!(self.item <= item);
        if out.word_mode {
            while self.item < item {
                self.copy_whitespace(out, margin)?;
                self.copy_word_item(out)?;
            }
        } else {
            while self.item < item {
                self.copy_line_item(out, margin)?;
            }
        }
        Ok(())
    }

    /// 跳过一个簇成员；对应 C 的 skip_member_proper。
    pub fn skip_member_proper<W: Write>(
        &mut self,
        out: &OutputState<W>,
        items: &[Item],
        clustering: &Clustering,
        member_index: usize,
    ) -> io::Result<()> {
        let member = clustering.members[member_index];
        debug_assert_eq!(self.item, member.first_item);
        self.skip_until(
            out,
            member.first_item + real_member_size(items, clustering, member_index),
        )
    }

    /// 复制一个簇成员；对应 C 的 copy_member_proper。
    pub fn copy_member_proper<W: Write>(
        &mut self,
        out: &mut OutputState<W>,
        items: &[Item],
        clustering: &Clustering,
        member_index: usize,
    ) -> io::Result<()> {
        let member = clustering.members[member_index];
        debug_assert_eq!(self.item, member.first_item);
        self.copy_until(
            out,
            member.first_item + real_member_size(items, clustering, member_index),
            MarginMode::Filler,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mdiff::{Cluster, Member};

    fn options() -> OutputOptions {
        OutputOptions::default()
    }

    #[test]
    fn plain_output_is_written_verbatim() {
        let mut state = OutputState::new(Vec::new(), options());
        state.output_characters(b"hello\n", false).unwrap();
        assert_eq!(state.out, b"hello\n");
    }

    #[test]
    fn overstrike_underlines_characters_and_spaces() {
        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                overstrike: true,
                ..options()
            },
        );
        state.push_emphasis(Emphasis::Underlined).unwrap();
        state.output_characters(b"a b", false).unwrap();
        state.pop_emphasis().unwrap();
        assert_eq!(state.out, b"_\x08a__\x08b");
    }

    #[test]
    fn overstrike_for_less_keeps_lone_underscore() {
        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                overstrike: true,
                overstrike_for_less: true,
                ..options()
            },
        );
        state.push_emphasis(Emphasis::Underlined).unwrap();
        state.output_characters(b"_", false).unwrap();
        state.pop_emphasis().unwrap();
        assert_eq!(state.out, b"_");
    }

    #[test]
    fn expand_tabs_uses_eight_column_stops() {
        let mut state = OutputState::new(Vec::new(), options());
        state.output_characters(b"a\tb", true).unwrap();
        assert_eq!(state.out, b"a       b");
    }

    #[test]
    fn initialize_strings_defaults_to_delete_and_insert_markers() {
        let mut inputs = vec![InputEmphasis::default(), InputEmphasis::default()];
        initialize_strings(&mut inputs, false, false);
        assert_eq!(inputs[0].user_start.as_deref(), Some(&b"[-"[..]));
        assert_eq!(inputs[0].user_stop.as_deref(), Some(&b"-]"[..]));
        assert_eq!(inputs[1].user_start.as_deref(), Some(&b"{+"[..]));
        assert_eq!(inputs[1].user_stop.as_deref(), Some(&b"+}"[..]));
        assert!(inputs[0].term_start.is_none());
    }

    #[test]
    fn initialize_strings_skips_user_markers_when_overstriking() {
        let mut inputs = vec![InputEmphasis::default(), InputEmphasis::default()];
        initialize_strings(&mut inputs, true, false);
        assert!(inputs[0].user_start.is_none());
        assert!(inputs[1].user_start.is_none());
    }

    #[test]
    fn initialize_strings_uses_ansi_when_termcap_is_requested() {
        let mut inputs = vec![InputEmphasis::default(), InputEmphasis::default()];
        initialize_strings(&mut inputs, false, true);
        assert_eq!(inputs[0].term_start.as_deref(), Some(TERM_DELETE_START));
        assert_eq!(inputs[0].term_stop.as_deref(), Some(TERM_DELETE_END));
        assert_eq!(inputs[1].term_start.as_deref(), Some(TERM_INSERT_START));
        assert_eq!(inputs[1].term_stop.as_deref(), Some(TERM_INSERT_END));
        assert!(inputs[0].user_start.is_none());
    }

    #[test]
    fn make_margin_supports_all_modes() {
        let margin = MarginInput {
            nick_name: b"ab",
            item: 3,
            first_item: 1,
        };
        let mut state = OutputState::new(Vec::new(), options());
        state.make_margin(&margin, MarginMode::Empty).unwrap();
        assert_eq!(state.out, b"");
        state.make_margin(&margin, MarginMode::Location).unwrap();
        assert_eq!(state.out, b"ab3 ");
        state.out.clear();
        state.make_margin(&margin, MarginMode::Filler).unwrap();
        assert_eq!(state.out, b"| ");
        state.out.clear();
        state.make_margin(&margin, MarginMode::File).unwrap();
        assert_eq!(state.out, b"ab ");
    }

    #[test]
    fn copy_and_skip_line_items_advance_items() {
        let mut buffer = InputBuffer::new(b"one\ntwo\n".to_vec(), 0);
        let mut state = OutputState::new(Vec::new(), options());
        buffer
            .copy_line_item(&mut state, MarginMode::Empty)
            .unwrap();
        buffer
            .copy_line_item(&mut state, MarginMode::Empty)
            .unwrap();
        assert_eq!(state.out, b"one\ntwo\n");
        assert_eq!(buffer.item, 2);
        buffer.input_line();
        assert_eq!(buffer.cursor(), None);
    }

    #[test]
    fn copy_whitespace_restores_line_boundaries() {
        let mut buffer = InputBuffer::new(b"a b\nc\n".to_vec(), 0);
        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                word_mode: true,
                ..options()
            },
        );
        buffer.input_line();
        buffer.copy_word_item(&mut state).unwrap();
        buffer
            .copy_whitespace(&mut state, MarginMode::Empty)
            .unwrap();
        buffer.copy_word_item(&mut state).unwrap();
        assert_eq!(state.out, b"a b");
        buffer
            .copy_whitespace(&mut state, MarginMode::Empty)
            .unwrap();
        assert_eq!(state.out, b"a b\n");
        assert_eq!(buffer.item, 2);
    }

    #[test]
    fn skip_until_stops_at_requested_item() {
        let mut buffer = InputBuffer::new(b"a\nb\nc\n".to_vec(), 0);
        let state = OutputState::new(Vec::new(), options());
        buffer.skip_until(&state, 2).unwrap();
        assert_eq!(buffer.item, 2);
        assert_eq!(buffer.line(), b"b\n");
    }

    #[test]
    fn start_and_end_emphasis_emit_user_markers() {
        let mut inputs = vec![InputEmphasis::default(), InputEmphasis::default()];
        initialize_strings(&mut inputs, false, false);
        let mut state = OutputState::new(Vec::new(), options());
        state
            .start_of_emphasis(&inputs[0], Emphasis::Underlined)
            .unwrap();
        state.output_characters(b"x", false).unwrap();
        state.end_of_emphasis(&inputs[0]).unwrap();
        assert_eq!(state.out, b"[-x-]");
        assert_eq!(state.current_emphasis(), Emphasis::Straight);
    }

    #[test]
    fn start_and_end_emphasis_emit_ansi_markers() {
        let mut inputs = vec![InputEmphasis::default(), InputEmphasis::default()];
        initialize_strings(&mut inputs, false, true);
        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                find_termcap: true,
                ..options()
            },
        );
        state.start_of_emphasis(&inputs[1], Emphasis::Bold).unwrap();
        state.output_characters(b"x", false).unwrap();
        state.end_of_emphasis(&inputs[1]).unwrap();
        let mut expected = Vec::new();
        expected.extend_from_slice(TERM_INSERT_START);
        expected.extend_from_slice(b"x");
        expected.extend_from_slice(TERM_INSERT_END);
        assert_eq!(state.out, expected);
    }

    #[test]
    fn copy_member_proper_copies_the_whole_member() {
        let items = vec![
            Item::sentinel(),
            Item::new(super::super::ItemType::Normal, 1),
            Item::sentinel(),
            Item::sentinel(),
            Item::new(super::super::ItemType::Normal, 1),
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
        let mut buffer = InputBuffer::new(b"x\ny\n".to_vec(), 1);
        buffer.nick_name = b"ab".to_vec();
        let mut state = OutputState::new(Vec::new(), options());
        buffer
            .copy_member_proper(&mut state, &items, &clustering, 0)
            .unwrap();
        assert_eq!(state.out, b"| x\n");
        assert_eq!(buffer.item, 2);
    }
}
