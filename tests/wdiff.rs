//! P2 集成测试：wdiff 的 AT_CHECK 基线（stdout/stderr/退出码）。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixtures() -> PathBuf {
    root()
        .join("tests")
        .join("fixtures")
        .join("wdiff-output-formats")
}

fn fixtures_named(name: &str) -> PathBuf {
    root().join("tests").join("fixtures").join(name)
}

fn golden_in(setup: &str, prefix: &str, suffix: &str) -> Vec<u8> {
    let path = root()
        .join("tests")
        .join("golden")
        .join(setup)
        .join(format!("{prefix}_{suffix}"));
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn golden(prefix: &str, suffix: &str) -> Vec<u8> {
    golden_in("wdiff-output-formats", prefix, suffix)
}

fn temp_dir() -> PathBuf {
    let directory = root().join("target").join("wdiff-test-tmp");
    let _ = fs::create_dir_all(&directory);
    directory
}

fn run(args: &[&str], cwd: &Path, path_env: &str) -> std::process::Output {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_wdiff"));
    let mut command = Command::new(binary);
    command.args(args);
    command.current_dir(cwd);
    command.env_clear();
    command.env("LC_ALL", "C");
    command.env("TMPDIR", temp_dir());
    command.env("PATH", path_env);
    command.stdin(Stdio::null());
    command.output().expect("run wdiff")
}

fn expected_code(prefix: &str) -> i32 {
    String::from_utf8(golden(prefix, "status"))
        .expect("status is utf8")
        .trim()
        .parse()
        .expect("status is integer")
}

fn check(prefix: &str, args: &[&str]) {
    let output = run(args, &fixtures(), "/usr/bin:/bin");
    assert_eq!(
        output.status.code(),
        Some(expected_code(prefix)),
        "case {prefix}: exit code"
    );
    assert_eq!(
        output.stdout,
        golden(prefix, "stdout"),
        "case {prefix}: stdout"
    );
    assert_eq!(
        output.stderr,
        golden(prefix, "stderr"),
        "case {prefix}: stderr"
    );
}

#[test]
fn wdiff_output_formats() {
    let cases: &[(&str, &[&str])] = &[
        ("000", &["wdiff-a.txt", "wdiff-b.txt"]),
        ("001", &["-1", "wdiff-a.txt", "wdiff-b.txt"]),
        ("002", &["-2", "wdiff-a.txt", "wdiff-b.txt"]),
        ("003", &["-3", "wdiff-a.txt", "wdiff-b.txt"]),
        ("004", &["-12", "wdiff-a.txt", "wdiff-b.txt"]),
        ("005", &["-13", "wdiff-a.txt", "wdiff-b.txt"]),
        ("006", &["-23", "wdiff-a.txt", "wdiff-b.txt"]),
        ("007", &["-123", "wdiff-a.txt", "wdiff-b.txt"]),
        ("008", &["-123s", "wdiff-a.txt", "wdiff-b.txt"]),
        (
            "009",
            &["-w(", "-x)", "-y<<", "-z>>", "wdiff-a.txt", "wdiff-b.txt"],
        ),
    ];
    for (prefix, args) in cases {
        check(prefix, args);
    }
}

#[test]
fn wdiff_auto_pager_without_tty_keeps_plain_output() {
    // -a 在非终端 stdout 下不启动 pager，输出与默认一致。
    let plain = run(
        &["wdiff-a.txt", "wdiff-b.txt"],
        &fixtures(),
        "/usr/bin:/bin",
    );
    let auto = run(
        &["-a", "wdiff-a.txt", "wdiff-b.txt"],
        &fixtures(),
        "/usr/bin:/bin",
    );
    assert_eq!(auto.status.code(), plain.status.code());
    assert_eq!(auto.stdout, plain.stdout);
    assert_eq!(auto.stderr, plain.stderr);
}

#[test]
fn wdiff_diff_input_matches_upstream() {
    let fixtures = fixtures_named("diff-as-input");
    let diff = Command::new("diff")
        .arg("-U1")
        .arg("foo.txt")
        .arg("bar.txt")
        .current_dir(&fixtures)
        .output()
        .expect("run diff");
    assert_eq!(diff.status.code(), Some(1));
    let text = String::from_utf8(diff.stdout).expect("diff output is utf8");
    let normalized: String = text
        .lines()
        .map(|line| match line.find(".txt") {
            Some(index) => format!("{}\n", &line[..index + 4]),
            None => format!("{line}\n"),
        })
        .collect();
    let diff_path = temp_dir().join("foobar.diff");
    fs::write(&diff_path, normalized).expect("write foobar.diff");
    let output = run(
        &[
            "-d",
            "-w(",
            "-x)",
            "-y{",
            "-z}",
            diff_path.to_str().expect("path"),
        ],
        &fixtures,
        "/usr/bin:/bin",
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, golden_in("diff-as-input", "016", "stdout"));
    assert_eq!(output.stderr, golden_in("diff-as-input", "016", "stderr"));
}

#[test]
fn wdiff_reports_missing_diff_program() {
    let fixtures = fixtures_named("report-bad-diff-binary");
    let empty = temp_dir().join("empty-path");
    fs::create_dir_all(&empty).expect("create empty path");
    let output = run(
        &["foo.txt", "bar.txt"],
        &fixtures,
        empty.to_str().expect("path"),
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("failed to execute diff"),
        "unexpected stderr: {stderr}"
    );
}

#[cfg(unix)]
#[test]
fn wdiff_reports_broken_diff_program() {
    use std::os::unix::fs::PermissionsExt;

    let fixtures = fixtures_named("report-bad-diff-binary");
    let directory = temp_dir().join("broken-diff");
    fs::create_dir_all(&directory).expect("create dir");
    let script = directory.join("diff");
    fs::write(
        &script,
        "#!/bin/sh\necho \"This diff is broken\" >&2\nexit 27\n",
    )
    .expect("write script");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod");
    let output = run(
        &["foo.txt", "bar.txt"],
        &fixtures,
        directory.to_str().expect("path"),
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"This diff is broken\n");
}

#[test]
fn english_catalog_matches_fallback() {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_wdiff"));
    let locales = root().join("locales");
    let run = |environment: &[(&str, String)]| {
        let mut command = Command::new(&binary);
        command.arg("--help").current_dir(root()).env_clear();
        for (key, value) in environment {
            command.env(key, value);
        }
        let output = command.output().expect("run wdiff --help");
        let mut stdout = output.stdout;
        let mut stderr = output.stderr;
        let needle = binary.as_os_str().to_string_lossy().into_owned();
        stdout = String::from_utf8_lossy(&stdout)
            .replace(&needle, "wdiff")
            .into_bytes();
        stderr = String::from_utf8_lossy(&stderr)
            .replace(&needle, "wdiff")
            .into_bytes();
        (stdout, stderr)
    };
    let fallback = run(&[("LC_ALL", "C".to_string())]);
    let english = run(&[
        ("LC_ALL", "en_US.UTF-8".to_string()),
        ("LANGUAGE", "en".to_string()),
        ("WDIFF_LOCALEDIR", locales.to_string_lossy().into_owned()),
    ]);
    assert_eq!(english.0, fallback.0, "English wdiff help differs");
    assert_eq!(english.1, fallback.1, "English wdiff errors differ");
}

#[test]
fn terminal_mode_requires_term_and_uses_ansi() {
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_wdiff"));
    let run = |term: Option<&str>| {
        let mut command = Command::new(&binary);
        command
            .args(["-t", "wdiff-a.txt", "wdiff-b.txt"])
            .current_dir(fixtures())
            .env_clear()
            .env("LC_ALL", "C")
            .env("PATH", "/usr/bin:/bin")
            .env("TMPDIR", temp_dir());
        if let Some(value) = term {
            command.env("TERM", value);
        }
        command.stdin(Stdio::null());
        command.output().expect("run wdiff -t")
    };
    let missing = run(None);
    assert_eq!(missing.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        stderr.contains("select a terminal through the TERM environment variable"),
        "unexpected stderr: {stderr}"
    );

    let present = run(Some("xterm-256color"));
    assert_eq!(present.status.code(), Some(1));
    let stdout = present.stdout;
    assert!(stdout.windows(4).any(|window| window == b"\x1b[4m"));
    assert!(stdout.windows(5).any(|window| window == b"\x1b[24m"));
    assert!(stdout.windows(4).any(|window| window == b"\x1b[1m"));
    assert!(stdout.windows(5).any(|window| window == b"\x1b[22m"));
}
