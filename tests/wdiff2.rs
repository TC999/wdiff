//! P2 集成测试：wdiff2 的参数转发与 CLI 行为（用假 mdiff 捕获 argv）。

#[cfg(unix)]
mod unix_tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn setup_fake_mdiff() -> PathBuf {
        static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
        DIRECTORY
            .get_or_init(|| {
                let directory = root().join("target").join("wdiff2-test-bin");
                fs::create_dir_all(&directory).expect("create fake bin dir");
                let script = directory.join("mdiff");
                fs::write(
                    &script,
                    "#!/bin/sh\necho \"FAKE mdiff\"\nfor a in \"$@\"; do echo \"ARG:$a\"; done\nexit 0\n",
                )
                .expect("write fake mdiff");
                fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod");
                directory
            })
            .clone()
    }

    fn run(args: &[&str], path: &Path) -> std::process::Output {
        let binary = PathBuf::from(env!("CARGO_BIN_EXE_wdiff2"));
        let mut command = Command::new(binary);
        command.args(args);
        command.current_dir(root());
        command.env_clear();
        command.env("LC_ALL", "C");
        command.env("PATH", path);
        command.stdin(Stdio::null());
        command.output().expect("run wdiff2")
    }

    fn normalize(data: &[u8], binary: &Path) -> Vec<u8> {
        let needle = binary.as_os_str().to_string_lossy().into_owned();
        String::from_utf8_lossy(data)
            .replace(&needle, "wdiff2")
            .into_bytes()
    }

    fn binary() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_wdiff2"))
    }

    #[test]
    fn forwards_clustered_options() {
        let path = setup_fake_mdiff();
        let output = run(&["-1", "-2", "-3", "A", "B"], &path);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8(output.stdout).expect("utf8"),
            "FAKE mdiff\nARG:-W123\nARG:A\nARG:B\n"
        );
        let stderr = String::from_utf8(normalize(&output.stderr, &binary())).expect("utf8");
        assert_eq!(stderr, "Launching \x60mdiff -W123 A B'\n");
    }

    #[test]
    fn forwards_options_with_arguments() {
        let path = setup_fake_mdiff();
        let output = run(&["-w(", "-x)", "-y{", "-z}", "A", "B"], &path);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8(output.stdout).expect("utf8"),
            "FAKE mdiff\nARG:-W\nARG:-Y\nARG:(\nARG:-Z\nARG:)\nARG:-Q\nARG:{\nARG:-R\nARG:}\nARG:A\nARG:B\n"
        );
        let stderr = String::from_utf8(normalize(&output.stderr, &binary())).expect("utf8");
        assert_eq!(stderr, "Launching \x60mdiff -W -Y ( -Z ) -Q { -R } A B'\n");
    }

    #[test]
    fn maps_all_simple_options() {
        let path = setup_fake_mdiff();
        let output = run(
            &[
                "-a", "-c", "-i", "-l", "-n", "-p", "-s", "-t", "-K", "A", "B",
            ],
            &path,
        );
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8(output.stdout).expect("utf8"),
            "FAKE mdiff\nARG:-WAiikmovzt\nARG:A\nARG:B\n"
        );
    }

    #[test]
    fn quiet_inhibits_launch_message() {
        let path = setup_fake_mdiff();
        let output = run(&["-q", "A", "B"], &path);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).expect("utf8"),
            "FAKE mdiff\nARG:-W\nARG:A\nARG:B\n"
        );
    }

    #[test]
    fn help_and_version() {
        let path = setup_fake_mdiff();
        let help = run(&["--help"], &path);
        assert_eq!(help.status.code(), Some(0));
        let text = String::from_utf8(help.stdout).expect("utf8");
        assert!(text.starts_with("wdiff - Compute word differences"));
        assert!(text.contains("Usage: "));
        let version = run(&["--version"], &path);
        assert_eq!(version.status.code(), Some(0));
        assert!(String::from_utf8(version.stdout)
            .expect("utf8")
            .starts_with("wdiff (GNU wdiff) "));
    }

    #[test]
    fn missing_file_arguments() {
        let path = setup_fake_mdiff();
        let output = run(&["A"], &path);
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8(normalize(&output.stderr, &binary())).expect("utf8");
        assert_eq!(
            stderr,
            "wdiff2: missing file arguments\nTry \x60wdiff2 --help' for more information.\n"
        );
    }

    #[test]
    fn english_catalog_matches_fallback() {
        let path = setup_fake_mdiff();
        let locales = root().join("locales");
        let run = |environment: &[(&str, String)]| {
            let binary = binary();
            let mut command = Command::new(&binary);
            command.arg("--help").current_dir(root()).env_clear();
            command.env("PATH", &path);
            for (key, value) in environment {
                command.env(key, value);
            }
            let output = command.output().expect("run wdiff2 --help");
            let needle = binary.as_os_str().to_string_lossy().into_owned();
            let stdout = String::from_utf8_lossy(&output.stdout)
                .replace(&needle, "wdiff2")
                .into_bytes();
            let stderr = String::from_utf8_lossy(&output.stderr)
                .replace(&needle, "wdiff2")
                .into_bytes();
            (stdout, stderr)
        };
        let fallback = run(&[("LC_ALL", "C".to_string())]);
        let english = run(&[
            ("LC_ALL", "en_US.UTF-8".to_string()),
            ("LANGUAGE", "en".to_string()),
            ("WDIFF_LOCALEDIR", locales.to_string_lossy().into_owned()),
        ]);
        assert_eq!(english.0, fallback.0, "English wdiff2 help differs");
        assert_eq!(english.1, fallback.1, "English wdiff2 errors differ");
    }
}

