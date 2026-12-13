//! wdiff2 -- 旧式 wdiff 接口的 trampolin：收集参数并 exec mdiff -W。
//!
//! 对应 upstream/wdiff-1.2.3/src/wdiff2.c。

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use wdiff::cli::{ArgKind, LongOption, Parser};
use wdiff::i18n::{Arg, Catalog};
use wdiff::{PACKAGE, UPSTREAM_VERSION};

const EXIT_ERROR: i32 = 2;
const MDIFF_PROGRAM: &str = "mdiff";
const OPTSTRING: &str = "123CKachidlnpqstvw:x:y:z:";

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
    LongOption::new("quiet", ArgKind::None, 'q' as i32),
    LongOption::new("printer", ArgKind::None, 'p' as i32),
    LongOption::new("start-delete", ArgKind::Required, 'w' as i32),
    LongOption::new("start-insert", ArgKind::Required, 'y' as i32),
    LongOption::new("statistics", ArgKind::None, 's' as i32),
    LongOption::new("terminal", ArgKind::None, 't' as i32),
    LongOption::new("version", ArgKind::None, 'v' as i32),
];

const USAGE_LINES: &[(&str, &str)] = &[
    (
        "wdiff2.usage.title",
        "wdiff - Compute word differences by internally launching `mdiff -W'.",
    ),
    (
        "wdiff2.usage.subtitle",
        "This program exists mainly to support the now oldish `wdiff' syntax.",
    ),
    ("", ""),
    (
        "wdiff2.usage.usage",
        "Usage: {$program} [OPTION]... FILE1 FILE2",
    ),
    ("", ""),
    (
        "wdiff2.usage.mandatory",
        "Mandatory arguments to long options are mandatory for short options too.",
    ),
    (
        "wdiff2.usage.copyright",
        "  -C, --copyright            display copyright then exit",
    ),
    (
        "wdiff2.usage.no-deleted",
        "  -1, --no-deleted           inhibit output of deleted words",
    ),
    (
        "wdiff2.usage.no-inserted",
        "  -2, --no-inserted          inhibit output of inserted words",
    ),
    (
        "wdiff2.usage.no-common",
        "  -3, --no-common            inhibit output of common words",
    ),
    (
        "wdiff2.usage.auto-pager",
        "  -a, --auto-pager           automatically calls a pager",
    ),
    (
        "wdiff2.usage.help",
        "  -h, --help                 display this help then exit",
    ),
    (
        "wdiff2.usage.ignore-case",
        "  -i, --ignore-case          fold character case while comparing",
    ),
    (
        "wdiff2.usage.less-mode",
        "  -l, --less-mode            variation of printer mode for \"less\"",
    ),
    (
        "wdiff2.usage.avoid-wraps",
        "  -n, --avoid-wraps          do not extend fields through newlines",
    ),
    (
        "wdiff2.usage.printer",
        "  -p, --printer              overstrike as for printers",
    ),
    (
        "wdiff2.usage.quiet",
        "  -q, --quiet                inhibit the `mdiff' call message",
    ),
    (
        "wdiff2.usage.statistics",
        "  -s, --statistics           say how many words deleted, inserted etc.",
    ),
    (
        "wdiff2.usage.terminal",
        "  -t, --terminal             use termcap as for terminal displays",
    ),
    (
        "wdiff2.usage.version",
        "  -v, --version              display program version then exit",
    ),
    (
        "wdiff2.usage.start-delete",
        "  -w, --start-delete=STRING  string to mark beginning of delete region",
    ),
    (
        "wdiff2.usage.end-delete",
        "  -x, --end-delete=STRING    string to mark end of delete region",
    ),
    (
        "wdiff2.usage.start-insert",
        "  -y, --start-insert=STRING  string to mark beginning of insert region",
    ),
    (
        "wdiff2.usage.end-insert",
        "  -z, --end-insert=STRING    string to mark end of insert region",
    ),
    ("", ""),
    (
        "wdiff2.usage.direct",
        "This program also tells how `mdiff' could have been called directly.",
    ),
    ("", ""),
    ("wdiff2.usage.bugs", "Report bugs to <wdiff-bugs@gnu.org>."),
];

fn add_argument(arguments: &mut Vec<OsString>, value: OsString) {
    arguments.push(value);
}

fn add_simple_option(arguments: &mut Vec<OsString>, last_is_letters: &mut bool, letter: u8) {
    if *last_is_letters {
        let index = arguments.len() - 1;
        let mut value = arguments[index].to_string_lossy().into_owned();
        value.push(char::from(letter));
        arguments[index] = OsString::from(value);
    } else {
        add_argument(
            arguments,
            OsString::from(format!("-{}", char::from(letter))),
        );
        *last_is_letters = true;
    }
}

