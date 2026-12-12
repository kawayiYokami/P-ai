//! 独立 Chromium 的进程与管道：Windows 走 `CreateProcessW` + 句柄白名单，
//! Unix 走 `UnixStream::pair` + `dup2(3/4)`；两边都不开调试端口。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use crate::error::BrowserError;

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(unix)]
#[path = "unix.rs"]
mod platform;

/// 拉起参数：可执行文件与持久化配置目录由调用方决定。
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub executable: PathBuf,
    pub user_data_dir: PathBuf,
    pub extra_args: Vec<String>,
}

/// 已拉起的浏览器进程及其父端管道。
pub struct EngineProcess {
    inner: platform::ProcessHandle,
    reader: Option<Box<dyn Read + Send>>,
    writer: Option<Box<dyn Write + Send>>,
}

impl EngineProcess {
    pub fn spawn(options: &LaunchOptions) -> Result<Self, BrowserError> {
        let (inner, reader, writer) = platform::spawn(options)?;
        Ok(Self {
            inner,
            reader: Some(reader),
            writer: Some(writer),
        })
    }

    /// 取走父端管道；只能成功一次，之后进程对象仅负责生命周期。
    pub fn take_pipes(&mut self) -> (Box<dyn Read + Send>, Box<dyn Write + Send>) {
        let reader = self
            .reader
            .take()
            .expect("引擎管道在关闭前只会被取走一次");
        let writer = self
            .writer
            .take()
            .expect("引擎管道在关闭前只会被取走一次");
        (reader, writer)
    }

    pub fn is_alive(&mut self) -> bool {
        self.inner.is_alive()
    }

    /// 等待进程退出；返回 `true` 表示在时限内已退出。
    pub fn wait_for_exit(&mut self, timeout: Duration) -> bool {
        self.inner.wait_for_exit(timeout)
    }

    pub fn kill(&mut self) {
        self.inner.kill();
    }

    pub fn pid(&self) -> u32 {
        self.inner.pid()
    }
}

/// 所有平台共享的基础参数；`--remote-debugging-io-pipes` 只由 Windows 追加。
pub(crate) fn common_args(options: &LaunchOptions) -> Vec<String> {
    let mut args = vec![
        "--headless=new".to_string(),
        "--remote-debugging-pipe".to_string(),
        format!("--user-data-dir={}", options.user_data_dir.display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--window-size=1280,900".to_string(),
    ];
    args.extend(options.extra_args.iter().cloned());
    args
}

pub(crate) fn prepare_profile(options: &LaunchOptions) -> Result<(), BrowserError> {
    std::fs::create_dir_all(&options.user_data_dir).map_err(|err| BrowserError::Profile {
        reason: format!("{}：{err}", options.user_data_dir.display()),
    })
}
