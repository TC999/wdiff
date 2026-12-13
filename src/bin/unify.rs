//! unify -- 在 unified diff 与 context diff 之间转换。
//!
//! 对应 upstream/wdiff-1.2.3/src/unify.c（Wayne Davison 的 unidiff）。
//! 状态机、链表合并、行号修正与输出顺序逐条移植；读入按 C 的 fgets
//! 2048 字节缓冲语义分块，保超长行的行为一致。

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::process::ExitCode;

use wdiff::cli::{ArgKind, LongOption, Parser};
use wdiff::i18n::{Arg, Catalog};
use wdiff::{PACKAGE, UPSTREAM_VERSION};

const OPTSTRING: &str = "=ceopPsUu";

static LONG_OPTIONS: &[LongOption] = &[
    LongOption::new("context-diffs", ArgKind::None, 'c' as i32),
    LongOption::new("echo-comments", ArgKind::None, 'e' as i32),
    LongOption::with_flag("help", ArgKind::None, 1),
    LongOption::new("old-diffs", ArgKind::None, 'o' as i32),
    LongOption::new("patch-format", ArgKind::None, 'p' as i32),
    LongOption::new("strip-comments", ArgKind::None, 's' as i32),
    LongOption::new("unidiffs", ArgKind::None, 'u' as i32),
    LongOption::new("use-equals", ArgKind::None, '=' as i32),
    LongOption::with_flag("version", ArgKind::None, 1),
];

