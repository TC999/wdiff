//! mdiff 入口：选项解析、输入、聚类与输出接线。
//!
//! 选项语义逐条对应 upstream/wdiff-1.2.3/src/mdiff.c 的 main（4010–4418）；
//! 尚未实现的选项按 C 的 UNIMPLEMENTED 打印提示后继续。

use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;

use wdiff::cli::{ArgKind, LongOption, Parser};
use wdiff::i18n::{Arg, Catalog};
use wdiff::mdiff::input::{read_input, study_all_inputs_with_patterns, InputError};
use wdiff::mdiff::output::{
    initialize_strings, relist_annotated_files, relist_merged_lines, relist_merged_words,
    InputEmphasis, ListingAllowed, OutputOptions, OutputState,
};
use wdiff::mdiff::{
    prepare_clusters, prepare_indirects, prepare_mergings, InputRange, StudyOptions,
};
use wdiff::pipe::WriterPipe;

/// 对应 C 的 OPTION_STRING。
const OPTSTRING: &str = "0123ABC::D:F:GHI:J:KL:NO:PQ:RS:TU::VWX:Y:Z:abc::dehijklmnopqrs:tu::vw:xyz";

const GTYPE_GROUP_FORMAT_OPTION: i32 = 10;
const HORIZON_LINES_OPTION: i32 = 11;
const LEFT_COLUMN_OPTION: i32 = 12;
const LINE_FORMAT_OPTION: i32 = 13;
const LTYPE_LINE_FORMAT_OPTION: i32 = 14;
const SUPPRESS_COMMON_LINES_OPTION: i32 = 15;
const TOLERANCE_OPTION: i32 = 16;

static LONG_OPTIONS: &[LongOption] = &[
    LongOption::new("auto-pager", ArgKind::None, b'A' as i32),
    LongOption::new("avoid-wraps", ArgKind::None, b'm' as i32),
    LongOption::new("brief", ArgKind::None, b'q' as i32),
    LongOption::new("context", ArgKind::Optional, b'c' as i32),
    LongOption::new("debugging", ArgKind::None, b'0' as i32),
    LongOption::new("ed", ArgKind::None, b'e' as i32),
    LongOption::new("exclude-from", ArgKind::Required, b'X' as i32),
    LongOption::new("exclude", ArgKind::Required, b'x' as i32),
    LongOption::new("expand-tabs", ArgKind::None, b't' as i32),
    LongOption::new(
        "GTYPE-group-format",
        ArgKind::Required,
        GTYPE_GROUP_FORMAT_OPTION,
    ),
    LongOption::with_flag("help", ArgKind::None, 1),
    LongOption::new("horizon-lines", ArgKind::Required, HORIZON_LINES_OPTION),
    LongOption::new("ifdef", ArgKind::Required, b'D' as i32),
    LongOption::new("ignore-all-space", ArgKind::None, b'w' as i32),
    LongOption::new("ignore-blank-lines", ArgKind::None, b'B' as i32),
    LongOption::new("ignore-case", ArgKind::None, b'i' as i32),
    LongOption::new("ignore-matching-lines", ArgKind::Required, b'I' as i32),
    LongOption::new("ignore-space-change", ArgKind::None, b'b' as i32),
    LongOption::new("initial-tab", ArgKind::None, b'T' as i32),
    LongOption::new("item-regexp", ArgKind::Required, b'O' as i32),
    LongOption::new("label", ArgKind::Required, b'L' as i32),
    LongOption::new("left-column", ArgKind::None, LEFT_COLUMN_OPTION),
    LongOption::new("less-mode", ArgKind::None, b'k' as i32),
    LongOption::new("line-format", ArgKind::Required, LINE_FORMAT_OPTION),
    LongOption::new(
        "LTYPE-line-format",
        ArgKind::Required,
        LTYPE_LINE_FORMAT_OPTION,
    ),
    LongOption::new("minimal", ArgKind::None, b'd' as i32),
    LongOption::new("minimum-size", ArgKind::Required, b'J' as i32),
    LongOption::new("new-file", ArgKind::None, b'N' as i32),
    LongOption::new("no-common", ArgKind::None, b'3' as i32),
    LongOption::new("no-deleted", ArgKind::None, b'1' as i32),
    LongOption::new("no-init-term", ArgKind::None, b'K' as i32),
    LongOption::new("no-inserted", ArgKind::None, b'2' as i32),
    LongOption::new("ignore-delimiters", ArgKind::None, b'j' as i32),
    LongOption::new("paginate", ArgKind::None, b'l' as i32),
    LongOption::new("printer", ArgKind::None, b'o' as i32),
    LongOption::new("rcs", ArgKind::None, b'n' as i32),
    LongOption::new("recursive", ArgKind::None, b'r' as i32),
    LongOption::new("relist-files", ArgKind::None, b'G' as i32),
    LongOption::new("report-identical-files", ArgKind::None, b's' as i32),
    LongOption::new("show-c-function", ArgKind::None, b'p' as i32),
    LongOption::new("show-function-line", ArgKind::Required, b'F' as i32),
    // 上游把 long show-links 映射到 'R'（短选项 -R 实际是 insert_stop），
    // 导致 --show-links 不生效；这里照搬源码行为。
    LongOption::new("show-links", ArgKind::None, b'R' as i32),
    LongOption::new("side-by-side", ArgKind::None, b'y' as i32),
    LongOption::new("speed-large-files", ArgKind::None, b'H' as i32),
    LongOption::new("starting-file", ArgKind::Required, b'S' as i32),
    LongOption::new("string", ArgKind::Optional, b'Z' as i32),
    LongOption::new(
        "suppress-common-lines",
        ArgKind::None,
        SUPPRESS_COMMON_LINES_OPTION,
    ),
    LongOption::new("terminal", ArgKind::None, b'z' as i32),
    LongOption::new("text", ArgKind::None, b'a' as i32),
    LongOption::new("tolerance", ArgKind::Required, TOLERANCE_OPTION),
    LongOption::new("unidirectional-new-file", ArgKind::None, b'P' as i32),
    LongOption::new("unified", ArgKind::Optional, b'u' as i32),
    LongOption::new("verbose", ArgKind::None, b'v' as i32),
    LongOption::with_flag("version", ArgKind::None, 1),
    LongOption::new("width", ArgKind::Required, b'w' as i32),
    LongOption::new("word-mode", ArgKind::Required, b'W' as i32),
];

