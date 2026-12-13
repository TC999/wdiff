//! wdiff -- 比较两个文件中的词，并重新排版 diff 输出。
//!
//! 对应 upstream/wdiff-1.2.3/src/wdiff.c：词拆分（每词一行）、调用 diff
//! 子进程、解码 normal diff 指令、按强调模式重排输出。
//!
//! 已知差异（见 ADR-0006）：没有 libc，无法注册信号处理器；SIGINT/SIGTERM
//! 使用进程默认行为，Unix 下临时文件创建后即 unlink，不会泄漏。

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, BufReader, IsTerminal, Read, Seek, SeekFrom, Write};
use std::process::ExitCode;

use wdiff::cli::{ArgKind, LongOption, Parser};
use wdiff::emphasis::{
    CopyMode, Emphasis, TERM_DELETE_END, TERM_DELETE_START, TERM_INSERT_END, TERM_INSERT_START,
};
use wdiff::i18n::{Arg, Catalog};
use wdiff::pipe::{self, ReaderPipe, WriterPipe};
use wdiff::stats::{SideCounts, Statistics};
use wdiff::tempfile::TempPath;
use wdiff::{PACKAGE, UPSTREAM_VERSION};

const EXIT_DIFFERENCE: i32 = 1;
const EXIT_ERROR: i32 = 2;
const DIFF_PROGRAM: &str = "diff";
const LESS_DEFAULT_OPTS: &str = "-X -R";
const SEPARATOR_LINE: &str =
    "======================================================================";

const OPTSTRING: &str = "123CKadhilnpstvw:x:y:z:";

static LONG_OPTIONS: &[LongOption] = &[
    LongOption::new("auto-pager", ArgKind::None, 'a' as i32),
    LongOption::new("avoid-wraps", ArgKind::None, 'n' as i32),
    LongOption::new("copyright", ArgKind::None, 'C' as i32),
    LongOption::new("end-delete", ArgKind::Required, 'x' as i32),
    LongOption::new("end-insert", ArgKind::Required, 'z' as i32),
    LongOption::new("help", ArgKind::None, 'h' as i32),
    LongOption::new("ignore-case", ArgKind::None, 'i' as i32),
    LongOption::new("less-mode", ArgKind::None, 'l' as i32),
    LongOption::new("no-common", ArgKind::None, '3' as i32),
    LongOption::new("no-deleted", ArgKind::None, '1' as i32),
    LongOption::new("no-init-term", ArgKind::None, 'K' as i32),
    LongOption::new("no-inserted", ArgKind::None, '2' as i32),
    LongOption::new("printer", ArgKind::None, 'p' as i32),
    LongOption::new("start-delete", ArgKind::Required, 'w' as i32),
    LongOption::new("start-insert", ArgKind::Required, 'y' as i32),
    LongOption::new("statistics", ArgKind::None, 's' as i32),
    LongOption::new("terminal", ArgKind::None, 't' as i32),
    LongOption::new("version", ArgKind::None, 'v' as i32),
    LongOption::new("diff-input", ArgKind::None, 'd' as i32),
];

const USAGE_LINES: &[(&str, &str)] = &[
    (
        "wdiff.usage.title",
        "wdiff - Compares words in two files and report differences.",
    ),
    ("", ""),
    (
        "wdiff.usage.usage1",
        "Usage: {$program} [OPTION]... FILE1 FILE2",
    ),
    (
        "wdiff.usage.usage2",
        "   or: {$program} -d [OPTION]... [FILE]",
    ),
    ("", ""),
    (
        "wdiff.usage.mandatory",
        "Mandatory arguments to long options are mandatory for short options too.",
    ),
    (
        "wdiff.usage.copyright",
        "  -C, --copyright            display copyright then exit",
    ),
    (
        "wdiff.usage.no-deleted",
        "  -1, --no-deleted           inhibit output of deleted words",
    ),
    (
        "wdiff.usage.no-inserted",
        "  -2, --no-inserted          inhibit output of inserted words",
    ),
    (
        "wdiff.usage.no-common",
        "  -3, --no-common            inhibit output of common words",
    ),
    (
        "wdiff.usage.auto-pager",
        "  -a, --auto-pager           automatically calls a pager",
    ),
    (
        "wdiff.usage.diff-input",
        "  -d, --diff-input           use single unified diff as input",
    ),
    (
        "wdiff.usage.help",
        "  -h, --help                 display this help then exit",
    ),
    (
        "wdiff.usage.ignore-case",
        "  -i, --ignore-case          fold character case while comparing",
    ),
    (
        "wdiff.usage.less-mode",
        "  -l, --less-mode            variation of printer mode for \"less\"",
    ),
    (
        "wdiff.usage.avoid-wraps",
        "  -n, --avoid-wraps          do not extend fields through newlines",
    ),
    (
        "wdiff.usage.printer",
        "  -p, --printer              overstrike as for printers",
    ),
    (
        "wdiff.usage.statistics",
        "  -s, --statistics           say how many words deleted, inserted etc.",
    ),
    (
        "wdiff.usage.terminal",
        "  -t, --terminal             use termcap as for terminal displays",
    ),
    (
        "wdiff.usage.version",
        "  -v, --version              display program version then exit",
    ),
    (
        "wdiff.usage.start-delete",
        "  -w, --start-delete=STRING  string to mark beginning of delete region",
    ),
    (
        "wdiff.usage.end-delete",
        "  -x, --end-delete=STRING    string to mark end of delete region",
    ),
    (
        "wdiff.usage.start-insert",
        "  -y, --start-insert=STRING  string to mark beginning of insert region",
    ),
    (
        "wdiff.usage.end-insert",
        "  -z, --end-insert=STRING    string to mark end of insert region",
    ),
    ("", ""),
    ("wdiff.usage.bugs", "Report bugs to <wdiff-bugs@gnu.org>."),
];