const USAGE_LINES: &[(&str, &str)] = &[
    (
        "unify.usage.title",
        "unify - Transforms context diffs into unidiffs, or vice-versa.",
    ),
    ("", ""),
    ("unify.usage.usage", "Usage: {$program} [OPTION]... [FILE]"),
    ("", ""),
    (
        "unify.usage.context-diffs",
        "  -c, --context-diffs    force output to context diffs",
    ),
    (
        "unify.usage.echo-comments",
        "  -e, --echo-comments    echo comments to standard error",
    ),
    (
        "unify.usage.old-diffs",
        "  -o, --old-diffs        output old-style diffs, no matter what",
    ),
    (
        "unify.usage.patch-format",
        "  -p, --patch-format     generate patch format",
    ),
    (
        "unify.usage.same-as-p",
        "  -P                     same as -p",
    ),
    (
        "unify.usage.strip-comments",
        "  -s, --strip-comments   strip comment lines",
    ),
    (
        "unify.usage.unidiffs",
        "  -u, --unidiffs         force output to unidiffs",
    ),
    (
        "unify.usage.same-as-p-and-u",
        "  -U                     same as -p and -u",
    ),
    (
        "unify.usage.use-equals",
        "  -=, --use-equals       replace spaces by equal signs in unidiffs",
    ),
    (
        "unify.usage.help",
        "      --help             display this help then exit",
    ),
    (
        "unify.usage.version",
        "      --version          display program version then exit",
    ),
    ("", ""),
    (
        "unify.usage.stdin",
        "If FILE is not specified, read standard input.",
    ),
    ("", ""),
    ("unify.usage.bugs", "Report bugs to <wdiff-bugs@gnu.org>."),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OutputType {
    Undecided,
    Unidiff,
    Cdiff,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InputType {
    Undecided,
    Unidiff,
    Cdiff,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    FindNext,
    ParseUnidiff,
    UniLines,
    ParseCdiff,
    ParseOld,
    CheckOld,
    OldLines,
    ParseNew,
    NewLines,
}

struct Line {
    ty: u8,
    number: i64,
    text: Vec<u8>,
}

struct Unify {
    output_type: OutputType,
    input_type: InputType,
    force_old_style: bool,
    echo_comments: bool,
    strip_comments: bool,
    patch_format: bool,
    use_equals: bool,
    state: State,
    old_first: i64,
    old_last: i64,
    new_first: i64,
    new_last: i64,
    old_start: i64,
    old_end: i64,
    old_line: i64,
    new_start: i64,
    new_end: i64,
    new_line: i64,
    line_number: i64,
    found_index: bool,
    name: Vec<u8>,
    previous_start: u8,
    star_in_cdiff: u8,
    buffer: Vec<u8>,
    lines: Vec<Line>,
    head: Option<usize>,
    hold: Option<usize>,
}

impl Unify {
    fn new() -> Self {
        Self {
            output_type: OutputType::Undecided,
            input_type: InputType::Undecided,
            force_old_style: false,
            echo_comments: false,
            strip_comments: false,
            patch_format: false,
            use_equals: false,
            state: State::FindNext,
            old_first: 0,
            old_last: -1,
            new_first: 0,
            new_last: 0,
            old_start: 0,
            old_end: 0,
            old_line: 0,
            new_start: 0,
            new_end: 0,
            new_line: 0,
            line_number: 0,
            found_index: false,
            name: Vec::new(),
            previous_start: b' ',
            star_in_cdiff: b' ',
            buffer: Vec::new(),
            lines: Vec::new(),
            head: None,
            hold: None,
        }
    }

    fn add_line(&mut self, ty: u8, number: i64, text: &[u8]) {
        let position = self.hold.map(|index| index + 1).unwrap_or(0);
        self.lines.insert(
            position,
            Line {
                ty,
                number,
                text: text.to_vec(),
            },
        );
        self.hold = Some(position);
        if let Some(head) = self.head {
            if head >= position {
                self.head = Some(head + 1);
            }
        }
    }

    fn next_index(&self, index: Option<usize>) -> Option<usize> {
        let candidate = index.map(|value| value + 1).unwrap_or(0);
        (candidate < self.lines.len()).then_some(candidate)
    }

    fn generate_output(&mut self, out: &mut dyn Write) -> io::Result<()> {
        if self.old_last < 0 {
            return Ok(());
        }
        if self.output_type == OutputType::Unidiff {
            let old_count = if self.old_first != 0 {
                self.old_last - self.old_first + 1
            } else {
                0
            };
            let new_count = if self.new_first != 0 {
                self.new_last - self.new_first + 1
            } else {
                0
            };
            writeln!(
                out,
                "@@ -{},{} +{},{} @@",
                self.old_first, old_count, self.new_first, new_count
            )?;
            for line in &self.lines {
                let ty = if self.use_equals && line.ty == b' ' {
                    b'='
                } else {
                    line.ty
                };
                out.write_all(&[ty])?;
                out.write_all(&line.text)?;
            }
        } else {
            write!(out, "***************\n*** {}", self.old_first)?;
            if self.old_first == self.old_last {
                out.write_all(b" ****\n")?;
            } else {
                writeln!(out, ",{} ****", self.old_last)?;
            }

            let mut found_plus = true;
            let has_minus = self.lines.iter().any(|line| line.ty == b'-');
            if has_minus {
                found_plus = false;
                let mut character = b' ';
                let mut index = 0usize;
                while index < self.lines.len() {
                    match self.lines[index].ty {
                        b'-' => {
                            if character == b' ' {
                                let mut scan = index + 1;
                                while scan < self.lines.len() && self.lines[scan].ty == b'-' {
                                    scan += 1;
                                }
                                if scan < self.lines.len() && self.lines[scan].ty == b'+' {
                                    while scan < self.lines.len() && self.lines[scan].ty == b'+' {
                                        self.lines[scan].ty = b'!';
                                        scan += 1;
                                    }
                                    character = b'!';
                                } else {
                                    character = b'-';
                                }
                            }
                        }
                        b'+' | b'!' => {
                            found_plus = true;
                            index += 1;
                            continue;
                        }
                        b' ' => character = b' ',
                        _ => {}
                    }
                    out.write_all(&[character, b' '])?;
                    out.write_all(&self.lines[index].text)?;
                    index += 1;
                }
            }

            if self.new_first == self.new_last {
                writeln!(out, "--- {} ----", self.new_first)?;
            } else {
                writeln!(out, "--- {},{} ----", self.new_first, self.new_last)?;
            }
            if found_plus {
                for line in &self.lines {
                    if line.ty != b'-' {
                        out.write_all(&[line.ty, b' '])?;
                        out.write_all(&line.text)?;
                    }
                }
            }
        }

        self.lines.clear();
        self.head = None;
        self.hold = None;
        self.old_first = 0;
        self.new_first = 0;
        self.old_last = -1;
        self.new_last = 0;
        Ok(())
    }

    fn ensure_name(
        &self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) {
        if self.found_index {
            return;
        }
        if self.name.is_empty() {
            let message = catalog.t(
                "unify.error.no-name",
                "could not find a name for the diff at line {$line}",
                &[("line", Arg::Int(self.line_number))],
            );
            program_warning(program, err, &message);
        } else if self.patch_format {
            let name = if self.name.starts_with(b"./") {
                &self.name[2..]
            } else {
                &self.name
            };
            let _ = out.write_all(b"Index: ");
            let _ = out.write_all(name);
            let _ = out.write_all(b"\n");
        }
    }
}

fn at(buffer: &[u8], index: usize) -> u8 {
    buffer.get(index).copied().unwrap_or(0)
}

fn scan_integer(buffer: &[u8], mut cursor: usize) -> (i64, usize, bool) {
    while cursor < buffer.len()
        && matches!(buffer[cursor], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
    {
        cursor += 1;
    }
    let mut negative = false;
    match at(buffer, cursor) {
        b'+' => cursor += 1,
        b'-' => {
            negative = true;
            cursor += 1;
        }
        _ => {}
    }
    let digit_start = cursor;
    let mut value = 0i64;
    while cursor < buffer.len() && buffer[cursor].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(buffer[cursor] - b'0'));
        cursor += 1;
    }
    (
        if negative { -value } else { value },
        cursor,
        cursor > digit_start,
    )
}

enum OldHeader {
    Failed,
    Single(i64),
    Pair(i64, i64, Option<u8>),
}

fn parse_old_header(buffer: &[u8]) -> OldHeader {
    if !buffer.starts_with(b"*** ") {
        return OldHeader::Failed;
    }
    let mut cursor = 4usize;
    let (start, next, found) = scan_integer(buffer, cursor);
    cursor = next;
    if !found {
        return OldHeader::Failed;
    }
    if at(buffer, cursor) == b',' {
        cursor += 1;
        let (end, _next, found_end) = scan_integer(buffer, cursor);
        if found_end {
            while cursor < buffer.len()
                && matches!(buffer[cursor], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
            {
                cursor += 1;
            }
            let star = if cursor < buffer.len() {
                Some(buffer[cursor])
            } else {
                None
            };
            return OldHeader::Pair(start, end, star);
        }
        return OldHeader::Single(start);
    }
    OldHeader::Single(start)
}

enum NewHeader {
    Failed,
    Single(i64),
    Pair(i64, i64),
}

fn parse_new_header(buffer: &[u8]) -> NewHeader {
    if !buffer.starts_with(b"--- ") {
        return NewHeader::Failed;
    }
    let mut cursor = 4usize;
    let (start, next, found) = scan_integer(buffer, cursor);
    cursor = next;
    if !found {
        return NewHeader::Failed;
    }
    if at(buffer, cursor) == b',' {
        cursor += 1;
        let (end, _next, found_end) = scan_integer(buffer, cursor);
        if found_end {
            return NewHeader::Pair(start, end);
        }
    }
    NewHeader::Single(start)
}

fn program_warning(program: &str, err: &mut dyn Write, message: &str) {
    let _ = writeln!(err, "{}: {}", program, message);
}

fn program_fatal(program: &str, err: &mut dyn Write, message: &str) -> ! {
    program_warning(program, err, message);
    let _ = err.flush();
    std::process::exit(1);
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
            "unify.error.try-help",
            "try `{$program} --help' for more information",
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

fn print_version(out: &mut dyn Write) {
    let _ = writeln!(out, "unify (GNU {}) {}", PACKAGE, UPSTREAM_VERSION);
    let _ = out.write_all(
        b"\nCopyright (C) 1994-2026 Free Software Foundation, Inc.\n\
This is free software; see the source for copying conditions.  There is NO\n\
warranty; not even for MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.\n\
\n\
Written by Wayne Davison <davison@borland.com>.\n",
    );
    let _ = out.flush();
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let program_name = argv
        .first()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unify".to_string());

    let catalog = Catalog::load("unify");
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();

    let mut unify = Unify::new();
    let mut show_help = false;
    let mut show_version = false;

    let mut parser = Parser::new(&argv[1..], OPTSTRING, LONG_OPTIONS);
    for item in parser.by_ref() {
        match item {
            Err(error) => {
                let _ = err.write_all(error.message(&program_name).as_bytes());
                usage(&program_name, 1, &mut out, &mut err, &catalog);
            }
            Ok(matched) => {
                if let Some(value) = matched.flag {
                    match matched.name {
                        Some("help") => show_help = value != 0,
                        Some("version") => show_version = value != 0,
                        _ => {}
                    }
                    continue;
                }
                match matched.val as u8 {
                    b'=' => unify.use_equals = true,
                    b'c' => unify.output_type = OutputType::Cdiff,
                    b'e' => unify.echo_comments = true,
                    b'o' => unify.force_old_style = true,
                    b'p' | b'P' => unify.patch_format = true,
                    b's' => unify.strip_comments = true,
                    b'U' => {
                        unify.patch_format = true;
                        unify.output_type = OutputType::Unidiff;
                    }
                    b'u' => unify.output_type = OutputType::Unidiff,
                    _ => usage(&program_name, 1, &mut out, &mut err, &catalog),
                }
            }
        }
    }

    let operands = parser.operands();
    let mut input: Box<dyn BufRead> = if let Some(path) = operands.first() {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) => {
                let message = catalog.t(
                    "unify.error.open",
                    "unable to open `{$file}'",
                    &[("file", Arg::Str(&path.to_string_lossy()))],
                );
                let text = io_error_text(&error);
                program_fatal(&program_name, &mut err, &format!("{message}: {text}"));
            }
        };
        Box::new(BufReader::new(file))
    } else {
        Box::new(BufReader::new(io::stdin()))
    };
    if operands.len() > 1 {
        let message = catalog.t(
            "unify.error.only-one-file",
            "only one filename allowed",
            &[],
        );
        program_warning(&program_name, &mut err, &message);
        usage(&program_name, 1, &mut out, &mut err, &catalog);
    }

    if show_version {
        print_version(&mut out);
        return ExitCode::SUCCESS;
    }
    if show_help {
        usage(&program_name, 0, &mut out, &mut err, &catalog);
    }

    let code = run(
        &mut unify,
        &mut input,
        &mut out,
        &mut err,
        &program_name,
        &catalog,
    )
    .unwrap_or_else(|error| {
        program_fatal(&program_name, &mut err, &format!("read error: {error}"));
    });
    let _ = out.flush();
    ExitCode::from(code as u8)
}

fn io_error_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(index) => text[..index].to_string(),
        None => text,
    }
}