#[derive(Clone, Debug)]
struct Options {
    debugging: bool,
    verbose: bool,
    inhibit_left: bool,
    inhibit_right: bool,
    inhibit_common: bool,
    delete_start: Option<String>,
    delete_stop: Option<String>,
    insert_start: Option<String>,
    insert_stop: Option<String>,
    autopager: bool,
    ignore_blank_lines: bool,
    ignore_case: bool,
    ignore_space_change: bool,
    ignore_all_space: bool,
    ignore_delimiters: bool,
    relist_files: bool,
    minimum_size: i32,
    context: bool,
    unified: bool,
    word_mode: bool,
    initial_tab: bool,
    show_links: bool,
    expand_tabs: bool,
    overstrike: bool,
    overstrike_for_less: bool,
    find_termcap: i8,
    avoid_wraps: bool,
    paginate: bool,
    tolerance: i32,
    ignore_patterns: Vec<regex::bytes::Regex>,
}

impl Options {
    fn new() -> Self {
        Self {
            debugging: false,
            verbose: false,
            inhibit_left: false,
            inhibit_right: false,
            inhibit_common: false,
            delete_start: None,
            delete_stop: None,
            insert_start: None,
            insert_stop: None,
            autopager: false,
            ignore_blank_lines: false,
            ignore_case: false,
            ignore_space_change: false,
            ignore_all_space: false,
            ignore_delimiters: false,
            relist_files: false,
            minimum_size: -1,
            context: false,
            unified: false,
            word_mode: false,
            initial_tab: false,
            show_links: false,
            expand_tabs: false,
            overstrike: false,
            overstrike_for_less: false,
            find_termcap: -1,
            avoid_wraps: false,
            paginate: false,
            tolerance: 0,
            ignore_patterns: Vec::new(),
        }
    }
}

