//! P1 集成测试：unify 的 stdout/stderr/退出码与 C 版 oracle 的 golden 逐字节对比。
//!
//! golden 由 /tmp/wdiff-oracle 构建出的上游 unify 生成（见 ADR-0005），
//! 生成时把 argv[0] 归一化为 "unify"；测试运行时做同样的归一化。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Case {
    name: &'static str,
    args: &'static [&'static str],
    stdin: Option<&'static str>,
}

const CASES: &[Case] = &[
    Case {
        name: "unidiff-to-cdiff",
        args: &["u1.diff"],
        stdin: None,
    },
    Case {
        name: "cdiff-to-unidiff",
        args: &["c1.diff"],
        stdin: None,
    },
    Case {
        name: "patch-format",
        args: &["-p", "real-u.diff"],
        stdin: None,
    },
    Case {
        name: "unidiff-force",
        args: &["-u", "real-c.diff"],
        stdin: None,
    },
    Case {
        name: "normal-diff",
        args: &["-c", "real-normal.diff"],
        stdin: None,
    },
    Case {
        name: "malformed-unified",
        args: &["m1.diff"],
        stdin: None,
    },
    Case {
        name: "use-equals",
        args: &["-=", "real-u.diff"],
        stdin: None,
    },
    Case {
        name: "long-line",
        args: &["-c", "long.diff"],
        stdin: None,
    },
    Case {
        name: "binary-bytes",
        args: &["-c", "binary.diff"],
        stdin: None,
    },
    Case {
        name: "stdin",
        args: &[],
        stdin: Some("u1.diff"),
    },
    Case {
        name: "help",
        args: &["--help"],
        stdin: None,
    },
    Case {
        name: "version",
        args: &["--version"],
        stdin: None,
    },
    Case {
        name: "unknown-option",
        args: &["-z"],
        stdin: None,
    },
    Case {
        name: "two-files",
        args: &["u1.diff", "c1.diff"],
        stdin: None,
    },
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixtures() -> PathBuf {
    root().join("tests").join("fixtures").join("unify")
}

fn golden(name: &str, file: &str) -> Vec<u8> {
    let path = root()
        .join("tests")
        .join("golden")
        .join("unify")
        .join(name)
        .join(file);
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn run_case(case: &Case, binary: &Path) {
    let mut command = Command::new(binary);
    command.args(case.args);
    command.current_dir(fixtures());
    command.env_clear();
    command.env("LC_ALL", "C");
    match case.stdin {
        Some(file) => {
            let handle = fs::File::open(fixtures().join(file)).expect("open stdin fixture");
            command.stdin(Stdio::from(handle));
        }
        None => {
            command.stdin(Stdio::null());
        }
    }
    let output = command.output().expect("run unify");
    let mut stdout = output.stdout;
    let mut stderr = output.stderr;
    normalize_bytes(&mut stdout, binary);
    normalize_bytes(&mut stderr, binary);

    let expected_stdout = golden(case.name, "stdout");
    let expected_stderr = golden(case.name, "stderr");
    let expected_code = String::from_utf8(golden(case.name, "code"))
        .expect("code file is utf8")
        .trim()
        .parse::<i32>()
        .expect("code is an integer");

    assert_eq!(
        output.status.code(),
        Some(expected_code),
        "case {}: exit code",
        case.name
    );
    assert_eq!(stdout, expected_stdout, "case {}: stdout", case.name);
    assert_eq!(stderr, expected_stderr, "case {}: stderr", case.name);
}

fn normalize_bytes(data: &mut Vec<u8>, binary: &Path) {
    let needle = binary.as_os_str().to_string_lossy();
    let needle = needle.as_bytes();
    if needle.is_empty() || data.len() < needle.len() {
        return;
    }
    let mut result = Vec::with_capacity(data.len());
    let mut index = 0usize;
    while index < data.len() {
        if data[index..].starts_with(needle) {
            result.extend_from_slice(b"unify");
            index += needle.len();
        } else {
            result.push(data[index]);
            index += 1;
        }
    }
    *data = result;
}

#[test]
fn unify_matches_upstream_golden() {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_unify"));
    for case in CASES {
        run_case(case, &binary);
    }
}

#[test]
fn english_catalog_matches_fallback() {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_unify"));
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let run = |environment: &[(&str, String)]| {
        let mut command = Command::new(&binary);
        command.arg("--help").current_dir(fixtures()).env_clear();
        for (key, value) in environment {
            command.env(key, value);
        }
        let output = command.output().expect("run unify");
        let mut stdout = output.stdout;
        let mut stderr = output.stderr;
        normalize_bytes(&mut stdout, &binary);
        normalize_bytes(&mut stderr, &binary);
        (stdout, stderr)
    };
    let fallback = run(&[("LC_ALL", "C".to_string())]);
    let english = run(&[
        ("LC_ALL", "en_US.UTF-8".to_string()),
        ("LANGUAGE", "en".to_string()),
        (
            "WDIFF_LOCALEDIR",
            manifest.join("locales").to_string_lossy().into_owned(),
        ),
    ]);
    assert_eq!(
        english.0, fallback.0,
        "English catalog stdout differs from fallback"
    );
    assert_eq!(
        english.1, fallback.1,
        "English catalog stderr differs from fallback"
    );
}