fn read_chunk(input: &mut dyn BufRead, leftover: &mut Vec<u8>) -> io::Result<Option<Vec<u8>>> {
    if leftover.is_empty() {
        let count = input.read_until(b'\n', leftover)?;
        if count == 0 {
            return Ok(None);
        }
    }
    let take = leftover.len().min(2047);
    Ok(Some(leftover.drain(..take).collect()))
}

fn run(
    unify: &mut Unify,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    err: &mut dyn Write,
    program: &str,
    catalog: &Catalog,
) -> io::Result<i32> {
    let mut leftover = Vec::new();
    while let Some(chunk) = read_chunk(input, &mut leftover)? {
        unify.line_number += 1;
        unify.buffer = chunk;
        let mut reprocess = true;
        while reprocess {
            reprocess = false;
            match unify.state {
                State::FindNext => {
                    if unify.state_find_next(out, err, program, catalog, &mut reprocess)? {
                        continue;
                    }
                }
                State::ParseUnidiff => {
                    unify.state_parse_unidiff(err, program, catalog, &mut reprocess)?;
                }
                State::UniLines => unify.state_uni_lines(out, err, program, catalog)?,
                State::ParseCdiff => {
                    unify.state_parse_cdiff(out, err, program, catalog, &mut reprocess)?;
                }
                State::ParseOld => unify.state_parse_old(out, err, program, catalog)?,
                State::CheckOld => {
                    unify.state_check_old(out, err, program, catalog, &mut reprocess)?
                }
                State::OldLines => unify.state_old_lines(err, program, catalog)?,
                State::ParseNew => unify.state_parse_new(err, program, catalog)?,
                State::NewLines => unify.state_new_lines(out, err, program, catalog)?,
            }
        }
    }
    unify.generate_output(out)?;
    Ok(0)
}