/// 输出目标；对应 C 的 output_file 与 writepipe 分支。
enum Output {
    Stdout(io::Stdout),
    Stderr(io::Stderr),
    Pager(WriterPipe),
}

impl Write for Output {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Output::Stdout(out) => out.write(buffer),
            Output::Stderr(err) => err.write(buffer),
            Output::Pager(pipe) => pipe.stdin().write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Output::Stdout(out) => out.flush(),
            Output::Stderr(err) => err.flush(),
            Output::Pager(pipe) => pipe.stdin().flush(),
        }
    }
}

/// 启动分页器或选择输出流；对应 C 的 launch_output_program。
///
/// -l 使用 pr；-A 在 stdout 为终端时使用 WDIFF_PAGER/PAGER。
/// -G 的每文件 pr（-h 文件名）尚未实现，这里对所有模式使用一次 pr。
fn launch_output_program(options: &Options, program: &str, err: &mut impl Write) -> Output {
    if options.paginate {
        let args = [OsString::from("-f")];
        match wdiff::pipe::spawn_writer(OsStr::new("pr"), &args) {
            Ok(writer) => return Output::Pager(writer),
            Err(error) => fatal(program, &format!("pr: {}", io_error_text(&error)), err),
        }
    }

    let pager = if options.autopager && io::stdout().is_terminal() {
        std::env::var_os("WDIFF_PAGER").or_else(|| std::env::var_os("PAGER"))
    } else {
        None
    };
    if let Some(pager) = pager.filter(|value| !value.is_empty()) {
        if std::env::var_os("LESS").is_none() {
            std::env::set_var("LESS", "-X -R");
        } else {
            let existing = std::env::var("LESS").unwrap_or_default();
            std::env::set_var("LESS", format!("-X -R {}", existing));
        }
        match wdiff::pipe::spawn_writer(&pager, &[]) {
            Ok(writer) => return Output::Pager(writer),
            Err(error) => fatal(
                program,
                &format!("{}: {}", pager.to_string_lossy(), io_error_text(&error)),
                err,
            ),
        }
    }

    if options.debugging {
        Output::Stderr(io::stderr())
    } else {
        Output::Stdout(io::stdout())
    }
}

fn io_error_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(index) => text[..index].to_string(),
        None => text,
    }
}

fn fatal(program: &str, message: &str, err: &mut impl Write) -> ! {
    let _ = writeln!(err, "{}: {}", program, message);
    let _ = err.flush();
    std::process::exit(2);
}