#[derive(Clone, Debug)]
struct Options {
    inhibit_left: bool,
    inhibit_right: bool,
    inhibit_common: bool,
    diff_input: bool,
    ignore_case: bool,
    show_statistics: bool,
    no_wrapping: bool,
    autopager: bool,
    overstrike: bool,
    overstrike_for_less: bool,
    find_termcap: i8,
    user_delete_start: Option<String>,
    user_delete_end: Option<String>,
    user_insert_start: Option<String>,
    user_insert_end: Option<String>,
}

impl Options {
    fn new() -> Self {
        Self {
            inhibit_left: false,
            inhibit_right: false,
            inhibit_common: false,
            diff_input: false,
            ignore_case: false,
            show_statistics: false,
            no_wrapping: false,
            autopager: false,
            overstrike: false,
            overstrike_for_less: false,
            find_termcap: -1,
            user_delete_start: None,
            user_delete_end: None,
            user_insert_start: None,
            user_insert_end: None,
        }
    }
}

struct Side {
    filename: Option<OsString>,
    reader: Option<BufReader<File>>,
    character: i32,
    position: i32,
    word_temp: Option<TempPath>,
}

impl Side {
    fn new() -> Self {
        Self {
            filename: None,
            reader: None,
            character: -1,
            position: 0,
            word_temp: None,
        }
    }

    fn read_char(&mut self) -> i32 {
        match &mut self.reader {
            Some(reader) => read_byte(reader),
            None => -1,
        }
    }
}

enum Output {
    Stdout(io::StdoutLock<'static>),
    Pager(WriterPipe),
}

impl Write for Output {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Output::Stdout(writer) => writer.write(buffer),
            Output::Pager(pager) => pager.stdin().write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Output::Stdout(writer) => writer.flush(),
            Output::Pager(pager) => pager.stdin().flush(),
        }
    }
}

struct Wdiff {
    options: Options,
    emphasis: Emphasis,
    left: Side,
    right: Side,
    diff_pipe: Option<ReaderPipe>,
    output: Output,
    copy_mode: CopyMode,
    character: i32,
    directive: u8,
    argument: [i32; 4],
    count_total_left: i32,
    count_total_right: i32,
    count_isolated_left: i32,
    count_isolated_right: i32,
    count_changed_left: i32,
    count_changed_right: i32,
    interrupted: bool,
    catalog: Catalog,
    program_name: String,
}

fn read_byte<R: Read>(reader: &mut R) -> i32 {
    let mut byte = [0u8; 1];
    match reader.read(&mut byte) {
        Ok(1) => i32::from(byte[0]),
        _ => -1,
    }
}

fn is_space(character: i32) -> bool {
    matches!(character, 0x20 | 0x09 | 0x0a | 0x0b | 0x0c | 0x0d)
}

fn is_digit(character: i32) -> bool {
    (b'0' as i32..=b'9' as i32).contains(&character)
}

fn io_error_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(index) => text[..index].to_string(),
        None => text,
    }
}

fn program_warning(program: &str, err: &mut dyn Write, message: &str) {
    let _ = writeln!(err, "{}: {}", program, message);
}

fn program_fatal(program: &str, err: &mut dyn Write, message: &str) -> ! {
    program_warning(program, err, message);
    let _ = err.flush();
    std::process::exit(EXIT_ERROR);
}