impl Unify {
    fn state_find_next(
        &mut self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
        reprocess: &mut bool,
    ) -> io::Result<bool> {
        let buffer = &self.buffer;
        if self.input_type != InputType::Cdiff && buffer.starts_with(b"@@ -") {
            self.input_type = InputType::Unidiff;
            if self.output_type == OutputType::Undecided {
                self.output_type = OutputType::Cdiff;
            }
            self.ensure_name(out, err, program, catalog);
            self.state = State::ParseUnidiff;
            *reprocess = true;
            return Ok(true);
        }
        if self.input_type != InputType::Unidiff && buffer.starts_with(b"********") {
            self.input_type = InputType::Cdiff;
            if self.output_type == OutputType::Undecided {
                self.output_type = OutputType::Unidiff;
            }
            self.ensure_name(out, err, program, catalog);
            self.state = State::ParseOld;
            return Ok(false);
        }

        if buffer.starts_with(b"Index:") {
            self.found_index = true;
            out.write_all(buffer)?;
        } else if buffer.starts_with(b"Prereq: ") {
            out.write_all(buffer)?;
        } else if buffer.starts_with(b"*** ")
            || buffer.starts_with(b"--- ")
            || buffer.starts_with(b"+++ ")
        {
            if !self.found_index {
                let mut cursor = 4usize;
                let mut length = 0usize;
                while cursor < buffer.len() && buffer[cursor] > b' ' && length < 255 {
                    cursor += 1;
                    length += 1;
                }
                if self.name.is_empty() || length < self.name.len() {
                    self.name = buffer[4..4 + length].to_vec();
                }
            }
            if !self.patch_format {
                let first = at(buffer, 0);
                let previous_is_star = self.previous_start == b'*';
                let pass_through = (self.output_type == OutputType::Unidiff
                    && (first == b'+' || (first == b'-' && !previous_is_star)))
                    || (self.output_type == OutputType::Cdiff
                        && (first == b'*' || (first == b'-' && previous_is_star)));
                if pass_through {
                    out.write_all(buffer)?;
                } else if first == b'*' || first == b'+' {
                    out.write_all(b"---")?;
                    out.write_all(&buffer[3..])?;
                } else if first == b'-' && previous_is_star {
                    out.write_all(b"+++")?;
                    out.write_all(&buffer[3..])?;
                } else {
                    out.write_all(b"***")?;
                    out.write_all(&buffer[3..])?;
                }
                self.previous_start = first;
            }
        } else if self.patch_format
            && (buffer.starts_with(b"Only in ")
                || buffer.starts_with(b"Common subdir")
                || buffer.starts_with(b"diff -")
                || buffer.starts_with(b"Binary files"))
        {
            if self.echo_comments {
                if !self.strip_comments {
                    err.write_all(b"!!! ")?;
                }
                err.write_all(buffer)?;
            }
        } else {
            if self.echo_comments {
                err.write_all(buffer)?;
            }
            if !self.strip_comments {
                out.write_all(buffer)?;
            }
        }
        Ok(false)
    }