#[cfg(unix)]
mod real_mdiff {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn mdiff_directory() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_mdiff"))
            .parent()
            .expect("mdiff has a parent directory")
            .to_path_buf()
    }

    fn run(args: &[&str]) -> std::process::Output {
        let binary = PathBuf::from(env!("CARGO_BIN_EXE_wdiff2"));
        let mut command = Command::new(binary);
        command.args(args);
        command.current_dir(root());
        command.env_clear();
        command.env("LC_ALL", "C");
        let mut path = mdiff_directory().to_string_lossy().into_owned();
        if let Some(existing) = std::env::var_os("PATH") {
            let existing = existing.to_string_lossy();
            if !existing.is_empty() {
                path.push(':');
                path.push_str(&existing);
            }
        }
        command.env("PATH", path);
        command.output().expect("run wdiff2")
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("wdiff-wdiff2-real-{}-{}", std::process::id(), tag));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_pair(directory: &std::path::Path) -> (PathBuf, PathBuf) {
        let left = directory.join("left.txt");
        let right = directory.join("right.txt");
        fs::write(&left, b"hello world\n").unwrap();
        fs::write(&right, b"hello there\n").unwrap();
        (left, right)
    }

    #[test]
    fn wdiff2_runs_real_mdiff() {
        let directory = temp_dir("default");
        let (left, right) = write_pair(&directory);
        let output = run(&[left.to_str().unwrap(), right.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, b"hello [-world-]\n{+there+}\n".to_vec());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Launching \x60mdiff -W "));
        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn wdiff2_forwards_inhibit_flags_to_mdiff() {
        let directory = temp_dir("inhibit");
        let (left, right) = write_pair(&directory);
        let output = run(&["-1", left.to_str().unwrap(), right.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, b"hello{+there+}\n".to_vec());
        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn wdiff2_propagates_mdiff_exit_status() {
        let directory = temp_dir("missing");
        let missing = directory.join("missing.txt");
        let output = run(&[missing.to_str().unwrap(), missing.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("No such file or directory"));
        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn quiet_suppresses_launch_message_with_real_mdiff() {
        let directory = temp_dir("quiet");
        let (left, right) = write_pair(&directory);
        let output = run(&["-q", left.to_str().unwrap(), right.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stderr.is_empty());
        assert_eq!(output.stdout, b"hello [-world-]\n{+there+}\n".to_vec());
        fs::remove_dir_all(&directory).ok();
    }
}
