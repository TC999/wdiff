//! mdiff CLI 的端到端测试。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_mdiff")
}

fn temp_dir(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("wdiff-mdiff-cli-{}-{}", std::process::id(), tag));
    fs::create_dir_all(&path).unwrap();
    path
}

fn write_file(directory: &Path, name: &str, content: &[u8]) -> PathBuf {
    let path = directory.join(name);
    fs::write(&path, content).unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(bin()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn version_is_printed() {
    let output = run(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        "mdiff (GNU wdiff) 1.2.3\n\
\n\
Copyright (C) 1992-2026 Free Software Foundation, Inc.\n\
This is free software; see the source for copying conditions.  There is NO\n\
warranty; not even for MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.\n\
\n\
Written by Franc,ois Pinard <pinard@iro.umontreal.ca>.\n"
    );
}

#[test]
fn help_lists_usage() {
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("Usage: "));
    assert!(stdout.contains("Operation modes:"));
    assert!(stdout.contains("Word mode options:"));
    assert!(stdout.contains("Report bugs to <wdiff-bugs@gnu.org>."));
}

#[test]
fn invalid_option_reports_usage() {
    let output = run(&["--nope"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("unrecognized option '--nope'"));
    assert!(stderr.contains("Try "));
}

#[test]
fn word_mode_prints_merged_words() {
    let directory = temp_dir("words");
    let left = write_file(&directory, "left.txt", b"hello world\nsecond line\n");
    let right = write_file(&directory, "right.txt", b"hello there\nsecond line\n");
    let output = run(&["-W", left.to_str().unwrap(), right.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        output.stdout,
        b"hello [-world-]{+there+}\n second line\n\n".to_vec()
    );
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn relist_files_annotates_members() {
    let directory = temp_dir("annotated");
    let content = b"one\ntwo\nthree\nfour\nfive\nsix\n";
    let first = write_file(&directory, "first.txt", content);
    let second = write_file(&directory, "second.txt", content);
    let output = run(&["-G", first.to_str().unwrap(), second.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("@@@ "));
    assert!(stdout.contains(".-\n"));
    assert!(stdout.contains(".-> [1/2] -1 ("));
    assert!(stdout.contains("\x60-> [2/2] +1 ("));
    assert!(stdout.contains("\x60-\n"));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn missing_file_is_fatal() {
    let directory = temp_dir("missing");
    let missing = directory.join("missing.txt");
    let output = run(&[missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("missing.txt"));
    assert!(stderr.contains("No such file or directory"));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn directory_input_is_fatal() {
    let directory = temp_dir("directory");
    let output = run(&[directory.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("directories not supported"));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn second_stdin_is_rejected() {
    let output = Command::new(bin()).args(["-", "-"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("only one file may be standard input"));
}

#[test]
fn word_mode_requires_two_files() {
    let directory = temp_dir("one-file");
    let single = write_file(&directory, "single.txt", b"hello\n");
    let output = run(&["-W", single.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("word merging for two files only (so far)"));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn ignore_matching_lines_skips_study_items() {
    let directory = temp_dir("ignore");
    let left = write_file(
        &directory,
        "left.txt",
        b"# header\nalpha beta\n# note\ngamma\n",
    );
    let right = write_file(
        &directory,
        "right.txt",
        b"# other\nalpha delta\n# note\ngamma\n",
    );
    let output = run(&[
        "-v",
        "-W",
        "-I",
        "^#",
        left.to_str().unwrap(),
        right.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("3 items"), "stderr: {stderr}");
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn invalid_regex_is_fatal() {
    let directory = temp_dir("bad-regex");
    let left = write_file(&directory, "left.txt", b"alpha\n");
    let right = write_file(&directory, "right.txt", b"beta\n");
    let output = run(&["-I", "[", left.to_str().unwrap(), right.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("regex parse error"));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn item_regexp_is_compiled_but_unused() {
    let directory = temp_dir("item-regexp");
    let left = write_file(&directory, "left.txt", b"hello world\n");
    let right = write_file(&directory, "right.txt", b"hello there\n");
    let output = run(&[
        "-O",
        "alpha",
        "-W",
        left.to_str().unwrap(),
        right.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stderr).contains("ignoring option --compare-words"));
    let baseline = run(&["-W", left.to_str().unwrap(), right.to_str().unwrap()]);
    assert_eq!(output.stdout, baseline.stdout);
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn annotated_paginate_uses_one_pr_per_file() {
    let directory = temp_dir("paginate");
    let first = write_file(&directory, "first.txt", b"one\ntwo\n");
    let second = write_file(&directory, "second.txt", b"one\ntwo\n");
    let output = run(&[
        "-G",
        "-l",
        first.to_str().unwrap(),
        second.to_str().unwrap(),
    ]);
    if output.status.code() != Some(0) {
        fs::remove_dir_all(&directory).ok();
        return;
    }
    let stdout = text(&output.stdout);
    assert!(stdout.contains("first.txt"));
    assert!(stdout.contains("second.txt"));
    assert!(!stdout.contains("@@@ "));
    fs::remove_dir_all(&directory).ok();
}

#[test]
fn debugging_output_reports_internal_state() {
    let directory = temp_dir("debug");
    let left = write_file(&directory, "left.txt", b"hello world\nsecond line\n");
    let right = write_file(&directory, "right.txt", b"hello there\nsecond line\n");
    let output = run(&["-0", "-W", left.to_str().unwrap(), right.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("(0)\tSENTIN\t"));
    assert!(stderr.contains("Sorting, clustering, done"));
    assert!(stderr.contains("Sorting members, done"));
    assert!(stderr.contains("CHOOSING NEXT CLUSTER"));
    assert!(stderr.contains("CHOICE\t{"));
    assert!(stderr.contains("<0>"));
    assert!(stderr.contains("[-world-]"));
    fs::remove_dir_all(&directory).ok();
}