    fn state_parse_unidiff(
        &mut self,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
        reprocess: &mut bool,
    ) -> io::Result<()> {
        let buffer = self.buffer.clone();
        if !buffer.starts_with(b"@@ -") {
            self.found_index = false;
            self.name.clear();
            self.state = State::FindNext;
            *reprocess = true;
            return Ok(());
        }
        let mut cursor = 4usize;
        let (old_start, next, _) = scan_integer(&buffer, cursor);
        cursor = next;
        self.old_start = old_start;
        let old_end;
        if at(&buffer, cursor) == b',' {
            cursor += 1;
            let (value, next, _) = scan_integer(&buffer, cursor);
            old_end = value;
            cursor = next + 1;
        } else {
            old_end = 1;
            cursor += 1;
        }
        if at(&buffer, cursor) != b'+' {
            let message = catalog.t(
                "unify.error.invalid-unified-header",
                "invalid unified diff header at line {$line}",
                &[("line", Arg::Int(self.line_number))],
            );
            program_fatal(program, err, &message);
        }
        cursor += 1;
        let (new_start, next, _) = scan_integer(&buffer, cursor);
        cursor = next;
        self.new_start = new_start;
        let new_end;
        if at(&buffer, cursor) == b',' {
            cursor += 1;
            let (value, next, _) = scan_integer(&buffer, cursor);
            new_end = value;
            cursor = next + 1;
        } else {
            new_end = 1;
            cursor += 1;
        }
        if at(&buffer, cursor) != b'@' {
            let message = catalog.t(
                "unify.error.invalid-unified-header",
                "invalid unified diff header at line {$line}",
                &[("line", Arg::Int(self.line_number))],
            );
            program_fatal(program, err, &message);
        }
        self.old_end = if self.old_start != 0 {
            self.old_start + old_end - 1
        } else {
            0
        };
        self.new_end = if self.new_start != 0 {
            self.new_start + new_end - 1
        } else {
            0
        };
        self.old_first = self.old_start;
        self.new_first = self.new_start;
        if self.old_start != 0 {
            self.old_line = self.old_start - 1;
        } else {
            self.old_line = 0;
            self.old_last = 0;
        }
        if self.new_start != 0 {
            self.new_line = self.new_start - 1;
        } else {
            self.new_line = 0;
            self.new_last = 0;
        }
        self.state = State::UniLines;
        Ok(())
    }

