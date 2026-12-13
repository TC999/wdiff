//! P4 集成测试：安装布局、DESTDIR 与运行时 LOCALEDIR 覆盖。

#[cfg(unix)]
mod unix_tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("wdiff-install-{}-{}", std::process::id(), tag));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn install(prefix: &str, destdir: Option<&std::path::Path>) -> std::process::Output {
        let mut command = Command::new("sh");
        command.arg(root().join("tools").join("install.sh"));
        command.current_dir(root());
        command.env("PREFIX", prefix);
        command.env("PROFILE", "debug");
        if let Some(directory) = destdir {
            command.env("DESTDIR", directory);
        }
        command.output().expect("run install.sh")
    }

    #[test]
    fn install_layout_places_files_and_runs() {
        let stage = temp_dir("prefix");
        let prefix = stage.join("usr");
        let output = install(prefix.to_str().unwrap(), None);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        for program in ["wdiff", "wdiff2", "unify", "mdiff"] {
            let path = prefix.join("bin").join(program);
            assert!(path.is_file(), "missing {}", path.display());
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755, "bad mode for {}", path.display());
        }
        for language in ["en", "fr", "zh_CN"] {
            let path = prefix
                .join("share")
                .join("locale")
                .join(language)
                .join("wdiff.ftl");
            assert!(path.is_file(), "missing {}", path.display());
        }
        for page in ["wdiff.1", "wdiff2.1", "unify.1", "mdiff.1"] {
            let path = prefix.join("share").join("man").join("man1").join(page);
            assert!(path.is_file(), "missing {}", path.display());
        }

        let output = Command::new(prefix.join("bin").join("mdiff"))
            .arg("--help")
            .env_clear()
            .env("LC_ALL", "C")
            .env("LANGUAGE", "zh_CN")
            .env("WDIFF_LOCALEDIR", prefix.join("share").join("locale"))
            .stdin(Stdio::null())
            .output()
            .expect("run installed mdiff");
        assert_eq!(output.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).contains("研究多个文件"));

        fs::remove_dir_all(&stage).ok();
    }

    #[test]
    fn install_honours_destdir() {
        let stage = temp_dir("destdir");
        let output = install("/usr", Some(&stage));
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stage.join("usr").join("bin").join("mdiff").is_file());
        assert!(stage
            .join("usr")
            .join("share")
            .join("locale")
            .join("zh_CN")
            .join("wdiff.ftl")
            .is_file());
        fs::remove_dir_all(&stage).ok();
    }
}