fn usage(
    program: &str,
    status: i32,
    out: &mut dyn Write,
    err: &mut dyn Write,
    catalog: &Catalog,
) -> ! {
    if status != 0 {
        let message = catalog.t(
            "wdiff.error.try-help",
            "Try `{$program} --help' for more information.",
            &[("program", Arg::Str(program))],
        );
        let _ = writeln!(err, "{message}");
        let _ = err.flush();
        std::process::exit(status);
    }
    for (key, english) in USAGE_LINES {
        if key.is_empty() {
            let _ = out.write_all(b"\n");
            continue;
        }
        let line = catalog.t(key, english, &[("program", Arg::Str(program))]);
        let _ = out.write_all(line.as_bytes());
        let _ = out.write_all(b"\n");
    }
    let _ = out.flush();
    std::process::exit(0);
}

fn print_copyright(out: &mut dyn Write) {
    let _ = out.write_all(
        b"This program is free software: you can redistribute it and/or modify\n\
it under the terms of the GNU General Public License as published by\n\
the Free Software Foundation, either version 3 of the License, or\n\
(at your option) any later version.\n\
\n\
This program is distributed in the hope that it will be useful,\n\
but WITHOUT ANY WARRANTY; without even the implied warranty of\n\
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the\n\
GNU General Public License for more details.\n\
\n\
You should have received a copy of the GNU General Public License\n\
along with this program.  If not, see <https://www.gnu.org/licenses/>.\n",
    );
}

fn print_version(out: &mut dyn Write) {
    let _ = writeln!(out, "wdiff (GNU {}) {}", PACKAGE, UPSTREAM_VERSION);
    let _ = out.write_all(
        b"\nCopyright (C) 1992-2026 Free Software Foundation, Inc.\n\
This is free software; see the source for copying conditions.  There is NO\n\
warranty; not even for MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.\n\
\n\
Written by Franc,ois Pinard <pinard@iro.umontreal.ca>.\n",
    );
    let _ = out.flush();
}

fn anonymous_file() -> io::Result<File> {
    let (temp, file) = TempPath::create()?;
    drop(temp);
    Ok(file)
}

fn open_side(
    options: &Options,
    side: &mut Side,
    program: &str,
    err: &mut dyn Write,
) -> io::Result<()> {
    let _ = options;
    let Some(name) = side.filename.clone() else {
        let mut temp = anonymous_file()?;
        let mut stdin = io::stdin();
        if let Err(error) = io::copy(&mut stdin, &mut temp) {
            program_fatal(program, err, &io_error_text(&error));
        }
        temp.seek(SeekFrom::Start(0))?;
        side.reader = Some(BufReader::new(temp));
        return Ok(());
    };
    let path = std::path::PathBuf::from(&name);
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) => program_fatal(
            program,
            err,
            &format!("{}: {}", path.to_string_lossy(), io_error_text(&error)),
        ),
    };
    if metadata.is_dir() {
        program_fatal(program, err, "directories not supported");
    }
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) => program_fatal(
            program,
            err,
            &format!("{}: {}", path.to_string_lossy(), io_error_text(&error)),
        ),
    };
    side.reader = Some(BufReader::new(file));
    Ok(())
}

fn skip_whitespace(side: &mut Side) {
    while is_space(side.character) {
        side.character = side.read_char();
    }
}

fn skip_word(side: &mut Side) {
    while side.character >= 0 && !is_space(side.character) {
        side.character = side.read_char();
    }
    side.position += 1;
}

fn copy_word_to_file(side: &mut Side, file: &mut File) -> io::Result<()> {
    while side.character >= 0 && !is_space(side.character) {
        file.write_all(&[side.character as u8])?;
        side.character = side.read_char();
    }
    side.position += 1;
    Ok(())
}

impl Wdiff {
    fn new(options: Options, catalog: Catalog, program_name: String) -> Self {
        Self {
            options,
            emphasis: Emphasis::new(),
            left: Side::new(),
            right: Side::new(),
            diff_pipe: None,
            output: Output::Stdout(io::stdout().lock()),
            copy_mode: CopyMode::Normal,
            character: -1,
            directive: b' ',
            argument: [0; 4],
            count_total_left: 0,
            count_total_right: 0,
            count_isolated_left: 0,
            count_isolated_right: 0,
            count_changed_left: 0,
            count_changed_right: 0,
            interrupted: false,
            catalog,
            program_name,
        }
    }

    fn write_out(&mut self, bytes: &[u8]) {
        if self.interrupted {
            return;
        }
        if let Err(error) = self.output.write_all(bytes) {
            if error.kind() == io::ErrorKind::BrokenPipe {
                self.interrupted = true;
            }
        }
    }

    fn write_out_str(&mut self, text: &str) {
        self.write_out(text.as_bytes());
    }

    fn getc(&mut self) -> i32 {
        match &mut self.diff_pipe {
            Some(pipeline) => read_byte(pipeline.stdout()),
            None => -1,
        }
    }