    fn state_uni_lines(
        &mut self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) -> io::Result<()> {
        let ty = at(&self.buffer, 0);
        match ty {
            b' ' | b'=' => {
                self.buffer[0] = b' ';
                self.old_line += 1;
                self.old_last = self.old_line;
                self.new_line += 1;
                self.new_last = self.new_line;
            }
            b'-' => {
                self.old_line += 1;
                self.old_last = self.old_line;
            }
            b'+' => {
                self.new_line += 1;
                self.new_last = self.new_line;
            }
            _ => {
                let message = catalog.t(
                    "unify.error.malformed-unified",
                    "malformed unified diff at line {$line}",
                    &[("line", Arg::Int(self.line_number))],
                );
                program_fatal(program, err, &message);
            }
        }
        let text = self.buffer[1..].to_vec();
        self.add_line(at(&self.buffer, 0), 0, &text);
        if self.old_line == self.old_end && self.new_line == self.new_end {
            self.generate_output(out)?;
            self.state = State::ParseUnidiff;
        }
        Ok(())
    }

    fn state_parse_cdiff(
        &mut self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
        reprocess: &mut bool,
    ) -> io::Result<()> {
        if !self.buffer.starts_with(b"********") {
            self.generate_output(out)?;
            self.found_index = false;
            self.name.clear();
            self.state = State::FindNext;
            *reprocess = true;
            return Ok(());
        }
        let _ = (err, program, catalog);
        self.state = State::ParseOld;
        Ok(())
    }

