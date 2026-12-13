//! diff 与 pager 子进程的管道封装。
//!
//! 对应 upstream/wdiff-1.2.3/src/pipes.c 的 readpipe / writepipe：
//! 不经 shell，直接 execvp 语义查找 PATH；stderr 直通父进程；
//! 调用方读完/写完后必须 wait 回收子进程。
//!
//! 与 C 的差异：C 版在子进程里 exec 失败时打印错误并 _exit(2)；
//! std::process::Command 在父进程返回 spawn 错误，由调用方按同一文案处理。

use std::ffi::{OsStr, OsString};
use std::io;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};

/// 从子进程 stdout 读取的管道。
pub struct ReaderPipe {
    child: Child,
    stdout: Option<ChildStdout>,
}

impl ReaderPipe {
    /// 读取子进程输出。
    pub fn stdout(&mut self) -> &mut ChildStdout {
        self.stdout.as_mut().expect("stdout pipe already closed")
    }

    /// 关闭读端并等待子进程退出。
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdout.take();
        self.child.wait()
    }
}

/// 向子进程 stdin 写入的管道。
pub struct WriterPipe {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl WriterPipe {
    /// 写入子进程输入。
    pub fn stdin(&mut self) -> &mut ChildStdin {
        self.stdin.as_mut().expect("stdin pipe already closed")
    }

    /// 关闭写端并等待子进程退出。
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdin.take();
        self.child.wait()
    }
}

/// 启动一个 stdout 接到管道的子进程（readpipe）。
pub fn spawn_reader(program: &OsStr, args: &[OsString]) -> io::Result<ReaderPipe> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    Ok(ReaderPipe {
        child,
        stdout: Some(stdout),
    })
}

/// 启动一个 stdin 接到管道的子进程（writepipe）。
pub fn spawn_writer(program: &OsStr, args: &[OsString]) -> io::Result<WriterPipe> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let stdin = child.stdin.take().expect("stdin is piped");
    Ok(WriterPipe {
        child,
        stdin: Some(stdin),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[cfg(unix)]
    #[test]
    fn reads_child_stdout() {
        let mut pipe = spawn_reader(
            OsStr::new("sh"),
            &[OsString::from("-c"), OsString::from("printf 'hello'")],
        )
        .expect("spawn sh");
        let mut text = String::new();
        pipe.stdout().read_to_string(&mut text).expect("read");
        assert_eq!(text, "hello");
        let status = pipe.wait().expect("wait");
        assert!(status.success());
    }

    #[cfg(unix)]
    #[test]
    fn writes_child_stdin() {
        let mut pipe = spawn_writer(
            OsStr::new("sh"),
            &[OsString::from("-c"), OsString::from("cat >/dev/null")],
        )
        .expect("spawn sh");
        pipe.stdin().write_all(b"payload").expect("write");
        let status = pipe.wait().expect("wait");
        assert!(status.success());
    }

    #[test]
    fn missing_program_reports_error() {
        let error = spawn_reader(OsStr::new("wdiff-definitely-not-a-real-program"), &[]);
        assert!(error.is_err());
    }
}
