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

use super::{is_space, real_member_size, Clustering, Item, ItemType, Merging};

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
            // C 的 Filler 分支把 buffer 的最后一个字节清零后向左填充竖线，
            // nick_name 长度为 1 时 buffer[0] 未初始化，会输出栈垃圾字节。
            // 这里输出空串（随后统一追加空格），属于已登记的偏差。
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
    pub item_limit: usize,
    /// 有效 item 数（不含被 -I 忽略的行），对应 C 的 item_count。
    pub reported_items: usize,
    pub file_name: String,
    pub nick_name: Vec<u8>,
    pub emphasis: InputEmphasis,
    /// -I 的忽略正则；匹配行在跨行读取时跳过。
    pub ignore: Vec<regex::bytes::Regex>,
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
            item_limit: first_item,
            reported_items: 0,
            file_name: String::new(),
            nick_name: Vec::new(),
            emphasis: InputEmphasis::default(),
            ignore: Vec::new(),
        }
    }

    /// 回到文件开头；对应 C 的 open_input（memory_copy 路径）。
    pub fn rewind(&mut self) {
        self.line_start = 0;
        self.line_limit = 0;
        self.cursor = None;
        self.item = self.first_item;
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

    /// 读取下一行并跳过匹配忽略正则的行；对应 C 的 input_character_helper。
    fn input_character_helper(&mut self) {
        loop {
            self.input_line();
            if self.cursor.is_none() {
                break;
            }
            if !super::line_matches_ignored(&self.ignore, self.line()) {
                break;
            }
        }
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

/// 分隔线；对应 C 的 SEPARATOR_LINE。
const SEPARATOR_LINE: &[u8] =
    b"======================================================================";

/// 输出允许标志；对应 C 的 listing_allowed 与 common_listing_allowed。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListingAllowed {
    pub left: bool,
    pub right: bool,
    pub common: bool,
}

fn write_separator<W: Write>(out: &mut OutputState<W>) -> io::Result<()> {
    out.out.write_all(b"\n")?;
    out.out.write_all(SEPARATOR_LINE)?;
    out.out.write_all(b"\n")
}

fn write_word_stats(
    stats: &mut dyn Write,
    file_name: &str,
    total: usize,
    common: usize,
    isolated: usize,
    changed: usize,
    isolated_label: &str,
) -> io::Result<()> {
    let plural = if total == 1 { "" } else { "s" };
    write!(stats, "{}: {} word{}", file_name, total, plural)?;
    if total > 0 {
        let percent = |count: usize| format!("{:.0}", (count as f64) * 100.0 / (total as f64));
        write!(
            stats,
            "  {} {}% common  {} {}% {}  {} {}% changed",
            common,
            percent(common),
            isolated,
            percent(isolated),
            isolated_label,
            changed,
            percent(changed)
        )?;
    }
    stats.write_all(b"\n")
}

/// 由 item 编号找到输入文件与文件内序号；对应 C 的 get_reference。
fn get_reference(inputs: &[InputBuffer], number: usize) -> (usize, usize) {
    let mut index = 0usize;
    while index + 1 < inputs.len() && number > inputs[index].item_limit {
        index += 1;
    }
    (index, number - inputs[index].first_item + 1)
}

/// 输出前缀与 merging 组的成员说明；对应 C 的 explain_group。
#[allow(clippy::too_many_arguments)]
fn explain_group<W: Write>(
    out: &mut OutputState<W>,
    prefix: u8,
    merging_index: usize,
    limit: usize,
    items: &[Item],
    clustering: &Clustering,
    mergings: &[Merging],
    inputs: &[InputBuffer],
) -> io::Result<()> {
    let member = clustering.members[mergings[merging_index].member_number];
    let cluster = member.cluster;
    let first = clustering.clusters[cluster].first_member;
    let last = super::cluster_member_limit(clustering, cluster);
    out.out.write_all(&[prefix])?;
    for counter in first..last {
        let member = clustering.members[counter];
        let (input_index, number) = get_reference(inputs, member.first_item);
        let listed = (merging_index..limit).any(|cursor| mergings[cursor].member_number == counter);
        out.out.write_all(if listed { b" " } else { b" (" })?;
        out.out.write_all(&inputs[input_index].nick_name)?;
        write!(
            out.out,
            "{},{}",
            number,
            real_member_size(items, clustering, counter)
        )?;
        if !listed {
            out.out.write_all(b")")?;
        }
    }
    out.out.write_all(b"\n")
}

/// 正在并发列出的成员；对应 C 的 struct active。
struct Active {
    member: Option<usize>,
    remaining: i32,
}

/// 逐文件标注输出（-G）；对应 C 的 relist_annotated_files。
///
/// show_links 对应 -V；indirect 为 prepare_indirects 的完整结果（-G 不执行
/// prepare_mergings）。paginate 为真时每个文件调用一次 start_page（-l 的
/// pr -h 文件名），文件结束时调用 finish_page，且不输出 @@@ 头与换页符。
#[allow(clippy::too_many_arguments)]
pub fn relist_annotated_files<W: Write>(
    out: &mut OutputState<W>,
    items: &[Item],
    clustering: &Clustering,
    indirect: &[usize],
    inputs: &mut [InputBuffer],
    show_links: bool,
    paginate: bool,
    start_page: &mut dyn FnMut(&mut W, &str) -> io::Result<()>,
    finish_page: &mut dyn FnMut(&mut W) -> io::Result<()>,
) -> io::Result<()> {
    if super::debugging() {
        super::debug_write("\x0c\n");
    }
    let margin_mode = if show_links {
        MarginMode::Location
    } else {
        MarginMode::Empty
    };
    let mut cursor: Option<usize> = if indirect.is_empty() { None } else { Some(0) };
    let mut actives: Vec<Active> = Vec::new();
    let mut other_count = 0usize;

    for input_index in 0..inputs.len() {
        if paginate {
            start_page(&mut out.out, &inputs[input_index].file_name)?;
        } else {
            if input_index > 0 {
                out.out.write_all(b"\x0c\n")?;
            }
            out.out.write_all(b"@@@ ")?;
            out.out
                .write_all(inputs[input_index].file_name.as_bytes())?;
            out.out.write_all(b"\n")?;
        }

        inputs[input_index].rewind();
        if out.word_mode && inputs[input_index].item < inputs[input_index].item_limit {
            out.make_margin(&inputs[input_index].margin_input(), margin_mode)?;
            inputs[input_index].input_line();
        }

        while inputs[input_index].item < inputs[input_index].item_limit {
            if out.word_mode {
                inputs[input_index].copy_whitespace(out, margin_mode)?;
            }
            let item_index = inputs[input_index].item;

            // 检查是否有成员在这里开始。
            while let Some(cursor_index) = cursor {
                let member_index = indirect[cursor_index];
                let member = clustering.members[member_index];
                if member.first_item != inputs[input_index].item {
                    break;
                }
                let cluster = member.cluster;
                let first_member = clustering.clusters[cluster].first_member;
                let member_count = super::cluster_member_limit(clustering, cluster) - first_member;
                let ordinal = member_index.checked_sub(first_member + 1);

                // 找一个空闲的 active 槽，或追加一个。
                let active_index = if actives.is_empty() {
                    actives.push(Active {
                        member: None,
                        remaining: 0,
                    });
                    actives.len() - 1
                } else {
                    let mut candidate = actives.len();
                    for (counter, active) in actives.iter().enumerate() {
                        if active.member.is_none() {
                            candidate = counter;
                        }
                    }
                    if !out.word_mode {
                        for active in actives.iter().take(candidate) {
                            out.out
                                .write_all(if active.member.is_some() { b"|" } else { b" " })?;
                        }
                    }
                    if candidate == actives.len() {
                        actives.push(Active {
                            member: None,
                            remaining: 0,
                        });
                        actives.len() - 1
                    } else {
                        candidate
                    }
                };
                actives[active_index].member = Some(member_index);
                actives[active_index].remaining = clustering.clusters[cluster].item_count;

                // 指向前一个同簇成员。
                if let Some(previous) = ordinal {
                    let (reference_input, reference_number) = get_reference(
                        inputs,
                        clustering.members[first_member + previous].first_item,
                    );
                    if out.word_mode {
                        if show_links {
                            let mut buffer = Vec::new();
                            buffer.extend_from_slice(b"[");
                            buffer.push(b'A' + active_index as u8);
                            buffer.extend_from_slice(&inputs[reference_input].nick_name);
                            buffer.extend_from_slice(reference_number.to_string().as_bytes());
                            out.push_emphasis(Emphasis::Underlined)?;
                            out.output_characters(&buffer, false)?;
                            out.pop_emphasis()?;
                            out.out.write_all(b" ")?;
                        }
                    } else {
                        write!(out.out, ".-> [{}/{}] ", previous + 1, member_count)?;
                        let mut buffer = Vec::new();
                        buffer.extend_from_slice(&inputs[reference_input].nick_name);
                        buffer.extend_from_slice(reference_number.to_string().as_bytes());
                        out.push_emphasis(Emphasis::Underlined)?;
                        out.output_characters(&buffer, false)?;
                        out.pop_emphasis()?;
                        if reference_input != input_index {
                            write!(out.out, " ({})", inputs[reference_input].file_name)?;
                        }
                        out.out.write_all(b"\n")?;
                    }
                } else if out.word_mode {
                    if show_links {
                        let mut buffer = Vec::new();
                        buffer.extend_from_slice(b"[");
                        buffer.push(b'A' + active_index as u8);
                        out.push_emphasis(Emphasis::Underlined)?;
                        out.output_characters(&buffer, false)?;
                        out.pop_emphasis()?;
                        out.out.write_all(b" ")?;
                    }
                } else {
                    out.out.write_all(b".-\n")?;
                }

                // 出现在其他文件中的文本加粗。
                if super::active_elsewhere(
                    items,
                    clustering,
                    member_index,
                    super::InputRange {
                        first_item: inputs[input_index].first_item,
                        item_limit: inputs[input_index].item_limit,
                    },
                ) {
                    if other_count == 0 {
                        out.set_emphasis(Emphasis::Bold)?;
                    }
                    other_count += 1;
                }

                // 前进到下一个成员。
                cursor = if cursor_index + 1 < indirect.len() {
                    Some(cursor_index + 1)
                } else {
                    None
                };
            }

            // 列出该项本身。
            if out.word_mode {
                inputs[input_index].copy_word_item(out)?;
            } else {
                for active in actives.iter() {
                    out.out
                        .write_all(if active.member.is_some() { b"|" } else { b" " })?;
                }

                let mut counter = actives.len();
                if counter < 7 {
                    let mut buffer = Vec::new();
                    buffer.extend_from_slice(&inputs[input_index].nick_name);
                    buffer.extend_from_slice(
                        (inputs[input_index].item - inputs[input_index].first_item + 1)
                            .to_string()
                            .as_bytes(),
                    );
                    counter += buffer.len();
                    while counter < 7 {
                        out.out.write_all(b" ")?;
                        counter += 1;
                    }
                    out.push_emphasis(Emphasis::Underlined)?;
                    out.output_characters(&buffer[counter - 7..], false)?;
                    out.pop_emphasis()?;
                }

                out.out
                    .write_all(if out.initial_tab { b"\t" } else { b" " })?;
                inputs[input_index].copy_line_item(out, MarginMode::Empty)?;
            }

            // 检查是否有成员在这里结束。
            if actives.is_empty() {
                continue;
            }
            let mut active_index = actives.len();
            while active_index > 0 {
                active_index -= 1;
                if items[item_index].ty != ItemType::Normal {
                    continue;
                }
                actives[active_index].remaining -= 1;
                if actives[active_index].remaining != 0 {
                    continue;
                }

                let Some(active_member) = actives[active_index].member else {
                    continue;
                };
                let member = clustering.members[active_member];
                let cluster = member.cluster;
                let first_member = clustering.clusters[cluster].first_member;
                let member_count = super::cluster_member_limit(clustering, cluster) - first_member;
                let ordinal = active_member - first_member + 1;

                // 非词模式先画出此槽之前的竖线。
                if !out.word_mode {
                    for active in actives.iter().take(active_index) {
                        out.out
                            .write_all(if active.member.is_some() { b"|" } else { b" " })?;
                    }
                }

                if ordinal < member_count {
                    let (reference_input, reference_number) = get_reference(
                        inputs,
                        clustering.members[first_member + ordinal].first_item,
                    );
                    if out.word_mode {
                        if show_links {
                            out.out.write_all(b" ")?;
                            let mut buffer = Vec::new();
                            buffer.extend_from_slice(&inputs[reference_input].nick_name);
                            buffer.extend_from_slice(reference_number.to_string().as_bytes());
                            buffer.push(b'A' + active_index as u8);
                            buffer.extend_from_slice(b"]");
                            out.push_emphasis(Emphasis::Underlined)?;
                            out.output_characters(&buffer, false)?;
                            out.pop_emphasis()?;
                        }
                    } else {
                        write!(out.out, "\x60-> [{}/{}] ", ordinal + 1, member_count)?;
                        let mut buffer = Vec::new();
                        buffer.extend_from_slice(&inputs[reference_input].nick_name);
                        buffer.extend_from_slice(reference_number.to_string().as_bytes());
                        out.push_emphasis(Emphasis::Underlined)?;
                        out.output_characters(&buffer, false)?;
                        out.pop_emphasis()?;
                        if reference_input != input_index {
                            write!(out.out, " ({})", inputs[reference_input].file_name)?;
                        }
                        out.out.write_all(b"\n")?;
                    }
                } else if out.word_mode {
                    if show_links {
                        out.out.write_all(b" ")?;
                        let mut buffer = Vec::new();
                        buffer.push(b'A' + active_index as u8);
                        buffer.extend_from_slice(b"]");
                        out.push_emphasis(Emphasis::Underlined)?;
                        out.output_characters(&buffer, false)?;
                        out.pop_emphasis()?;
                    }
                } else {
                    out.out.write_all(b"\x60-\n")?;
                }

                // 不再出现在其他文件中的文本恢复正常。
                if super::active_elsewhere(
                    items,
                    clustering,
                    active_member,
                    super::InputRange {
                        first_item: inputs[input_index].first_item,
                        item_limit: inputs[input_index].item_limit,
                    },
                ) {
                    other_count -= 1;
                    if other_count == 0 {
                        out.set_emphasis(Emphasis::Straight)?;
                    }
                }

                // 尽可能收缩 active 数组。
                actives[active_index].member = None;
                if active_index + 1 == actives.len() {
                    while let Some(last) = actives.last() {
                        if last.member.is_some() {
                            break;
                        }
                        actives.pop();
                    }
                }
            }
        }

        debug_assert!(actives.is_empty());
        debug_assert_eq!(other_count, 0);

        if paginate {
            finish_page(&mut out.out)?;
        }
    }

    Ok(())
}

/// 行模式的合并列表（-C/-U）；对应 C 的 relist_merged_lines。
///
/// C 版接收 unified 与 crossed 参数但未使用，-C 与 -U 的输出相同；
/// 这里不保留未使用的参数。
pub fn relist_merged_lines<W: Write>(
    out: &mut OutputState<W>,
    items: &[Item],
    clustering: &Clustering,
    mergings: &[Merging],
    inputs: &mut [InputBuffer],
) -> io::Result<()> {
    if super::debugging() {
        super::debug_write("\x0c\n");
    }
    for input in inputs.iter_mut() {
        input.rewind();
    }

    let mut merging_index = 0usize;
    while merging_index < mergings.len() {
        let group_start = merging_index;
        let mut group_end = group_start + 1;
        while group_end < mergings.len() && !mergings[group_end].group_flag {
            group_end += 1;
        }

        // 输出成员之前的差异；交叉成员单独解释。
        for (offset, merging) in mergings[group_start..group_end].iter().enumerate() {
            let cursor = group_start + offset;
            let merging = *merging;
            let member = clustering.members[merging.member_number];
            {
                let input = &mut inputs[merging.input_number];
                input.copy_until(out, member.first_item, MarginMode::File)?;
            }
            if merging.cross_flag {
                explain_group(
                    out,
                    b'/',
                    cursor,
                    cursor + 1,
                    items,
                    clustering,
                    mergings,
                    inputs,
                )?;
                {
                    let input = &mut inputs[merging.input_number];
                    input.copy_member_proper(out, items, clustering, merging.member_number)?;
                }
                explain_group(
                    out,
                    b'\\',
                    cursor,
                    cursor + 1,
                    items,
                    clustering,
                    mergings,
                    inputs,
                )?;
            }
        }

        // 描述成员，并将其跳过。
        explain_group(
            out,
            b'/',
            group_start,
            group_end,
            items,
            clustering,
            mergings,
            inputs,
        )?;

        let mut listed = false;
        for merging in &mergings[group_start..group_end] {
            let merging = *merging;
            if merging.cross_flag {
                continue;
            }
            let input = &mut inputs[merging.input_number];
            if listed {
                input.skip_member_proper(out, items, clustering, merging.member_number)?;
            } else {
                input.copy_member_proper(out, items, clustering, merging.member_number)?;
                listed = true;
            }
        }

        explain_group(
            out,
            b'\\',
            group_start,
            group_end,
            items,
            clustering,
            mergings,
            inputs,
        )?;

        merging_index = group_end;
    }

    // 复制剩余内容。
    for input in inputs.iter_mut() {
        let limit = input.item_limit;
        input.copy_until(out, limit, MarginMode::File)?;
    }
    Ok(())
}

/// 词模式的合并列表；对应 C 的 relist_merged_words。
///
/// inputs 必须恰好两个，按命令行顺序对应 left 与 right；调用前须已
/// 执行 study、聚类与 prepare_mergings，并设置 item_limit。
/// 返回是否存在差异（对应 C 的 exit_status）。
#[allow(clippy::too_many_arguments)]
pub fn relist_merged_words<W: Write>(
    out: &mut OutputState<W>,
    stats: &mut dyn Write,
    items: &[Item],
    clustering: &Clustering,
    mergings: &[Merging],
    inputs: &mut [InputBuffer],
    allowed: ListingAllowed,
    verbose: bool,
) -> io::Result<bool> {
    assert_eq!(inputs.len(), 2, "word merging for two files only");
    let last_index = inputs.len() - 1;

    // 回到每个文件的开头。
    for input in inputs.iter_mut() {
        input.rewind();
        input.input_line();
    }

    let count_total_left = inputs[0].item_limit - inputs[0].first_item;
    let count_total_right = inputs[1].item_limit - inputs[1].first_item;
    let count_isolated_left = 0usize;
    let count_isolated_right = 0usize;
    let count_changed_left = 0usize;
    let count_changed_right = 0usize;

    let mut merging_index = 0usize;
    while merging_index < mergings.len() {
        let group_start = merging_index;
        let mut group_end = group_start + 1;
        while group_end < mergings.len() && !mergings[group_end].group_flag {
            group_end += 1;
        }

        // 输出成员之前的差异；交叉成员也作为差异一并输出。
        for merging in &mergings[group_start..group_end] {
            let merging = *merging;
            let index = merging.input_number;
            let member = clustering.members[merging.member_number];
            let listing = if index == 0 {
                allowed.left
            } else {
                allowed.right
            };
            let input = &mut inputs[index];
            if listing {
                if input.item < member.first_item || merging.cross_flag {
                    if index == 0 {
                        input.copy_whitespace(out, MarginMode::Empty)?;
                    } else {
                        input.skip_whitespace();
                    }

                    let emphasis = if index == last_index {
                        Emphasis::Bold
                    } else {
                        Emphasis::Underlined
                    };
                    out.start_of_emphasis(&input.emphasis, emphasis)?;

                    if input.item < member.first_item {
                        input.copy_word_item(out)?;
                        input.copy_until(out, member.first_item, MarginMode::File)?;
                    }
                    if merging.cross_flag {
                        input.copy_member_proper(out, items, clustering, merging.member_number)?;
                    }

                    out.end_of_emphasis(&input.emphasis)?;
                }
            } else {
                input.skip_until(out, member.first_item)?;
                if merging.cross_flag {
                    input.skip_member_proper(out, items, clustering, merging.member_number)?;
                }
            }
        }

        // 用分隔线区分输出。
        if allowed.common {
            if !allowed.left && !allowed.right {
                write_separator(out)?;
            }
        } else {
            write_separator(out)?;
        }

        // 描述成员，并将其跳过。
        let mut listed = false;
        for merging in &mergings[group_start..group_end] {
            let merging = *merging;
            if merging.cross_flag {
                continue;
            }
            let input = &mut inputs[merging.input_number];
            if listed {
                input.skip_member_proper(out, items, clustering, merging.member_number)?;
            } else {
                input.copy_member_proper(out, items, clustering, merging.member_number)?;
                listed = true;
            }
        }

        merging_index = group_end;
    }

    // 复制剩余的差异，并从左侧复制剩余内容。
    if !allowed.common && (allowed.left || allowed.right) {
        write_separator(out)?;
    }
    for (index, input) in inputs.iter_mut().enumerate() {
        let listing = if index == 0 {
            allowed.left
        } else {
            allowed.right
        };
        if !listing {
            continue;
        }
        if input.item < input.item_limit {
            if index == 0 {
                input.copy_whitespace(out, MarginMode::Empty)?;
            } else {
                input.skip_whitespace();
            }

            let emphasis = if index == last_index {
                Emphasis::Bold
            } else {
                Emphasis::Underlined
            };
            out.start_of_emphasis(&input.emphasis, emphasis)?;

            input.copy_word_item(out)?;
            input.copy_until(out, input.item_limit, MarginMode::File)?;

            out.end_of_emphasis(&input.emphasis)?;
        }
        input.copy_whitespace(out, MarginMode::Empty)?;
    }

    // 输出合并统计。
    if verbose {
        let count_common_left = count_total_left - count_isolated_left - count_changed_left;
        let count_common_right = count_total_right - count_isolated_right - count_changed_right;
        write_word_stats(
            stats,
            &inputs[0].file_name,
            count_total_left,
            count_common_left,
            count_isolated_left,
            count_changed_left,
            "deleted",
        )?;
        write_word_stats(
            stats,
            &inputs[1].file_name,
            count_total_right,
            count_common_right,
            count_isolated_right,
            count_changed_right,
            "inserted",
        )?;
    }

    Ok(count_isolated_left != 0
        || count_isolated_right != 0
        || count_changed_left != 0
        || count_changed_right != 0)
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

    fn word_inputs(files: &[&[u8]]) -> (Vec<Item>, Vec<InputBuffer>) {
        let study = crate::mdiff::StudyOptions {
            word_mode: true,
            ..crate::mdiff::StudyOptions::default()
        };
        let mut items = vec![Item::sentinel()];
        let mut buffers = Vec::new();
        for (index, content) in files.iter().enumerate() {
            let first_item = items.len();
            items.extend(crate::mdiff::study_bytes(content, &study));
            let item_limit = items.len();
            items.push(Item::sentinel());
            let mut buffer = InputBuffer::new(content.to_vec(), first_item);
            buffer.item_limit = item_limit;
            buffer.nick_name = if index == 0 {
                b"-".to_vec()
            } else {
                b"+".to_vec()
            };
            buffer.file_name = format!("file{}.txt", index);
            buffers.push(buffer);
        }
        (items, buffers)
    }

    fn run_word_listing(
        files: &[&[u8]],
        allowed: ListingAllowed,
        verbose: bool,
    ) -> (Vec<u8>, Vec<u8>) {
        let (items, mut buffers) = word_inputs(files);
        let ranges: Vec<crate::mdiff::InputRange> = buffers
            .iter()
            .map(|buffer| crate::mdiff::InputRange {
                first_item: buffer.first_item,
                item_limit: buffer.item_limit,
            })
            .collect();
        let clustering = crate::mdiff::prepare_clusters(&items, 1, 0);
        let indirect = crate::mdiff::prepare_indirects(&items, &clustering);
        let mergings = crate::mdiff::prepare_mergings(&items, &clustering, &indirect, &ranges);

        let mut emphases = vec![InputEmphasis::default(); buffers.len()];
        initialize_strings(&mut emphases, false, false);
        for (buffer, emphasis) in buffers.iter_mut().zip(emphases) {
            buffer.emphasis = emphasis;
        }

        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                word_mode: true,
                ..options()
            },
        );
        let mut stats = Vec::new();
        let differs = relist_merged_words(
            &mut state,
            &mut stats,
            &items,
            &clustering,
            &mergings.mergings,
            &mut buffers,
            allowed,
            verbose,
        )
        .unwrap();
        assert!(!differs);
        (state.out, stats)
    }

    fn allowed() -> ListingAllowed {
        ListingAllowed {
            left: true,
            right: true,
            common: true,
        }
    }

    #[test]
    fn relist_words_matches_oracle_default() {
        // oracle: mdiff -W hello-world.txt hello-there.txt
        //   hello [-world-]
        //   {+there+}
        let (out, stats) =
            run_word_listing(&[b"hello world\n", b"hello there\n"], allowed(), false);
        assert_eq!(out, b"hello [-world-]\n{+there+}\n");
        assert!(stats.is_empty());
    }

    #[test]
    fn relist_words_honours_listing_switches() {
        let files: &[&[u8]] = &[b"hello world\n", b"hello there\n"];
        let (out, _) = run_word_listing(
            files,
            ListingAllowed {
                left: false,
                ..allowed()
            },
            false,
        );
        assert_eq!(out, b"hello{+there+}\n");

        let (out, _) = run_word_listing(
            files,
            ListingAllowed {
                right: false,
                ..allowed()
            },
            false,
        );
        assert_eq!(out, b"hello [-world-]\n");
    }

    #[test]
    fn relist_words_inserts_separators_when_common_is_inhibited() {
        let (out, _) = run_word_listing(
            &[b"hello world\n", b"hello there\n"],
            ListingAllowed {
                common: false,
                ..allowed()
            },
            false,
        );
        let separator = "=".repeat(70);
        let expected = format!(
            "\n{}\nhello\n{}\n [-world-]\n{{+there+}}\n",
            separator, separator
        );
        assert_eq!(out, expected.as_bytes());
    }

    #[test]
    fn relist_words_reports_verbose_statistics() {
        let (out, stats) = run_word_listing(&[b"hello world\n", b"hello there\n"], allowed(), true);
        assert_eq!(out, b"hello [-world-]\n{+there+}\n");
        assert_eq!(
            stats,
            b"file0.txt: 2 words  2 100% common  0 0% deleted  0 0% changed\n\
file1.txt: 2 words  2 100% common  0 0% inserted  0 0% changed\n"
        );
    }

    fn run_line_listing(files: &[&[u8]]) -> Vec<u8> {
        let study = crate::mdiff::StudyOptions::default();
        let mut items = vec![Item::sentinel()];
        let mut buffers = Vec::new();
        for (index, content) in files.iter().enumerate() {
            let first_item = items.len();
            items.extend(crate::mdiff::study_bytes(content, &study));
            let item_limit = items.len();
            items.push(Item::sentinel());
            let mut buffer = InputBuffer::new(content.to_vec(), first_item);
            buffer.item_limit = item_limit;
            buffer.nick_name = if files.len() == 2 {
                if index == 0 {
                    b"-".to_vec()
                } else {
                    b"+".to_vec()
                }
            } else {
                vec![b'a' + index as u8]
            };
            buffers.push(buffer);
        }
        let ranges: Vec<crate::mdiff::InputRange> = buffers
            .iter()
            .map(|buffer| crate::mdiff::InputRange {
                first_item: buffer.first_item,
                item_limit: buffer.item_limit,
            })
            .collect();
        let clustering = crate::mdiff::prepare_clusters(&items, 1, 0);
        let indirect = crate::mdiff::prepare_indirects(&items, &clustering);
        let mergings = crate::mdiff::prepare_mergings(&items, &clustering, &indirect, &ranges);

        let mut emphases = vec![InputEmphasis::default(); buffers.len()];
        initialize_strings(&mut emphases, false, false);
        for (buffer, emphasis) in buffers.iter_mut().zip(emphases) {
            buffer.emphasis = emphasis;
        }

        let mut state = OutputState::new(Vec::new(), options());
        relist_merged_lines(
            &mut state,
            &items,
            &clustering,
            &mergings.mergings,
            &mut buffers,
        )
        .unwrap();
        state.out
    }

    #[test]
    fn relist_lines_matches_oracle_example() {
        // oracle: mdiff -C p-q.txt q-p.txt（成员行首的未初始化字节除外）
        let out = run_line_listing(&[b"p\nq\n", b"q\np\n"]);
        assert_eq!(
            out,
            b"/ (-2,1) +1,1\n q\n\\ (-2,1) +1,1\n\
/ -1,1 +2,1\n p\n\\ -1,1 +2,1\n\
/ -2,1 (+1,1)\n q\n\\ -2,1 (+1,1)\n"
        );
    }

    #[test]
    fn relist_lines_lists_common_members() {
        // oracle: mdiff -C same.txt same.txt（成员行首的未初始化字节除外）
        let out = run_line_listing(&[b"same\n", b"same\n"]);
        assert_eq!(out, b"/ -1,1 +1,1\n same\n\\ -1,1 +1,1\n");
    }

    #[test]
    fn relist_lines_uses_letters_for_three_inputs() {
        let out = run_line_listing(&[b"one\ntwo\n", b"one\nthree\n", b"two\n"]);
        assert!(out.starts_with(b"/ "));
        assert!(out.windows(2).any(|window| window == b"a1"));
        assert!(out.windows(2).any(|window| window == b"b1"));
    }

    fn run_annotated(files: &[(&str, &[u8])], word_mode: bool, show_links: bool) -> Vec<u8> {
        let study = crate::mdiff::StudyOptions {
            word_mode,
            ..crate::mdiff::StudyOptions::default()
        };
        let mut items = vec![Item::sentinel()];
        let mut buffers = Vec::new();
        for (index, (name, content)) in files.iter().enumerate() {
            let first_item = items.len();
            items.extend(crate::mdiff::study_bytes(content, &study));
            let item_limit = items.len();
            items.push(Item::sentinel());
            let mut buffer = InputBuffer::new(content.to_vec(), first_item);
            buffer.item_limit = item_limit;
            buffer.file_name = name.to_string();
            buffer.nick_name = if files.len() == 2 {
                if index == 0 {
                    b"-".to_vec()
                } else {
                    b"+".to_vec()
                }
            } else {
                vec![b'a' + index as u8]
            };
            buffers.push(buffer);
        }
        let minimum_size = if word_mode { 10 } else { 5 };
        let clustering = crate::mdiff::prepare_clusters(&items, minimum_size, 0);
        let indirect = crate::mdiff::prepare_indirects(&items, &clustering);

        let mut emphases = vec![InputEmphasis::default(); buffers.len()];
        initialize_strings(&mut emphases, false, false);
        for (buffer, emphasis) in buffers.iter_mut().zip(emphases) {
            buffer.emphasis = emphasis;
        }

        let mut state = OutputState::new(
            Vec::new(),
            OutputOptions {
                word_mode,
                ..options()
            },
        );
        relist_annotated_files(
            &mut state,
            &items,
            &clustering,
            &indirect,
            &mut buffers,
            show_links,
            false,
            &mut |_, _| Ok(()),
            &mut |_| Ok(()),
        )
        .unwrap();
        state.out
    }

    #[test]
    fn relist_annotated_files_marks_line_members() {
        let content = b"one\ntwo\nthree\nfour\nfive\nsix\n";
        let out = run_annotated(&[("g1.txt", content), ("g2.txt", content)], false, false);
        assert_eq!(
            out,
            b"@@@ g1.txt\n.-\n|    -1 one\n|    -2 two\n|    -3 three\n|    -4 four\n|    -5 five\n|    -6 six\n\x60-> [2/2] +1 (g2.txt)\n\x0c\n@@@ g2.txt\n.-> [1/2] -1 (g1.txt)\n|    +1 one\n|    +2 two\n|    +3 three\n|    +4 four\n|    +5 five\n|    +6 six\n\x60-\n"
        );
    }

    #[test]
    fn relist_annotated_files_lists_words() {
        let left = b"one two three four five six seven eight nine ten eleven\n";
        let right = b"one two three four five six seven eight nine ten twelve\n";
        let out = run_annotated(&[("v1.txt", left), ("v2.txt", right)], true, false);
        assert_eq!(
            out,
            b"@@@ v1.txt\none two three four five six seven eight nine ten eleven\x0c\n@@@ v2.txt\none two three four five six seven eight nine ten twelve"
        );
    }

    #[test]
    fn relist_annotated_files_shows_word_links() {
        let left = b"one two three four five six seven eight nine ten eleven\n";
        let right = b"one two three four five six seven eight nine ten twelve\n";
        let out = run_annotated(&[("v1.txt", left), ("v2.txt", right)], true, true);
        assert_eq!(
            out,
            b"@@@ v1.txt\n-1 [A one two three four five six seven eight nine ten +1A] eleven\x0c\n@@@ v2.txt\n+1 [A-1 one two three four five six seven eight nine ten A] twelve"
        );
    }
}
