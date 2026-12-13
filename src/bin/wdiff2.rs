//! `wdiff2` 入口。P0 骨架阶段不提供程序功能。

use std::io::Write;

fn main() -> std::process::ExitCode {
    let _ = writeln!(
        std::io::stderr(),
        "{}: not implemented yet (P0 scaffold)",
        env!("CARGO_BIN_NAME")
    );
    std::process::ExitCode::from(2)
}