    fn split_diff(&mut self, path: Option<&OsStr>, err: &mut dyn Write) {
        let mut left_file = match anonymous_file() {
            Ok(file) => file,
            Err(error) => program_fatal(&self.program_name, err, &io_error_text(&error)),
        };
        let mut right_file = match anonymous_file() {
            Ok(file) => file,
            Err(error) => program_fatal(&self.program_name, err, &io_error_text(&error)),
        };
        let mut input: Box<dyn Read> = match path {
            Some(path) => match File::open(path) {
                Ok(file) => Box::new(file),
                Err(error) => program_fatal(
                    &self.program_name,
                    err,
                    &format!("{}: {}", path.to_string_lossy(), io_error_text(&error)),
                ),
            },
            None => Box::new(io::stdin()),
        };
        let mut start_of_line = true;
        let mut output_to = 3i32;
        let mut data = [0u8; 1];
        loop {
            match input.read(&mut data) {
                Ok(0) => break,
                Ok(_) => {
                    let character = data[0];
                    if start_of_line {
                        start_of_line = false;
                        match character {
                            b'-' => {
                                output_to = 1;
                                continue;
                            }
                            b'+' => {
                                output_to = 2;
                                continue;
                            }
                            b' ' => {
                                output_to = 3;
                                continue;
                            }
                            _ => output_to = 3,
                        }
                    }
                    if output_to & 1 != 0 {
                        let _ = left_file.write_all(&[character]);
                    }
                    if output_to & 2 != 0 {
                        let _ = right_file.write_all(&[character]);
                    }
                    start_of_line = character == b'\n' || character == b'\r';
                }
                Err(error) => program_fatal(&self.program_name, err, &io_error_text(&error)),
            }
        }
        let _ = left_file.flush();
        let _ = right_file.flush();
        let _ = left_file.seek(SeekFrom::Start(0));
        let _ = right_file.seek(SeekFrom::Start(0));
        self.left.reader = Some(BufReader::new(left_file));
        self.right.reader = Some(BufReader::new(right_file));
    }

    fn split_file_into_words(&mut self, right: bool, err: &mut dyn Write) {
        let program = self.program_name.clone();
        let options = &self.options;
        let side = if right {
            &mut self.right
        } else {
            &mut self.left
        };
        if side.reader.is_none() {
            if let Err(error) = open_side(options, side, &program, err) {
                program_fatal(&program, err, &io_error_text(&error));
            }
        }
        side.position = 0;
        side.character = side.read_char();
        let (temp, mut word_file) = match TempPath::create() {
            Ok(value) => value,
            Err(error) => program_fatal(&program, err, &io_error_text(&error)),
        };
        loop {
            skip_whitespace(side);
            if side.character < 0 {
                break;
            }
            if let Err(error) = copy_word_to_file(side, &mut word_file) {
                program_fatal(&program, err, &io_error_text(&error));
            }
            if let Err(error) = word_file.write_all(b"\n") {
                program_fatal(&program, err, &io_error_text(&error));
            }
        }
        drop(word_file);
        side.word_temp = Some(temp);
    }

    fn launch_input_program(&mut self, err: &mut dyn Write) {
        let left_path = match &self.left.word_temp {
            Some(temp) => temp.path().as_os_str().to_os_string(),
            None => OsString::new(),
        };
        let right_path = match &self.right.word_temp {
            Some(temp) => temp.path().as_os_str().to_os_string(),
            None => OsString::new(),
        };
        let mut arguments = Vec::new();
        if self.options.ignore_case {
            arguments.push(OsString::from("-i"));
        }
        arguments.push(left_path);
        arguments.push(right_path);
        match pipe::spawn_reader(OsStr::new(DIFF_PROGRAM), &arguments) {
            Ok(pipeline) => {
                self.diff_pipe = Some(pipeline);
                self.character = self.getc();
            }
            Err(error) => program_fatal(
                &self.program_name,
                err,
                &format!(
                    "failed to execute {}: {}",
                    DIFF_PROGRAM,
                    io_error_text(&error)
                ),
            ),
        }
    }

    fn launch_output_program(&mut self, err: &mut dyn Write) {
        let all_inhibited =
            self.options.inhibit_left && self.options.inhibit_right && self.options.inhibit_common;
        let program = if self.options.autopager && io::stdout().is_terminal() && !all_inhibited {
            std::env::var("WDIFF_PAGER")
                .ok()
                .or_else(|| std::env::var("PAGER").ok())
        } else {
            None
        };
        let Some(pager) = program.filter(|value| !value.is_empty()) else {
            return;
        };
        match std::env::var("LESS") {
            Ok(existing) => {
                std::env::set_var("LESS", format!("{} {}", LESS_DEFAULT_OPTS, existing));
            }
            Err(_) => {
                std::env::set_var("LESS", LESS_DEFAULT_OPTS);
            }
        }
        match pipe::spawn_writer(OsStr::new(&pager), &[]) {
            Ok(writer) => self.output = Output::Pager(writer),
            Err(error) => program_fatal(
                &self.program_name,
                err,
                &format!("{}: {}", pager, io_error_text(&error)),
            ),
        }
    }