    fn state_parse_old(
        &mut self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) -> io::Result<()> {
        let buffer = self.buffer.clone();
        let mut star = b' ';
        match parse_old_header(&buffer) {
            OldHeader::Failed => {
                let message = catalog.t(
                    "unify.error.missing-old-header",
                    "context diff missing `old' header at line {$line}",
                    &[("line", Arg::Int(self.line_number))],
                );
                program_fatal(program, err, &message);
            }
            OldHeader::Single(start) => {
                self.old_start = start;
                self.old_end = start;
                star = b' ';
            }
            OldHeader::Pair(start, end, star_value) => {
                self.old_start = start;
                self.old_end = end;
                if self.force_old_style {
                    star = b' ';
                } else if let Some(value) = star_value {
                    star = value;
                }
            }
        }
        if self.old_last >= 0 {
            if self.old_start > self.old_last {
                self.generate_output(out)?;
            } else {
                self.star_in_cdiff = b' ';
                star = b' ';
                let mut head = self.head;
                while let Some(next) = self.next_index(head) {
                    if self.lines[next].number == self.old_start {
                        break;
                    }
                    head = Some(next);
                }
                self.head = head;
            }
        }
        self.old_line = self.old_start - 1;
        self.new_line = 0;
        if self.old_first == 0 {
            self.old_first = self.old_start;
        }
        self.star_in_cdiff = star;
        self.state = if self.old_start == 0 {
            State::ParseNew
        } else {
            State::CheckOld
        };
        Ok(())
    }

    fn state_check_old(
        &mut self,
        _out: &mut dyn Write,
        _err: &mut dyn Write,
        _program: &str,
        _catalog: &Catalog,
        reprocess: &mut bool,
    ) -> io::Result<()> {
        if self.buffer.starts_with(b"--- ") {
            self.state = State::ParseNew;
        } else {
            self.state = State::OldLines;
            self.hold = self.head;
        }
        *reprocess = true;
        Ok(())
    }

    fn state_old_lines(
        &mut self,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) -> io::Result<()> {
        if at(&self.buffer, 0) == b'\n' {
            self.buffer = b"  \n".to_vec();
        }
        if at(&self.buffer, 1) == b'\n' {
            self.buffer.truncate(1);
            self.buffer.push(b' ');
            self.buffer.push(b'\n');
        }
        if at(&self.buffer, 1) != b' ' {
            let message = catalog.t(
                "unify.error.malformed-context",
                "malformed context diff at line {$line}",
                &[("line", Arg::Int(self.line_number))],
            );
            program_fatal(program, err, &message);
        }
        let ty = match at(&self.buffer, 0) {
            b' ' => {
                self.new_line += 1;
                self.old_line += 1;
                b' '
            }
            b'-' | b'!' => {
                self.old_line += 1;
                b'-'
            }
            _ => {
                let message = catalog.t(
                    "unify.error.malformed-context",
                    "malformed context diff at line {$line}",
                    &[("line", Arg::Int(self.line_number))],
                );
                program_fatal(program, err, &message);
            }
        };
        if self.old_line > self.old_last {
            let text = self.buffer[2..].to_vec();
            self.add_line(ty, 0, &text);
            self.old_last = self.old_line;
            self.new_last = self.new_line;
        } else {
            loop {
                self.hold = self.next_index(self.hold);
                let Some(index) = self.hold else { break };
                if self.lines[index].ty != b'+' {
                    break;
                }
            }
            if ty != b' ' {
                if let Some(index) = self.hold {
                    self.lines[index].ty = ty;
                    self.lines[index].number = 0;
                }
            }
        }
        if self.old_line == self.old_end {
            self.state = State::ParseNew;
        }
        Ok(())
    }

