//! P4 集成测试：发行 tar 归档的构建、解包、运行与安装布局。

#[cfg(unix)]
mod unix_tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("wdiff-package-{}-{}", std::process::id(), tag));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn package_builds_tar_with_install_layout() {
        let dist = temp_dir("dist");
        let output = Command::new("sh")
            .arg(root().join("tools").join("package.sh"))
            .current_dir(root())
            .env("PROFILE", "debug")
            .env("DIST", &dist)
            .output()
            .expect("run package.sh");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let archive = dist.join("wdiff-1.2.3.tar.gz");
        assert!(archive.is_file(), "missing {}", archive.display());

        let extract = temp_dir("extract");
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(&extract)
            .status()
            .expect("run tar");
        assert!(status.success());

        let package = extract.join("wdiff-1.2.3");
        for relative in [
            "bin/wdiff",
            "bin/wdiff2",
            "bin/unify",
            "bin/mdiff",
            "share/man/man1/wdiff.1",
            "share/man/man1/mdiff.1",
            "share/locale/zh_CN/wdiff.ftl",
            "share/locale/fr/wdiff.ftl",
            "LICENSE",
        ] {
            let path = package.join(relative);
            assert!(path.is_file(), "missing {}", path.display());
        }

        let output = Command::new(package.join("bin").join("mdiff"))
            .arg("--version")
            .env_clear()
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
            .expect("run packaged mdiff");
        assert_eq!(output.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).contains("mdiff (GNU wdiff) 1.2.3"));

        let output = Command::new(package.join("bin").join("mdiff"))
            .arg("--help")
            .env_clear()
            .env("LC_ALL", "C")
            .env("LANGUAGE", "zh_CN")
            .env("WDIFF_LOCALEDIR", package.join("share").join("locale"))
            .stdin(Stdio::null())
            .output()
            .expect("run packaged mdiff with locale");
        assert_eq!(output.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).contains("研究多个文件"));

        fs::remove_dir_all(&dist).ok();
        fs::remove_dir_all(&extract).ok();
    }
}