    fn initialize_strings(&mut self, err: &mut dyn Write) {
        if self.options.find_termcap == 1 {
            if std::env::var_os("TERM").is_none() {
                let message = self.catalog.t(
                    "wdiff.error.term",
                    "select a terminal through the TERM environment variable",
                    &[],
                );
                program_fatal(&self.program_name, err, &message);
            }
            self.emphasis.terminal = true;
        }
        self.emphasis.overstrike = self.options.overstrike;
        self.emphasis.overstrike_for_less = self.options.overstrike_for_less;
        self.emphasis.inhibit_left = self.options.inhibit_left;
        self.emphasis.inhibit_right = self.options.inhibit_right;
        self.emphasis.inhibit_common = self.options.inhibit_common;
        self.emphasis.user_delete_start = self.options.user_delete_start.clone();
        self.emphasis.user_delete_end = self.options.user_delete_end.clone();
        self.emphasis.user_insert_start = self.options.user_insert_start.clone();
        self.emphasis.user_insert_end = self.options.user_insert_end.clone();
        self.emphasis.apply_defaults();
    }

    fn side(&mut self, right: bool) -> &mut Side {
        if right {
            &mut self.right
        } else {
            &mut self.left
        }
    }

    fn side_position(&mut self, right: bool) -> i32 {
        self.side(right).position
    }

    fn emphasis_suppressed(&self) -> bool {
        self.options.inhibit_common && (self.options.inhibit_right || self.options.inhibit_left)
    }

    fn start_delete(&mut self) {
        if self.emphasis_suppressed() {
            return;
        }
        self.copy_mode = CopyMode::Deleted;
        let _ = self.emphasis.start_delete(&mut self.output);
    }

    fn end_delete(&mut self) {
        if self.emphasis_suppressed() {
            return;
        }
        let _ = self.emphasis.end_delete(&mut self.output);
        self.copy_mode = CopyMode::Normal;
    }

    fn start_insert(&mut self) {
        if self.emphasis_suppressed() {
            return;
        }
        self.copy_mode = CopyMode::Inserted;
        let _ = self.emphasis.start_insert(&mut self.output);
    }

    fn end_insert(&mut self) {
        if self.emphasis_suppressed() {
            return;
        }
        let _ = self.emphasis.end_insert(&mut self.output);
        self.copy_mode = CopyMode::Normal;
    }

    fn copy_whitespace(&mut self, right: bool) {
        let mode = self.copy_mode;
        let no_wrapping = self.options.no_wrapping;
        let emphasis = &self.emphasis;
        let out = &mut self.output;
        let side = if right {
            &mut self.right
        } else {
            &mut self.left
        };
        while is_space(side.character) {
            let character = side.character as u8;
            match mode {
                CopyMode::Normal => {
                    let _ = out.write_all(&[character]);
                }
                CopyMode::Deleted => {
                    if character == b'\n' {
                        if no_wrapping {
                            if let Some(text) = &emphasis.user_delete_end {
                                let _ = out.write_all(text.as_bytes());
                            }
                        }
                        if emphasis.terminal {
                            let _ = out.write_all(TERM_DELETE_END);
                        }
                        let _ = out.write_all(b"\n");
                        if emphasis.terminal {
                            let _ = out.write_all(TERM_DELETE_START);
                        }
                        if no_wrapping {
                            if let Some(text) = &emphasis.user_delete_start {
                                let _ = out.write_all(text.as_bytes());
                            }
                        }
                    } else if emphasis.overstrike_for_less {
                        let _ = out.write_all(&[b'_', 0x08, character]);
                    } else {
                        let _ = out.write_all(&[character]);
                    }
                }
                CopyMode::Inserted => {
                    if character == b'\n' {
                        if no_wrapping {
                            if let Some(text) = &emphasis.user_insert_end {
                                let _ = out.write_all(text.as_bytes());
                            }
                        }
                        if emphasis.terminal {
                            let _ = out.write_all(TERM_INSERT_END);
                        }
                        let _ = out.write_all(b"\n");
                        if emphasis.terminal {
                            let _ = out.write_all(TERM_INSERT_START);
                        }
                        if no_wrapping {
                            if let Some(text) = &emphasis.user_insert_start {
                                let _ = out.write_all(text.as_bytes());
                            }
                        }
                    } else if emphasis.overstrike_for_less {
                        let _ = out.write_all(&[character, 0x08, character]);
                    } else {
                        let _ = out.write_all(&[character]);
                    }
                }
            }
            side.character = side.read_char();
        }
    }

