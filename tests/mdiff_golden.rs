//! P3 集成测试：mdiff 的 stdout/stderr/退出码与 C 版 oracle 的 golden 逐字节对比。
//!
//! golden 由 out-of-tree 构建的上游 mdiff 生成（见 ADR-0007/0008），生成时把
//! argv[0] 归一化为 "mdiff"；测试运行时做同样的归一化。
//! 只收录输出确定的用例；涉及 Filler 边距未初始化字节的用例不进入 golden。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Case {
    name: &'static str,
    args: &'static [&'static str],
}

const CASES: &[Case] = &[
    Case {
        name: "help",
        args: &["--help"],
    },
    Case {
        name: "version",
        args: &["--version"],
    },
    Case {
        name: "annotated",
        args: &["-G", "same-a.txt", "same-b.txt"],
    },
    Case {
        name: "annotated-words",
        args: &["-G", "-W", "-V", "words-a.txt", "words-b.txt"],
    },
    Case {
        name: "missing-file",
        args: &["missing.txt"],
    },
    Case {
        name: "invalid-option",
        args: &["--nope"],
    },
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixtures() -> PathBuf {
    root().join("tests").join("fixtures").join("mdiff")
}

fn golden(name: &str, file: &str) -> Vec<u8> {
    let path = root()
        .join("tests")
        .join("golden")
        .join("mdiff")
        .join(name)
        .join(file);
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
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
            result.extend_from_slice(b"mdiff");
            index += needle.len();
        } else {
            result.push(data[index]);
            index += 1;
        }
    }
    *data = result;
}

fn run_case(case: &Case, binary: &Path) {
    let mut command = Command::new(binary);
    command.args(case.args);
    command.current_dir(fixtures());
    command.env_clear();
    command.env("LC_ALL", "C");
    command.stdin(Stdio::null());
    let output = command.output().expect("run mdiff");
    let mut stdout = output.stdout;
    let mut stderr = output.stderr;
    normalize_bytes(&mut stdout, binary);
    normalize_bytes(&mut stderr, binary);

    let expected_stdout = golden(case.name, "stdout");
    let expected_stderr = golden(case.name, "stderr");
    let expected_status = String::from_utf8(golden(case.name, "status"))
        .expect("status file is utf8")
        .trim()
        .parse::<i32>()
        .expect("status is an integer");

    assert_eq!(
        output.status.code(),
        Some(expected_status),
        "case {}: exit code",
        case.name
    );
    assert_eq!(stdout, expected_stdout, "case {}: stdout", case.name);
    assert_eq!(stderr, expected_stderr, "case {}: stderr", case.name);
}

#[test]
fn mdiff_matches_upstream_golden() {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_mdiff"));
    for case in CASES {
        run_case(case, &binary);
    }
}