/// usage 输出的各行；空 key 表示空行。对应 C 的 usage 文本。
const USAGE_LINES: &[(&str, &str)] = &[
    (
        "mdiff.usage.title1",
        "mdiff - Studies multiple files and searches for similar sequences, it then",
    ),
    (
        "mdiff.usage.title2",
        "produces possibly detailed lists of differences and similarities.",
    ),
    ("", ""),
    (
        "mdiff.usage.usage",
        "Usage: {$program} [OPTION]... [FILE]...",
    ),
    ("", ""),
    ("mdiff.usage.operation", "Operation modes:"),
    ("mdiff.usage.help", "  -h                     (ignored)"),
    (
        "mdiff.usage.verbose",
        "  -v, --verbose          report a few statistics on stderr",
    ),
    (
        "mdiff.usage.help-option",
        "      --help             display this help then exit",
    ),
    (
        "mdiff.usage.version-option",
        "      --version          display program version then exit",
    ),
    ("", ""),
    ("mdiff.usage.formatting", "Formatting output:"),
    (
        "mdiff.usage.initial-tab",
        "  -T, --initial-tab       produce TAB instead of initial space",
    ),
    (
        "mdiff.usage.paginate",
        "  -l, --paginate          paginate output through \x60pr'",
    ),
    (
        "mdiff.usage.string",
        "  -S, --string[=STRING]   take note of another user STRING",
    ),
    (
        "mdiff.usage.show-links",
        "  -V, --show-links        give file and line references in annotations",
    ),
    (
        "mdiff.usage.expand-tabs",
        "  -t, --expand-tabs       expand tabs to spaces in the output",
    ),
    ("", ""),
    ("mdiff.usage.debugging-header", "Debugging:"),
    (
        "mdiff.usage.debugging",
        "  -0, --debugging   output many details about what is going on",
    ),
    ("", ""),
    ("mdiff.usage.word-header", "Word mode options:"),
    (
        "mdiff.usage.no-deleted",
        "  -1, --no-deleted           inhibit output of deleted words",
    ),
    (
        "mdiff.usage.no-inserted",
        "  -2, --no-inserted          inhibit output of inserted words",
    ),
    (
        "mdiff.usage.no-common",
        "  -3, --no-common            inhibit output of common words",
    ),
    (
        "mdiff.usage.auto-pager",
        "  -A, --auto-pager           automatically calls a pager",
    ),
    (
        "mdiff.usage.less-mode",
        "  -k, --less-mode            variation of printer mode for \"less\"",
    ),
    (
        "mdiff.usage.avoid-wraps",
        "  -m, --avoid-wraps          do not extend fields through newlines",
    ),
    (
        "mdiff.usage.printer",
        "  -o, --printer              overstrike as for printers",
    ),
    (
        "mdiff.usage.terminal",
        "  -z, --terminal             use termcap as for terminal displays",
    ),
    (
        "mdiff.usage.item-regexp",
        "  -O, --item-regexp=REGEXP   compare items as defined by REGEXP",
    ),
    (
        "mdiff.usage.word-mode",
        "  -W, --word-mode            compare words instead of lines",
    ),
    ("", ""),
    (
        "mdiff.usage.stdin",
        "With no FILE, or when FILE is -, read standard input.",
    ),
    ("", ""),
    ("mdiff.usage.bugs", "Report bugs to <wdiff-bugs@gnu.org>."),
];

/// 输出用法信息并退出；对应 C 的 usage。
fn usage(
    catalog: &Catalog,
    program: &str,
    status: i32,
    out: &mut impl Write,
    err: &mut impl Write,
) -> ! {
    if status != 0 {
        let message = catalog.t(
            "mdiff.error.try-help",
            "Try \x60{$program} --help' for more information.",
            &[("program", Arg::Str(program))],
        );
        let _ = writeln!(err, "{}", message);
        let _ = err.flush();
    } else {
        let args = [("program", Arg::Str(program))];
        for (key, english) in USAGE_LINES {
            if key.is_empty() {
                let _ = writeln!(out);
            } else {
                let line = catalog.t(key, english, &args);
                let _ = writeln!(out, "{}", line);
            }
        }
        let _ = out.flush();
    }
    std::process::exit(status);
}

/// 输出版本并退出；对应 C 的 --version 分支。
fn print_version(out: &mut impl Write) -> ! {
    let _ = writeln!(out, "mdiff (GNU wdiff) 1.2.3");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Copyright (C) 1992-2026 Free Software Foundation, Inc."
    );
    let _ = writeln!(
        out,
        "This is free software; see the source for copying conditions.  There is NO"
    );
    let _ = writeln!(
        out,
        "warranty; not even for MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Written by Franc,ois Pinard <pinard@iro.umontreal.ca>."
    );
    let _ = out.flush();
    std::process::exit(0);
}

fn compile_regex(pattern: &str, program: &str, err: &mut impl Write) -> regex::bytes::Regex {
    match regex::bytes::Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => fatal(
            program,
            &format!("{} (for regexp \x60{}')", error, pattern),
            err,
        ),
    }
}

fn unimplemented(catalog: &Catalog, program: &str, option: &str, err: &mut impl Write) {
    let message = catalog.t(
        "mdiff.option-unimplemented",
        "ignoring option {$option} (not implemented)",
        &[("option", Arg::Str(option))],
    );
    let _ = writeln!(err, "{}: {}", program, message);
}

fn atoi(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let mut negative = false;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        negative = bytes[index] == b'-';
        index += 1;
    }
    let mut value: i64 = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        value = value * 10 + i64::from(bytes[index] - b'0');
        if value > i64::from(i32::MAX) {
            value = i64::from(i32::MAX);
            break;
        }
        index += 1;
    }
    let value = value as i32;
    if negative {
        -value
    } else {
        value
    }
}