    fn copy_word(&mut self, right: bool) {
        let mode = self.copy_mode;
        let overstrike = self.emphasis.overstrike;
        let out = &mut self.output;
        let side = if right {
            &mut self.right
        } else {
            &mut self.left
        };
        while side.character >= 0 && !is_space(side.character) {
            let character = side.character as u8;
            if !overstrike || mode == CopyMode::Normal {
                let _ = out.write_all(&[character]);
            } else {
                match mode {
                    CopyMode::Deleted => {
                        let _ = out.write_all(b"_");
                        if character != b'_' {
                            let _ = out.write_all(&[0x08, character]);
                        }
                    }
                    CopyMode::Inserted => {
                        let _ = out.write_all(&[character, 0x08, character]);
                    }
                    CopyMode::Normal => {}
                }
            }
            side.character = side.read_char();
        }
        side.position += 1;
    }

    fn copy_until(&mut self, right: bool, ordinal: i32) {
        while self.side_position(right) < ordinal {
            self.copy_whitespace(right);
            self.copy_word(right);
        }
    }

    fn skip_until(&mut self, right: bool, ordinal: i32) {
        while self.side_position(right) < ordinal {
            let side = self.side(right);
            skip_whitespace(side);
            skip_word(side);
        }
    }

    fn decode_directive_line(&mut self) -> bool {
        let mut value = 0;
        let mut state = 0;
        let mut error = false;
        while !error && state < 4 {
            if is_digit(self.character) {
                value = 0;
                while is_digit(self.character) {
                    value = 10 * value + self.character - b'0' as i32;
                    self.character = self.getc();
                }
            } else if state != 1 && state != 3 {
                error = true;
            }
            self.argument[state] = value;
            match state {
                0 | 2 => {
                    if self.character == b',' as i32 {
                        self.character = self.getc();
                    }
                }
                1 => {
                    if matches!(self.character as u8, b'a' | b'd' | b'c') {
                        self.directive = self.character as u8;
                        self.character = self.getc();
                    } else {
                        error = true;
                    }
                }
                3 => error |= self.character != b'\n' as i32,
                _ => {}
            }
            state += 1;
        }
        while self.character >= 0 && self.character != b'\n' as i32 {
            self.character = self.getc();
        }
        if self.character == b'\n' as i32 {
            self.character = self.getc();
        }
        !error
    }

    fn process_directive(&mut self) {
        let (resync_left, resync_right) = match self.directive {
            b'a' => {
                self.count_isolated_right += self.argument[3] - self.argument[2] + 1;
                (self.argument[0], self.argument[2] - 1)
            }
            b'd' => {
                self.count_isolated_left += self.argument[1] - self.argument[0] + 1;
                (self.argument[0] - 1, self.argument[2])
            }
            b'c' => {
                self.count_changed_left += self.argument[1] - self.argument[0] + 1;
                self.count_changed_right += self.argument[3] - self.argument[2] + 1;
                (self.argument[0] - 1, self.argument[2] - 1)
            }
            _ => (0, 0),
        };

        if !self.options.inhibit_left {
            if !self.options.inhibit_common && self.options.inhibit_right {
                self.copy_until(false, resync_left);
            } else {
                self.skip_until(false, resync_left);
            }
        }
        if !self.options.inhibit_right {
            if self.options.inhibit_common {
                self.skip_until(true, resync_right);
            } else {
                self.copy_until(true, resync_right);
            }
        }
        if !self.options.inhibit_common && self.options.inhibit_left && self.options.inhibit_right {
            self.copy_until(true, resync_right);
        }

        if self.options.inhibit_left && self.options.inhibit_right {
            if !self.options.inhibit_common {
                self.write_out_str("\n");
                self.write_out_str(SEPARATOR_LINE);
                self.write_out_str("\n");
            }
        } else if self.options.inhibit_common {
            self.write_out_str("\n");
            self.write_out_str(SEPARATOR_LINE);
            self.write_out_str("\n");
        }

        if (self.directive == b'd' || self.directive == b'c') && !self.options.inhibit_left {
            self.copy_whitespace(false);
            self.start_delete();
            self.copy_word(false);
            let ordinal = self.argument[1];
            self.copy_until(false, ordinal);
            self.end_delete();
        }

        if self.directive == b'a' || self.directive == b'c' {
            if self.options.inhibit_right {
                if !self.options.inhibit_common && self.options.inhibit_left {
                    let ordinal = self.argument[3];
                    self.skip_until(true, ordinal);
                }
            } else {
                self.copy_whitespace(true);
                self.start_insert();
                self.copy_word(true);
                let ordinal = self.argument[3];
                self.copy_until(true, ordinal);
                self.end_insert();
            }
        }
        let _ = (resync_left, resync_right);
    }