fn add_option_with_argument(
    arguments: &mut Vec<OsString>,
    last_is_letters: &mut bool,
    letter: u8,
    value: &OsString,
) {
    add_argument(
        arguments,
        OsString::from(format!("-{}", char::from(letter))),
    );
    add_argument(arguments, value.clone());
    *last_is_letters = false;
}

fn program_warning(program: &str, err: &mut dyn Write, message: &str) {
    let _ = writeln!(err, "{}: {}", program, message);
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
            "wdiff2.error.try-help",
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
        b"\nCopyright (C) 1997-2026 Free Software Foundation, Inc.\n\
This is free software; see the source for copying conditions.  There is NO\n\
warranty; not even for MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.\n\
\n\
Written by Franc,ois Pinard <pinard@iro.umontreal.ca>.\n",
    );
    let _ = out.flush();
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let program_name = argv
        .first()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "wdiff".to_string());
    let catalog = Catalog::load("wdiff2");
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();

    let mut arguments: Vec<OsString> = Vec::new();
    add_argument(&mut arguments, OsString::from(MDIFF_PROGRAM));
    let mut last_is_letters = false;
    add_simple_option(&mut arguments, &mut last_is_letters, b'W');
    let mut quiet = false;

    let mut parser = Parser::new(&argv[1..], OPTSTRING, LONG_OPTIONS);
    for item in parser.by_ref() {
        match item {
            Err(error) => {
                let _ = err.write_all(error.message(&program_name).as_bytes());
                usage(&program_name, EXIT_ERROR, &mut out, &mut err, &catalog);
            }
            Ok(matched) => {
                let letter = matched.val as u8;
                match letter {
                    b'1' | b'2' | b'3' => {
                        add_simple_option(&mut arguments, &mut last_is_letters, letter)
                    }
                    b'C' => {
                        print_copyright(&mut out);
                        let _ = out.flush();
                        return ExitCode::SUCCESS;
                    }
                    b'a' => add_simple_option(&mut arguments, &mut last_is_letters, b'A'),
                    b'c' | b'i' => add_simple_option(&mut arguments, &mut last_is_letters, b'i'),
                    b'h' => usage(&program_name, 0, &mut out, &mut err, &catalog),
                    b'l' => add_simple_option(&mut arguments, &mut last_is_letters, b'k'),
                    b'n' => add_simple_option(&mut arguments, &mut last_is_letters, b'm'),
                    b'p' => add_simple_option(&mut arguments, &mut last_is_letters, b'o'),
                    b'q' => quiet = true,
                    b's' => add_simple_option(&mut arguments, &mut last_is_letters, b'v'),
                    b't' => add_simple_option(&mut arguments, &mut last_is_letters, b'z'),
                    b'K' => add_simple_option(&mut arguments, &mut last_is_letters, b't'),
                    b'v' => {
                        print_version(&mut out);
                        return ExitCode::SUCCESS;
                    }
                    b'w' | b'x' | b'y' | b'z' => {
                        let target = match letter {
                            b'w' => b'Y',
                            b'x' => b'Z',
                            b'y' => b'Q',
                            _ => b'R',
                        };
                        let value = matched.arg.clone().unwrap_or_default();
                        add_option_with_argument(
                            &mut arguments,
                            &mut last_is_letters,
                            target,
                            &value,
                        );
                    }
                    _ => usage(&program_name, EXIT_ERROR, &mut out, &mut err, &catalog),
                }
            }
        }
    }

    let operands = parser.operands();
    if operands.len() != 2 {
        let message = catalog.t("wdiff2.error.missing-files", "missing file arguments", &[]);
        program_warning(&program_name, &mut err, &message);
        usage(&program_name, EXIT_ERROR, &mut out, &mut err, &catalog);
    }
    add_argument(&mut arguments, operands[0].to_os_string());
    add_argument(&mut arguments, operands[1].to_os_string());

    if !quiet {
        let _ = err.write_all(b"Launching \x60mdiff");
        for argument in &arguments[1..] {
            let _ = err.write_all(b" ");
            let _ = err.write_all(argument.to_string_lossy().as_bytes());
        }
        let _ = err.write_all(b"'\n");
        let _ = err.flush();
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(MDIFF_PROGRAM)
            .args(&arguments[1..])
            .exec();
        let _ = error;
        std::process::exit(EXIT_ERROR);
    }
    #[cfg(not(unix))]
    {
        match std::process::Command::new(MDIFF_PROGRAM)
            .args(&arguments[1..])
            .status()
        {
            Ok(status) => ExitCode::from(status.code().unwrap_or(EXIT_ERROR) as u8),
            Err(_) => ExitCode::from(EXIT_ERROR as u8),
        }
    }
}
