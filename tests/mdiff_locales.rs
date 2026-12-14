//! P4 集成测试：mdiff 的 .ftl 翻译加载与英文回退。

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_mdiff")
}

fn run_with_locale(args: &[&str], language: Option<&str>) -> std::process::Output {
    let mut command = Command::new(bin());
    command.args(args);
    command.current_dir(root().join("tests").join("fixtures").join("mdiff"));
    command.env_clear();
    command.env("LC_ALL", "C");
    if let Some(language) = language {
        command.env("LANGUAGE", language);
        command.env("WDIFF_LOCALEDIR", root().join("locales"));
    }
    command.stdin(Stdio::null());
    command.output().expect("run mdiff")
}

#[test]
fn chinese_help_is_loaded() {
    let output = run_with_locale(&["--help"], Some("zh_CN"));
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mdiff - 研究多个文件并搜索相似的序列"));
    assert!(stdout.contains("操作模式："));
    assert!(stdout.contains("报告缺陷至 <wdiff-bugs@gnu.org>。"));
}

#[test]
fn english_fallback_without_catalog() {
    let output = run_with_locale(&["--help"], None);
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mdiff - Studies multiple files"));
    assert!(stdout.contains("Operation modes:"));
}

#[test]
fn chinese_errors_are_loaded() {
    let output = run_with_locale(&["missing.txt"], Some("zh_CN"));
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("missing.txt"));
    assert!(stderr.contains("No such file or directory"));
}

#[test]
fn chinese_statistics_are_loaded() {
    let output = run_with_locale(&["-v", "-G", "same-a.txt", "same-b.txt"], Some("zh_CN"));
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("正在读取"));
    assert!(stderr.contains("工作汇总：1 个簇，2 个成员"));
}

#[test]
fn french_help_is_loaded() {
    let output = run_with_locale(&["--help"], Some("fr"));
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mdiff — Traiter plusieurs fichiers"));
    assert!(stdout.contains("Modes opératoires"));
    assert!(!stdout.contains("Report bugs to"));
}

#[test]
fn french_statistics_are_loaded() {
    let output = run_with_locale(&["-v", "-G", "same-a.txt", "same-b.txt"], Some("fr"));
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Lecture de"));
    assert!(stderr.contains("Résumé du travail"));
}

#[test]
fn german_help_is_loaded() {
    let output = run_with_locale(&["--help"], Some("de"));
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Untersucht mehrere Dateien"));
    assert!(stdout.contains("mdiff"));
}

#[test]
fn every_catalog_has_mdiff_keys() {
    let locales = root().join("locales");
    let mut checked = 0;
    for entry in std::fs::read_dir(&locales).expect("read locales") {
        let entry = entry.expect("dir entry");
        let path = entry.path().join("wdiff.ftl");
        assert!(path.is_file(), "missing {}", path.display());
        let content = std::fs::read_to_string(&path).expect("read catalog");
        assert!(
            content.contains("mdiff.usage.title1"),
            "{} lacks mdiff keys",
            path.display()
        );
        assert!(content.contains("mdiff.error.try-help"));
        assert!(content.contains("mdiff.option-unimplemented"));
        checked += 1;
    }
    assert!(checked >= 30, "only {checked} catalogs checked");
}