    fn reformat_diff_output(&mut self) {
        for right in [false, true] {
            let side = self.side(right);
            if let Some(reader) = &mut side.reader {
                let _ = reader.seek(SeekFrom::Start(0));
            }
            side.position = 0;
            side.character = side.read_char();
        }

        loop {
            if self.interrupted {
                break;
            }
            while self.character >= 0 && !is_digit(self.character) {
                while self.character >= 0 && self.character != b'\n' as i32 {
                    self.character = self.getc();
                }
                if self.character == b'\n' as i32 {
                    self.character = self.getc();
                }
            }
            if self.character < 0 {
                break;
            }
            if self.decode_directive_line() {
                self.process_directive();
            }
        }

        self.complete_input_program();

        if self.options.inhibit_common {
            if !self.options.inhibit_left || !self.options.inhibit_right {
                self.write_out_str("\n");
                self.write_out_str(SEPARATOR_LINE);
                self.write_out_str("\n");
            }
        } else if !self.options.inhibit_left && self.options.inhibit_right {
            let total = self.count_total_left;
            self.copy_until(false, total);
            self.copy_whitespace(false);
        } else {
            let total = self.count_total_right;
            self.copy_until(true, total);
            self.copy_whitespace(true);
        }
    }

    fn complete_input_program(&mut self) {
        let Some(mut pipeline) = self.diff_pipe.take() else {
            return;
        };
        let status = match pipeline.wait() {
            Ok(status) => status,
            Err(error) => {
                let mut err = io::stderr();
                program_fatal(&self.program_name, &mut err, &io_error_text(&error));
            }
        };
        match status.code() {
            Some(0) | Some(1) => {}
            Some(_) => std::process::exit(EXIT_ERROR),
            None => {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    let signal = status.signal().unwrap_or(0);
                    let mut err = io::stderr();
                    let message = self.catalog.t(
                        "wdiff.error.input-killed",
                        "{$program}: input program killed by signal {$signal}",
                        &[
                            ("program", Arg::Str(&self.program_name)),
                            ("signal", Arg::Int(i64::from(signal))),
                        ],
                    );
                    program_warning(&self.program_name, &mut err, &message);
                }
                std::process::exit(EXIT_ERROR);
            }
        }
    }

    fn complete_output_program(&mut self) {
        match self.copy_mode {
            CopyMode::Deleted => self.end_delete(),
            CopyMode::Inserted => self.end_insert(),
            CopyMode::Normal => {}
        }
        self.copy_mode = CopyMode::Normal;
        if let Output::Pager(pager) = &mut self.output {
            match pager.wait() {
                Ok(status) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::process::ExitStatusExt;
                        if let Some(signal) = status.signal() {
                            let mut err = io::stderr();
                            let message = self.catalog.t(
                                "wdiff.error.output-killed",
                                "{$program}: output program killed by signal {$signal}",
                                &[
                                    ("program", Arg::Str(&self.program_name)),
                                    ("signal", Arg::Int(i64::from(signal))),
                                ],
                            );
                            program_warning(&self.program_name, &mut err, &message);
                            std::process::exit(EXIT_ERROR);
                        }
                    }
                }
                Err(error) => {
                    let mut err = io::stderr();
                    program_fatal(&self.program_name, &mut err, &io_error_text(&error));
                }
            }
        }
    }

    fn print_statistics(&mut self) {
        let filename = |side: &Side| {
            side.filename
                .as_ref()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| "(null)".to_string())
        };
        let statistics = Statistics {
            left: SideCounts {
                filename: filename(&self.left),
                total: i64::from(self.count_total_left),
                isolated: i64::from(self.count_isolated_left),
                changed: i64::from(self.count_changed_left),
            },
            right: SideCounts {
                filename: filename(&self.right),
                total: i64::from(self.count_total_right),
                isolated: i64::from(self.count_isolated_right),
                changed: i64::from(self.count_changed_right),
            },
        };
        let mut stdout = io::stdout().lock();
        let _ = statistics.render(&mut stdout, &self.catalog);
    }

    fn run(&mut self, err: &mut dyn Write) {
        if self.options.diff_input {
            // split_diff 已在 main 中处理输入文件参数。
        }
        self.split_file_into_words(false, err);
        self.count_total_left = self.left.position;
        self.split_file_into_words(true, err);
        self.count_total_right = self.right.position;
        self.launch_input_program(err);
        self.launch_output_program(err);
        self.initialize_strings(err);
        self.reformat_diff_output();
        self.left.word_temp = None;
        self.right.word_temp = None;
        self.complete_output_program();
    }
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let program_name = argv
        .first()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "wdiff".to_string());
    let catalog = Catalog::load("wdiff");
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();

    let mut options = Options::new();
    let mut parser = Parser::new(&argv[1..], OPTSTRING, LONG_OPTIONS);
    for item in parser.by_ref() {
        match item {
            Err(error) => {
                let _ = err.write_all(error.message(&program_name).as_bytes());
                usage(&program_name, EXIT_ERROR, &mut out, &mut err, &catalog);
            }
            Ok(matched) => match matched.val as u8 {
                b'1' => options.inhibit_left = true,
                b'2' => options.inhibit_right = true,
                b'3' => options.inhibit_common = true,
                b'C' => {
                    print_copyright(&mut out);
                    let _ = out.flush();
                    return ExitCode::SUCCESS;
                }
                b'a' => options.autopager = true,
                b'd' => options.diff_input = true,
                b'h' => usage(&program_name, 0, &mut out, &mut err, &catalog),
                b'i' => options.ignore_case = true,
                b'l' => {
                    if options.find_termcap < 0 {
                        options.find_termcap = 0;
                    }
                    options.overstrike = true;
                    options.overstrike_for_less = true;
                }
                b'n' => options.no_wrapping = true,
                b'p' => options.overstrike = true,
                b's' => options.show_statistics = true,
                b'K' | b't' => {
                    if options.find_termcap < 0 {
                        options.find_termcap = 1;
                    }
                }
                b'v' => {
                    print_version(&mut out);
                    return ExitCode::SUCCESS;
                }
                b'w' => {
                    options.user_delete_start = matched
                        .arg
                        .as_ref()
                        .map(|v| v.to_string_lossy().into_owned())
                }
                b'x' => {
                    options.user_delete_end = matched
                        .arg
                        .as_ref()
                        .map(|v| v.to_string_lossy().into_owned())
                }
                b'y' => {
                    options.user_insert_start = matched
                        .arg
                        .as_ref()
                        .map(|v| v.to_string_lossy().into_owned())
                }
                b'z' => {
                    options.user_insert_end = matched
                        .arg
                        .as_ref()
                        .map(|v| v.to_string_lossy().into_owned())
                }
                _ => usage(&program_name, EXIT_ERROR, &mut out, &mut err, &catalog),
            },
        }
    }

    if options.find_termcap < 0 {
        options.find_termcap = i8::from(options.autopager && io::stdout().is_terminal());
    }

    let operands = parser.operands();
    let mut wdiff = Wdiff::new(options, catalog, program_name.clone());
    if wdiff.options.diff_input {
        if operands.len() > 1 {
            let message =
                wdiff
                    .catalog
                    .t("wdiff.error.too-many-files", "too many file arguments", &[]);
            program_warning(&program_name, &mut err, &message);
            usage(
                &program_name,
                EXIT_ERROR,
                &mut out,
                &mut err,
                &wdiff.catalog,
            );
        }
        let path = operands
            .first()
            .copied()
            .filter(|value| !value.is_empty() && value.to_str() != Some("-"));
        wdiff.split_diff(path, &mut err);
    } else {
        if operands.len() < 2 {
            let message =
                wdiff
                    .catalog
                    .t("wdiff.error.missing-files", "missing file arguments", &[]);
            program_warning(&program_name, &mut err, &message);
            usage(
                &program_name,
                EXIT_ERROR,
                &mut out,
                &mut err,
                &wdiff.catalog,
            );
        }
        if operands.len() > 2 {
            let message =
                wdiff
                    .catalog
                    .t("wdiff.error.too-many-files", "too many file arguments", &[]);
            program_warning(&program_name, &mut err, &message);
            usage(
                &program_name,
                EXIT_ERROR,
                &mut out,
                &mut err,
                &wdiff.catalog,
            );
        }
        let left = operands[0];
        let right = operands[1];
        wdiff.left.filename = if left.is_empty() || left == OsStr::new("-") {
            None
        } else {
            Some(left.to_os_string())
        };
        wdiff.right.filename = if right.is_empty() || right == OsStr::new("-") {
            None
        } else {
            Some(right.to_os_string())
        };
        if wdiff.left.filename.is_none() && wdiff.right.filename.is_none() {
            let message = wdiff.catalog.t(
                "wdiff.error.one-stdin",
                "only one file may be standard input",
                &[],
            );
            program_fatal(&program_name, &mut err, &message);
        }
    }

    wdiff.run(&mut err);

    if wdiff.interrupted {
        return ExitCode::from(EXIT_ERROR as u8);
    }
    if wdiff.options.show_statistics {
        wdiff.print_statistics();
    }
    let difference = wdiff.count_isolated_left != 0
        || wdiff.count_isolated_right != 0
        || wdiff.count_changed_left != 0
        || wdiff.count_changed_right != 0;
    ExitCode::from(if difference { EXIT_DIFFERENCE as u8 } else { 0 })
}