fn arg_string(matched: &wdiff::cli::OptMatch) -> Option<String> {
    matched
        .arg
        .as_ref()
        .map(|value| value.to_string_lossy().into_owned())
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let program = argv
        .first()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mdiff".to_string());
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();

    let catalog = Catalog::load("wdiff");
    let mut options = Options::new();
    let mut parser = Parser::new(&argv[1..], OPTSTRING, LONG_OPTIONS);
    for item in parser.by_ref() {
        match item {
            Err(error) => {
                let _ = err.write_all(error.message(&program).as_bytes());
                usage(&catalog, &program, 2, &mut out, &mut err);
            }
            Ok(matched) => {
                if matched.name == Some("help") {
                    usage(&catalog, &program, 0, &mut out, &mut err);
                }
                if matched.name == Some("version") {
                    print_version(&mut out);
                }
                match matched.val as u8 {
                    b'0' => {
                        options.debugging = true;
                        options.verbose = true;
                        wdiff::mdiff::set_debugging(true);
                    }
                    b'1' => options.inhibit_left = true,
                    b'2' => options.inhibit_right = true,
                    b'3' => options.inhibit_common = true,
                    b'A' => options.autopager = true,
                    b'B' => options.ignore_blank_lines = true,
                    b'D' => unimplemented(&catalog, &program, "--ifdef", &mut err),
                    b'F' => unimplemented(&catalog, &program, "--show-function-line", &mut err),
                    b'G' => options.relist_files = true,
                    b'H' => unimplemented(&catalog, &program, "--speed-large-files", &mut err),
                    b'I' => {
                        if let Some(arg) = arg_string(&matched) {
                            options
                                .ignore_patterns
                                .push(compile_regex(&arg, &program, &mut err));
                        }
                    }
                    b'J' => {
                        if let Some(arg) = arg_string(&matched) {
                            options.minimum_size = atoi(&arg);
                        }
                    }
                    b'K' | b'z' => {
                        if options.find_termcap < 0 {
                            options.find_termcap = 1;
                        }
                    }
                    b'L' => unimplemented(&catalog, &program, "--label", &mut err),
                    b'N' => unimplemented(&catalog, &program, "--new-file", &mut err),
                    b'O' => {
                        unimplemented(&catalog, &program, "--compare-words", &mut err);
                        if let Some(arg) = arg_string(&matched) {
                            let _ = compile_regex(&arg, &program, &mut err);
                        }
                    }
                    b'P' => {
                        unimplemented(&catalog, &program, "--unidirectional-new-file", &mut err)
                    }
                    b'Q' => options.insert_start = arg_string(&matched),
                    b'R' => options.insert_stop = arg_string(&matched),
                    b'S' => unimplemented(&catalog, &program, "--starting-file", &mut err),
                    b'T' => options.initial_tab = true,
                    b'U' | b'u' => {
                        unimplemented(&catalog, &program, "--unified", &mut err);
                        options.unified = true;
                    }
                    b'V' => options.show_links = true,
                    b'W' => options.word_mode = true,
                    b'X' => unimplemented(&catalog, &program, "--exclude-from", &mut err),
                    b'Y' => options.delete_start = arg_string(&matched),
                    b'Z' => options.delete_stop = arg_string(&matched),
                    b'a' => unimplemented(&catalog, &program, "--text", &mut err),
                    b'b' => {
                        options.ignore_space_change = true;
                        options.ignore_blank_lines = true;
                    }
                    b'C' | b'c' => {
                        unimplemented(&catalog, &program, "--context", &mut err);
                        options.context = true;
                    }
                    b'd' => unimplemented(&catalog, &program, "--minimal", &mut err),
                    b'e' => unimplemented(&catalog, &program, "--ed", &mut err),
                    b'i' => options.ignore_case = true,
                    b'j' => options.ignore_delimiters = true,
                    b'k' => {
                        if options.find_termcap < 0 {
                            options.find_termcap = 0;
                        }
                        options.overstrike = true;
                        options.overstrike_for_less = true;
                    }
                    b'l' => options.paginate = true,
                    b'm' => options.avoid_wraps = true,
                    b'n' => unimplemented(&catalog, &program, "--rcs", &mut err),
                    b'o' => options.overstrike = true,
                    b'p' => unimplemented(&catalog, &program, "--show-c-function", &mut err),
                    b'q' => unimplemented(&catalog, &program, "--brief", &mut err),
                    b'r' => unimplemented(&catalog, &program, "--recursive", &mut err),
                    b't' => {
                        options.expand_tabs = true;
                        unimplemented(&catalog, &program, "--expand-tabs", &mut err);
                    }
                    b'v' => options.verbose = true,
                    b'w' => options.ignore_all_space = true,
                    b'x' => unimplemented(&catalog, &program, "--exclude", &mut err),
                    b'y' => unimplemented(&catalog, &program, "--side-by-side", &mut err),
                    10 => unimplemented(&catalog, &program, "--gtype-group-format", &mut err),
                    11 => unimplemented(&catalog, &program, "--horizon-lines", &mut err),
                    12 => unimplemented(&catalog, &program, "--left-column", &mut err),
                    13 => unimplemented(&catalog, &program, "--line-format", &mut err),
                    14 => unimplemented(&catalog, &program, "--ltype-line-format", &mut err),
                    15 => unimplemented(&catalog, &program, "--suppress-common-lines", &mut err),
                    16 => {
                        unimplemented(&catalog, &program, "--tolerance", &mut err);
                        if let Some(arg) = arg_string(&matched) {
                            options.tolerance = atoi(&arg);
                        }
                    }
                    _ => usage(&catalog, &program, 2, &mut out, &mut err),
                }
            }
        }
    }

    if options.minimum_size < 0 {
        options.minimum_size = if options.relist_files {
            if options.word_mode {
                10
            } else {
                5
            }
        } else {
            1
        };
    }

    let operands = parser.operands();
    if !options.relist_files && options.word_mode && operands.len() != 2 {
        let message = catalog.t(
            "mdiff.error.word-two-files",
            "word merging for two files only (so far)",
            &[],
        );
        let _ = writeln!(err, "{}: {}", program, message);
        usage(&catalog, &program, 2, &mut out, &mut err);
    }

    if options.find_termcap < 0 {
        options.find_termcap = i8::from(options.autopager && io::stdout().is_terminal());
    }

    // 读取全部输入。
    let mut sources = Vec::new();
    let mut stdin_data: Vec<u8> = Vec::new();
    let mut stdin_read = false;
    let mut stdin_used = false;
    if operands.is_empty() {
        if let Err(error) = io::stdin().read_to_end(&mut stdin_data) {
            fatal(
                &program,
                &format!("<stdin>: {}", io_error_text(&error)),
                &mut err,
            );
        }
        stdin_read = true;
        match read_input("-", &stdin_data, &mut stdin_used) {
            Ok(source) => sources.push(source),
            Err(error) => report_input_error(&catalog, &program, error, &mut err),
        }
    } else {
        for operand in operands {
            let name = operand.to_string_lossy().into_owned();
            let data: &[u8] = if name.is_empty() || name == "-" {
                if !stdin_read {
                    stdin_read = true;
                    if let Err(error) = io::stdin().read_to_end(&mut stdin_data) {
                        fatal(
                            &program,
                            &format!("<stdin>: {}", io_error_text(&error)),
                            &mut err,
                        );
                    }
                }
                stdin_data.as_slice()
            } else {
                &[]
            };
            match read_input(&name, data, &mut stdin_used) {
                Ok(source) => sources.push(source),
                Err(error) => report_input_error(&catalog, &program, error, &mut err),
            }
        }
    }
    let _ = stdin_read;

    let study_options = StudyOptions {
        word_mode: options.word_mode,
        ignore_all_space: options.ignore_all_space,
        ignore_space_change: options.ignore_space_change,
        ignore_case: options.ignore_case,
        ignore_blank_lines: options.ignore_blank_lines,
        ignore_delimiters: options.ignore_delimiters,
    };

    // 选项与两输入检查发生在 study 之前（对应 C 的 main 顺序）。
    let mut allowed = ListingAllowed {
        left: true,
        right: true,
        common: true,
    };
    if sources.len() == 2 {
        allowed.left = !options.inhibit_left;
        allowed.right = !options.inhibit_right;
        allowed.common = !options.inhibit_common;
    } else if options.inhibit_left
        || options.inhibit_right
        || options.inhibit_common
        || options.delete_start.is_some()
        || options.delete_stop.is_some()
        || options.insert_start.is_some()
        || options.insert_stop.is_some()
    {
        let message = catalog.t(
            "mdiff.error.two-inputs-options",
            "options -123RSYZ meaningful only when two inputs",
            &[],
        );
        let _ = writeln!(err, "{}: {}", program, message);
    }

    let studied = study_all_inputs_with_patterns(sources, &study_options, &options.ignore_patterns);
    let items = studied.items;
    let mut inputs = studied.inputs;

    if options.verbose {
        for input in &inputs {
            let count = input.reported_items;
            let message = catalog.tn(
                "mdiff.stats.reading",
                "Reading {$file}, {$count} item",
                "Reading {$file}, {$count} items",
                count as i64,
                &[("file", Arg::Str(&input.file_name))],
            );
            let _ = writeln!(err, "{}", message);
        }
        let items_count = items.len() - inputs.len() - 1;
        let files = catalog.tn(
            "mdiff.stats.file-count",
            "{$count} file",
            "{$count} files",
            inputs.len() as i64,
            &[],
        );
        let items_text = catalog.tn(
            "mdiff.stats.item-count",
            "{$count} item",
            "{$count} items",
            items_count as i64,
            &[],
        );
        let message = catalog.t(
            "mdiff.stats.read-summary",
            "Read summary: {$files}, {$items}",
            &[
                ("files", Arg::Str(&files)),
                ("items", Arg::Str(&items_text)),
            ],
        );
        let _ = writeln!(err, "{}", message);
    }

    if options.debugging {
        wdiff::mdiff::debug_dump_study(&items, &inputs);
    }

    let ranges: Vec<InputRange> = inputs
        .iter()
        .map(|input| InputRange {
            first_item: input.first_item,
            item_limit: input.item_limit,
        })
        .collect();

    let clustering = prepare_clusters(&items, options.minimum_size, options.tolerance);
    let indirect = prepare_indirects(&items, &clustering);
    if options.verbose {
        let clusters = catalog.tn(
            "mdiff.stats.cluster-count",
            "{$count} cluster",
            "{$count} clusters",
            clustering.clusters.len() as i64,
            &[],
        );
        let members = catalog.tn(
            "mdiff.stats.member-count",
            "{$count} member",
            "{$count} members",
            clustering.members.len() as i64,
            &[],
        );
        let message = catalog.t(
            "mdiff.stats.work-summary",
            "Work summary: {$clusters}, {$members}",
            &[
                ("clusters", Arg::Str(&clusters)),
                ("members", Arg::Str(&members)),
            ],
        );
        let _ = writeln!(err, "{}", message);
    }
    let mergings = if options.relist_files {
        None
    } else {
        let mergings = prepare_mergings(&items, &clustering, &indirect, &ranges);
        if options.verbose {
            let clusters = catalog.tn(
                "mdiff.stats.cluster-count",
                "{$count} cluster",
                "{$count} clusters",
                clustering.clusters.len() as i64,
                &[],
            );
            let members = catalog.tn(
                "mdiff.stats.member-count",
                "{$count} member",
                "{$count} members",
                clustering.members.len() as i64,
                &[],
            );
            let overlaps = catalog.tn(
                "mdiff.stats.overlap-count",
                "{$count} overlap",
                "{$count} overlaps",
                mergings.overlaps as i64,
                &[],
            );
            let message = catalog.t(
                "mdiff.stats.work-summary-overlaps",
                "Work summary: {$clusters}, {$members}, {$overlaps}",
                &[
                    ("clusters", Arg::Str(&clusters)),
                    ("members", Arg::Str(&members)),
                    ("overlaps", Arg::Str(&overlaps)),
                ],
            );
            let _ = writeln!(err, "{}", message);
        }
        Some(mergings)
    };

    if inputs.len() == 2 {
        if let Some(value) = &options.delete_start {
            inputs[0].emphasis.user_start = Some(value.clone().into_bytes());
        }
        if let Some(value) = &options.delete_stop {
            inputs[0].emphasis.user_stop = Some(value.clone().into_bytes());
        }
        if let Some(value) = &options.insert_start {
            inputs[1].emphasis.user_start = Some(value.clone().into_bytes());
        }
        if let Some(value) = &options.insert_stop {
            inputs[1].emphasis.user_stop = Some(value.clone().into_bytes());
        }
    }

    let mut emphases: Vec<InputEmphasis> =
        inputs.iter().map(|input| input.emphasis.clone()).collect();
    initialize_strings(&mut emphases, options.overstrike, options.find_termcap == 1);
    for (input, emphasis) in inputs.iter_mut().zip(emphases) {
        input.emphasis = emphasis;
    }

    let output = if options.relist_files && options.paginate {
        Output::Stdout(io::stdout())
    } else {
        launch_output_program(&options, &program, &mut err)
    };
    let mut state = OutputState::new(
        output,
        OutputOptions {
            overstrike: options.overstrike,
            overstrike_for_less: options.overstrike_for_less,
            expand_tabs: options.expand_tabs,
            initial_tab: options.initial_tab,
            word_mode: options.word_mode,
            avoid_wraps: options.avoid_wraps,
            find_termcap: options.find_termcap == 1,
        },
    );

    let mut difference = false;
    if options.relist_files {
        let mut start_page = |channel: &mut Output, title: &str| -> io::Result<()> {
            if let Output::Pager(pipe) = channel {
                let _ = pipe.wait();
            }
            let args = [
                OsString::from("-f"),
                OsString::from("-h"),
                OsString::from(title),
            ];
            match wdiff::pipe::spawn_writer(OsStr::new("pr"), &args) {
                Ok(pipe) => {
                    *channel = Output::Pager(pipe);
                    Ok(())
                }
                Err(error) => Err(error),
            }
        };
        let mut finish_page = |channel: &mut Output| -> io::Result<()> {
            if let Output::Pager(pipe) = channel {
                let _ = pipe.wait();
            }
            *channel = Output::Stdout(io::stdout());
            Ok(())
        };
        if let Err(error) = relist_annotated_files(
            &mut state,
            &items,
            &clustering,
            &indirect,
            &mut inputs,
            options.show_links,
            options.paginate,
            &mut start_page,
            &mut finish_page,
        ) {
            fatal(&program, &io_error_text(&error), &mut err);
        }
    } else if options.context || options.unified {
        let mergings = mergings.as_ref().expect("mergings");
        let _ = relist_merged_lines(
            &mut state,
            &items,
            &clustering,
            &mergings.mergings,
            &mut inputs,
        );
    } else if options.word_mode {
        let mergings = mergings.as_ref().expect("mergings");
        let mut stats = io::stdout();
        if let Ok(value) = relist_merged_words(
            &mut state,
            &mut stats,
            &items,
            &clustering,
            &mergings.mergings,
            &mut inputs,
            allowed,
            options.verbose,
        ) {
            difference = value;
        }
    }

    let _ = state.out.flush();
    if let Output::Pager(pipe) = &mut state.out {
        let _ = pipe.wait();
    }
    if difference {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn report_input_error(
    catalog: &Catalog,
    program: &str,
    error: InputError,
    err: &mut impl Write,
) -> ! {
    match error {
        InputError::OnlyOneStdin => {
            let message = catalog.t(
                "mdiff.error.only-one-stdin",
                "only one file may be standard input",
                &[],
            );
            fatal(program, &message, err)
        }
        InputError::DirectoryNotSupported => {
            let message = catalog.t("mdiff.error.directories", "directories not supported", &[]);
            fatal(program, &message, err)
        }
        InputError::Io { file_name, source } => fatal(
            program,
            &format!("{}: {}", file_name, io_error_text(&source)),
            err,
        ),
    }
}
