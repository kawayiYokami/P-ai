//! Unix 拉起：`UnixStream::pair` 的四个端，子进程侧 `dup2` 到 fd 3/4。

use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::{common_args, prepare_profile, LaunchOptions};
use crate::error::BrowserError;

pub(crate) struct ProcessHandle {
    child: Child,
}

impl ProcessHandle {
    pub(crate) fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub(crate) fn wait_for_exit(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) if Instant::now() >= deadline => return false,
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => return true,
            }
        }
    }

    pub(crate) fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }
}

pub(crate) fn spawn(
    options: &LaunchOptions,
) -> Result<
    (
        ProcessHandle,
        Box<dyn Read + Send>,
        Box<dyn Write + Send>,
    ),
    BrowserError,
> {
    prepare_profile(options)?;
    let (command_child, command_parent) = UnixStream::pair().map_err(pipe_error)?;
    let (response_parent, response_child) = UnixStream::pair().map_err(pipe_error)?;
    let command_fd = command_child.as_raw_fd();
    let response_fd = response_child.as_raw_fd();

    let mut command = Command::new(&options.executable);
    for arg in common_args(options) {
        command.arg(arg);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: 只做 dup2/close，均为 async-signal-safe 的裸系统调用。
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(command_fd, 3) < 0 || libc::dup2(response_fd, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if command_fd > 4 {
                libc::close(command_fd);
            }
            if response_fd > 4 {
                libc::close(response_fd);
            }
            Ok(())
        });
    }
    let child = command.spawn().map_err(|err| BrowserError::Launch {
        path: options.executable.clone(),
        reason: err.to_string(),
    })?;
    drop(command_child);
    drop(response_child);

    Ok((
        ProcessHandle { child },
        Box::new(response_parent),
        Box::new(command_parent),
    ))
}

fn pipe_error(err: std::io::Error) -> BrowserError {
    BrowserError::Pipe {
        reason: format!("创建本地套接字失败：{err}"),
    }
}