    fn state_parse_new(
        &mut self,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) -> io::Result<()> {
        if at(&self.buffer, 0) == b'\n' {
            return Ok(());
        }
        match parse_new_header(&self.buffer) {
            NewHeader::Failed => {
                let message = catalog.t(
                    "unify.error.missing-new-header",
                    "context diff missing `new' header at line {$line}",
                    &[("line", Arg::Int(self.line_number))],
                );
                program_fatal(program, err, &message);
            }
            NewHeader::Single(start) => {
                self.new_start = start;
                self.new_end = start;
            }
            NewHeader::Pair(start, end) => {
                self.new_start = start;
                self.new_end = end;
            }
        }
        self.new_last = self.new_line;
        self.old_line = if self.old_start != 0 {
            self.old_start - 1
        } else {
            0
        };
        self.new_line = if self.new_start != 0 {
            self.new_start - 1
        } else {
            0
        };
        self.new_last += self.new_line;
        self.hold = self.head;
        if self.new_first == 0 {
            self.new_first = self.new_start;
            while let Some(next) = self.next_index(self.hold) {
                if self.lines[next].ty != b'-' {
                    break;
                }
                self.hold = Some(next);
                self.old_line += 1;
                self.lines[next].number = self.old_line;
            }
        }
        if self.star_in_cdiff == b'*' && self.new_last == self.new_end {
            self.state = State::ParseCdiff;
        } else {
            self.state = State::NewLines;
        }
        Ok(())
    }

    fn state_new_lines(
        &mut self,
        out: &mut dyn Write,
        err: &mut dyn Write,
        program: &str,
        catalog: &Catalog,
    ) -> io::Result<()> {
        if at(&self.buffer, 0) == b'\n' {
            self.buffer = b"  \n".to_vec();
        }
        if at(&self.buffer, 1) == b'\n' {
            self.buffer.truncate(1);
            self.buffer.push(b' ');
            self.buffer.push(b'\n');
        }
        if at(&self.buffer, 1) != b' ' {
            let message = catalog.t(
                "unify.error.malformed-context",
                "malformed context diff at line {$line}",
                &[("line", Arg::Int(self.line_number))],
            );
            program_fatal(program, err, &message);
        }
        let ty = match at(&self.buffer, 0) {
            b' ' => {
                self.new_line += 1;
                self.old_line += 1;
                b' '
            }
            b'+' | b'!' => {
                self.new_line += 1;
                b'+'
            }
            _ => {
                let message = catalog.t(
                    "unify.error.malformed-context",
                    "malformed context diff at line {$line}",
                    &[("line", Arg::Int(self.line_number))],
                );
                program_fatal(program, err, &message);
            }
        };
        if self.old_line > self.old_last {
            self.old_last = self.old_line;
            let text = self.buffer[2..].to_vec();
            self.add_line(ty, self.old_line, &text);
            self.new_last += 1;
        } else if ty != b' ' {
            let text = self.buffer[2..].to_vec();
            self.add_line(ty, 0, &text);
            self.new_last += 1;
        } else {
            self.hold = self.next_index(self.hold);
            if let Some(index) = self.hold {
                self.lines[index].number = self.old_line;
                while let Some(next) = self.next_index(self.hold) {
                    if self.lines[next].number != 0 || self.lines[next].ty == b' ' {
                        break;
                    }
                    self.hold = Some(next);
                    if self.lines[next].ty == b'-' {
                        self.old_line += 1;
                        self.lines[next].number = self.old_line;
                    }
                }
            }
        }
        if self.old_line == self.old_end && self.new_line == self.new_end {
            self.state = State::ParseCdiff;
        }
        let _ = out;
        Ok(())
    }
}
